"""Measures one run of the program under test: a thin wrapper placed in front of its command (6.1d, large.py).

    python measure.py LOGDIR MEM_MB AS_MB -- CMD ARGS...

Runs CMD with the standard streams passed through, then writes LOGDIR/<unique>.json:
    {"wall": seconds from the start to the end of CMD (the start-up of this wrapper is NOT included),
     "cpu": CPU seconds of CMD and everything it started, "peak_mb": peak memory (Windows: committed, peak of the job;
     Linux: peak resident set), "rc": exit status or null while it runs, "done": bool}
The record is rewritten every 0.2 s while CMD runs, so a server that the test driver kills (the tree is killed, this
wrapper with it) still leaves its last sample, at most 0.2 s old. MEM_MB limits each process of CMD's tree (Windows job
object) and AS_MB the address space of CMD (Linux RLIMIT_AS). No import of harness.py: it must start fast.
"""
import json
import os
import subprocess
import sys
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

    class _ACCT(ctypes.Structure):
        _fields_ = [("user", ctypes.c_longlong), ("kernel", ctypes.c_longlong), ("pu", ctypes.c_longlong),
                    ("pk", ctypes.c_longlong), ("faults", wt.DWORD), ("procs", wt.DWORD), ("active", wt.DWORD),
                    ("term", wt.DWORD)]

    _k.CreateJobObjectW.restype = wt.HANDLE
    _k.CreateJobObjectW.argtypes = [ctypes.c_void_p, wt.LPCWSTR]
    _k.SetInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD]
    _k.QueryInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD, ctypes.c_void_p]
    _k.AssignProcessToJobObject.argtypes = [wt.HANDLE, wt.HANDLE]


def sample_win(job):
    q = _EXT()
    _k.QueryInformationJobObject(job, 9, ctypes.byref(q), ctypes.sizeof(q), None)
    a = _ACCT()
    _k.QueryInformationJobObject(job, 1, ctypes.byref(a), ctypes.sizeof(a), None)
    return (a.user + a.kernel) / 1e7, q.PeakJobMemoryUsed / 1048576.0


def sample_proc(pid):
    """(cpu seconds, peak resident MB) of one live process and its reaped children, from /proc."""
    try:
        with open(f"/proc/{pid}/stat") as f:
            s = f.read()
        rest = s[s.rindex(")") + 2:].split()
        tck = os.sysconf("SC_CLK_TCK")
        cpu = (int(rest[11]) + int(rest[12]) + int(rest[13]) + int(rest[14])) / tck
        peak = 0.0
        with open(f"/proc/{pid}/status") as f:
            for line in f:
                if line.startswith("VmHWM:"):
                    peak = int(line.split()[1]) / 1024.0
        return cpu, peak
    except (OSError, ValueError, IndexError):
        return None


def main():
    logdir, mem_mb, as_mb = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    cmd = sys.argv[sys.argv.index("--") + 1:]
    os.makedirs(logdir, exist_ok=True)
    path = os.path.join(logdir, "%d-%d.json" % (time.time_ns(), os.getpid()))
    state = {"wall": 0.0, "cpu": 0.0, "peak_mb": 0.0, "rc": None, "done": False}

    def write():
        tmp = path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(state, f)
        os.replace(tmp, path)

    job = None
    if WIN:
        job = _k.CreateJobObjectW(None, None)
        info = _EXT()
        info.Basic.LimitFlags = 0x100 | 0x2000
        info.ProcessMemoryLimit = mem_mb * 1024 * 1024
        _k.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info))

    def pre():
        import resource
        lim = as_mb * 1024 * 1024
        resource.setrlimit(resource.RLIMIT_AS, (lim, lim))

    t0 = time.perf_counter()
    try:
        p = subprocess.Popen(cmd) if WIN else subprocess.Popen(cmd, preexec_fn=pre)
    except OSError as e:
        sys.stderr.write("cannot start %s: %s\n" % (cmd[0], e))
        state.update(rc=127, done=True)
        write()
        sys.exit(127)
    if WIN:
        _k.AssignProcessToJobObject(job, int(p._handle))
    stop = threading.Event()

    def poll():
        while not stop.wait(0.2):
            state["wall"] = time.perf_counter() - t0
            if WIN:
                state["cpu"], state["peak_mb"] = sample_win(job)
            else:
                s = sample_proc(p.pid)
                if s:
                    state["cpu"], state["peak_mb"] = max(state["cpu"], s[0]), max(state["peak_mb"], s[1])
            write()

    th = threading.Thread(target=poll, daemon=True)
    th.start()
    if WIN:
        rc = p.wait()
        state["wall"] = time.perf_counter() - t0
        state["cpu"], state["peak_mb"] = sample_win(job)
    else:
        _, status, ru = os.wait4(p.pid, 0)
        state["wall"] = time.perf_counter() - t0
        rc = os.waitstatus_to_exitcode(status)
        state["cpu"] = max(state["cpu"], ru.ru_utime + ru.ru_stime)
        state["peak_mb"] = max(state["peak_mb"], ru.ru_maxrss / 1024.0)
    stop.set()
    th.join()
    state.update(rc=rc, done=True)
    write()
    sys.exit(rc if rc >= 0 else 1)


if __name__ == "__main__":
    main()
