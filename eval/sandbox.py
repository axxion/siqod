"""Run one process with a time limit and a memory limit, and measure it. Standard library only; works on Windows
(a job object limits the committed memory of the process tree) and on Linux (RLIMIT_AS, peak resident set).

Vendored from bench/gen/eval61/harness.py so that the kit runs after being copied to another folder."""
import os
import subprocess
import threading
import time

WIN = os.name == "nt"

if WIN:
    import ctypes
    from ctypes import wintypes as wt

    _k = ctypes.WinDLL("kernel32", use_last_error=True)

    class _IO(ctypes.Structure):
        _fields_ = [(n, ctypes.c_ulonglong) for n in ("a", "b", "c", "d", "e", "f")]

    class _BASIC(ctypes.Structure):
        _fields_ = [("PerProcessUserTimeLimit", ctypes.c_longlong), ("PerJobUserTimeLimit", ctypes.c_longlong),
                    ("LimitFlags", wt.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                    ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", wt.DWORD),
                    ("Affinity", ctypes.c_size_t), ("PriorityClass", wt.DWORD), ("SchedulingClass", wt.DWORD)]

    class _EXT(ctypes.Structure):
        _fields_ = [("Basic", _BASIC), ("Io", _IO), ("ProcessMemoryLimit", ctypes.c_size_t),
                    ("JobMemoryLimit", ctypes.c_size_t), ("PeakProcessMemoryUsed", ctypes.c_size_t),
                    ("PeakJobMemoryUsed", ctypes.c_size_t)]

    _k.CreateJobObjectW.restype = wt.HANDLE
    _k.CreateJobObjectW.argtypes = [ctypes.c_void_p, wt.LPCWSTR]
    _k.SetInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD]
    _k.QueryInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD, ctypes.c_void_p]
    _k.AssignProcessToJobObject.argtypes = [wt.HANDLE, wt.HANDLE]
    _k.TerminateJobObject.argtypes = [wt.HANDLE, wt.UINT]
    _k.CloseHandle.argtypes = [wt.HANDLE]


def _decode(b):
    return b.decode("utf-8", "replace").replace("\r\n", "\n")


def run_proc(cmd, stdin_text, time_s, mem_mb, cwd=None, env=None):
    """Run cmd once: {rc, out, err, wall, peak_mb, timeout}. Output is decoded as UTF-8."""
    penv = dict(os.environ, **(env or {}))
    penv.setdefault("PYTHONIOENCODING", "utf-8")
    data = (stdin_text or "").encode("utf-8")
    if WIN:
        return _run_win(cmd, data, time_s, mem_mb, cwd, penv)
    return _run_posix(cmd, data, time_s, mem_mb, cwd, penv)


def _fail(cmd, e):
    return {"rc": 127, "out": "", "err": f"cannot start {os.path.basename(str(cmd[0]))}: {e.__class__.__name__}",
            "wall": 0.0, "peak_mb": 0.0, "timeout": False}


def _run_win(cmd, data, time_s, mem_mb, cwd, env):
    job = _k.CreateJobObjectW(None, None)
    info = _EXT()
    info.Basic.LimitFlags = 0x100 | 0x2000          # process memory limit, kill the tree when the job closes
    info.ProcessMemoryLimit = mem_mb * 1024 * 1024
    _k.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info))
    t0 = time.perf_counter()
    try:
        p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd, env=env)
    except OSError as e:
        _k.CloseHandle(job)
        return _fail(cmd, e)
    _k.AssignProcessToJobObject(job, int(p._handle))
    timeout = False
    try:
        out, err = p.communicate(data, timeout=time_s)
    except subprocess.TimeoutExpired:
        timeout = True
        _k.TerminateJobObject(job, 1)
        out, err = p.communicate()
    wall = time.perf_counter() - t0
    q = _EXT()
    _k.QueryInformationJobObject(job, 9, ctypes.byref(q), ctypes.sizeof(q), None)
    peak = q.PeakJobMemoryUsed / 1048576.0
    _k.CloseHandle(job)
    return {"rc": p.returncode, "out": _decode(out), "err": _decode(err), "wall": wall, "peak_mb": peak, "timeout": timeout}


def _run_posix(cmd, data, time_s, mem_mb, cwd, env):
    import resource
    import signal

    def pre():
        os.setsid()
        lim = max(mem_mb, 4096) * 1024 * 1024        # address space: a runtime reserves more than it uses
        resource.setrlimit(resource.RLIMIT_AS, (lim, lim))

    t0 = time.perf_counter()
    try:
        p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd,
                             env=env, preexec_fn=pre)
    except OSError as e:
        return _fail(cmd, e)
    bufs = {}

    def reader(name, f):
        bufs[name] = f.read()

    def writer():
        try:
            p.stdin.write(data)
            p.stdin.close()
        except OSError:
            pass

    threads = [threading.Thread(target=reader, args=("out", p.stdout)), threading.Thread(target=reader, args=("err", p.stderr)),
               threading.Thread(target=writer)]
    for t in threads:
        t.start()
    state = {"timeout": False}

    def kill():
        state["timeout"] = True
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except OSError:
            pass

    timer = threading.Timer(time_s, kill)
    timer.start()
    _, status, ru = os.wait4(p.pid, 0)
    wall = time.perf_counter() - t0
    timer.cancel()
    try:
        os.killpg(p.pid, signal.SIGKILL)
    except OSError:
        pass
    for t in threads:
        t.join()
    rc = os.waitstatus_to_exitcode(status)
    return {"rc": rc, "out": _decode(bufs.get("out", b"")), "err": _decode(bufs.get("err", b"")), "wall": wall,
            "peak_mb": ru.ru_maxrss / 1024.0, "timeout": state["timeout"]}


def tool(cmd, cwd=None, time_s=120):
    """A compiler or checker call: (rc, stdout, stderr)."""
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=cwd, timeout=time_s)
        return r.returncode, (r.stdout or ""), (r.stderr or "")
    except subprocess.TimeoutExpired:
        return 124, "", f"{os.path.basename(str(cmd[0]))} timed out after {time_s} s"
    except OSError as e:
        return 127, "", f"cannot start {os.path.basename(str(cmd[0]))}: {e.__class__.__name__}"
