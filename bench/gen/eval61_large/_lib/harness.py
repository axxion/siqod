"""Black-box test harness shared by the tests/run.py of every large task (6.1 phase B).

A task's tests/run.py declares tests with `@test` and ends with `main("task-id")`. It is run as

    python tests/run.py -- CMD ARGS...

where CMD ARGS... is the command that starts the program under test in any language, for example
`python /x/main.py`, `siq run /x --`, `/x/prog` or `node /x/main.js`. The harness appends the task's own
arguments to it. The working directory is the one the checker was started in (the program's
directory by convention); every file the program must read or write is passed as an absolute path in
a fresh temporary directory, so the tests never depend on the working directory.

The result is one JSON object on standard output (and exit status 0 only when every test passed):

    {"task": ..., "ok": bool, "passed": n, "total": m, "seconds": s,
     "tests": [{"name": ..., "ok": bool, "ms": n, "diff": "short text when failed"}]}

Options before `--`: `--only NAME` (substring of a test name), `--total-timeout S` (default 120),
`--test-timeout S` (default 20), `--pretty`.
"""

import difflib
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import traceback

_TESTS = []
CMD = []
TEST_TIMEOUT = 20.0
IS_WIN = os.name == "nt"


class Fail(Exception):
    """A test failed; the message is the short diff."""


def test(name):
    def deco(fn):
        _TESTS.append((name, fn))
        return fn

    return deco


def short(text, limit=1200):
    text = str(text)
    if len(text) <= limit:
        return text
    return text[: limit // 2] + "\n...[%d chars cut]...\n" % (len(text) - limit) + text[-limit // 2 :]


def check_eq(actual, expected, what="output"):
    """Fail with a short unified diff unless the two texts are equal (trailing whitespace of lines and
    of the whole text is ignored, so `\\r\\n` and a missing final newline do not matter)."""
    a = _norm(actual)
    e = _norm(expected)
    if a == e:
        return
    diff = "\n".join(
        list(
            difflib.unified_diff(
                e.split("\n"), a.split("\n"), "expected", "actual", lineterm="", n=1
            )
        )[:40]
    )
    raise Fail("%s differs:\n%s" % (what, short(diff, 1500)))


def check(cond, message):
    if not cond:
        raise Fail(message)


def _norm(text):
    if isinstance(text, bytes):
        text = text.decode("utf-8", "replace")
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip().split("\n"))


def _kill_tree(proc):
    try:
        if IS_WIN:
            subprocess.run(
                ["taskkill", "/T", "/F", "/PID", str(proc.pid)],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=10,
            )
        else:
            os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
    except Exception:
        try:
            proc.kill()
        except Exception:
            pass


def _popen(args, **kw):
    kw.setdefault("env", dict(os.environ, PYTHONIOENCODING="utf-8", PYTHONUTF8="1"))
    if IS_WIN:
        kw["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        kw["start_new_session"] = True
    return subprocess.Popen(CMD + [str(a) for a in args], **kw)


def run(args=(), stdin=None, timeout=None):
    """Runs the program to its end with `args`; returns (status, stdout, stderr) as text.
    A program that does not end within `timeout` seconds fails the test."""
    timeout = timeout or TEST_TIMEOUT
    p = _popen(
        args,
        stdin=subprocess.PIPE if stdin is not None else subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        out, err = p.communicate(stdin.encode() if stdin is not None else None, timeout=timeout)
    except subprocess.TimeoutExpired:
        _kill_tree(p)
        try:
            p.communicate(timeout=5)
        except Exception:
            pass
        raise Fail("the program did not end within %ss" % timeout)
    return p.returncode, out.decode("utf-8", "replace"), err.decode("utf-8", "replace")


def run_ok(args=(), **kw):
    """Like `run`, but the program must not crash (a trap or panic leaves a nonzero status and a
    message on standard error); returns its standard output."""
    rc, out, err = run(args, **kw)
    if rc != 0:
        raise Fail("exit status %s; stderr:\n%s\nstdout:\n%s" % (rc, short(err, 800), short(out, 400)))
    return out


class Workdir:
    """A temporary directory with files written into it."""

    def __init__(self):
        self.path = tempfile.mkdtemp(prefix="eval61_")

    def file(self, name, text):
        p = os.path.join(self.path, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        return p

    def read(self, name):
        with open(os.path.join(self.path, name), encoding="utf-8", newline="") as f:
            return f.read()

    def p(self, name):
        return os.path.join(self.path, name)

    def exists(self, name):
        return os.path.exists(os.path.join(self.path, name))

    def __enter__(self):
        return self

    def __exit__(self, *a):
        shutil.rmtree(self.path, ignore_errors=True)


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


class Server:
    """Starts the program under test as a server: `args` and then the port; waits until the port accepts
    connections (up to `ready` seconds), kills the whole process tree on exit. The program picks its
    port from the LAST argument by the task's contract unless `port_arg` is False."""

    def __init__(self, args=(), ready=15.0, port=None):
        self.port = port or free_port()
        self.args = list(args) + [self.port]
        self.ready = ready
        self.proc = None

    def __enter__(self):
        self.proc = _popen(self.args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        deadline = time.time() + self.ready
        while time.time() < deadline:
            if self.proc.poll() is not None:
                err = self.proc.stderr.read().decode("utf-8", "replace")
                raise Fail("the server ended with status %s before listening; stderr:\n%s" % (self.proc.returncode, short(err, 800)))
            try:
                socket.create_connection(("127.0.0.1", self.port), timeout=0.3).close()
                time.sleep(0.05)
                return self
            except OSError:
                time.sleep(0.05)
        _kill_tree(self.proc)
        raise Fail("nothing listens on port %d after %ss" % (self.port, self.ready))

    def __exit__(self, *a):
        if self.proc is not None:
            _kill_tree(self.proc)
            try:
                self.proc.communicate(timeout=5)
            except Exception:
                pass

    def alive(self):
        return self.proc.poll() is None


def http(port, method, path, body=None, headers=None, timeout=5.0):
    """One HTTP/1.1 request on a fresh connection: (status, headers dict lower-cased, body text)."""
    import http.client

    c = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        h = dict(headers or {})
        data = body.encode() if isinstance(body, str) else body
        c.request(method, path, body=data, headers=h)
        r = c.getresponse()
        text = r.read().decode("utf-8", "replace")
        return r.status, {k.lower(): v for k, v in r.getheaders()}, text
    except (OSError, http.client.HTTPException) as e:
        raise Fail("HTTP %s %s failed: %r" % (method, path, e))
    finally:
        c.close()


def tcp_lines(port, lines, timeout=5.0, read_n=None):
    """Connects, sends each line (with `\\n`), reads `read_n` reply lines (default: one per line sent)
    and returns them."""
    s = socket.create_connection(("127.0.0.1", port), timeout=timeout)
    f = s.makefile("rwb", buffering=0)
    out = []
    try:
        for ln in lines:
            s.sendall((ln + "\n").encode())
        for _ in range(read_n if read_n is not None else len(lines)):
            raw = f.readline()
            if not raw:
                break
            out.append(raw.decode("utf-8", "replace").rstrip("\r\n"))
    except OSError as e:
        raise Fail("connection failed: %r" % e)
    finally:
        s.close()
    return out


def _run_all(task, only, total_timeout):
    results = []
    t0 = time.time()
    for name, fn in _TESTS:
        if only and only not in name:
            continue
        t1 = time.time()
        diff = ""
        ok = False
        if time.time() - t0 > total_timeout:
            diff = "skipped: total time limit"
        else:
            try:
                fn()
                ok = True
            except Fail as e:
                diff = str(e)
            except Exception:
                diff = "test driver error:\n" + short(traceback.format_exc(), 800)
        results.append({"name": name, "ok": ok, "ms": int((time.time() - t1) * 1000), "diff": diff})
    passed = sum(1 for r in results if r["ok"])
    return {
        "task": task,
        "ok": passed == len(results) and len(results) > 0,
        "passed": passed,
        "total": len(results),
        "seconds": round(time.time() - t0, 2),
        "tests": results,
    }


def main(task):
    global CMD, TEST_TIMEOUT
    argv = sys.argv[1:]
    only = None
    total = 120.0
    pretty = False
    if "--" not in argv:
        print("usage: python tests/run.py [--only NAME] -- CMD ARGS...", file=sys.stderr)
        sys.exit(2)
    i = argv.index("--")
    opts, CMD = argv[:i], argv[i + 1 :]
    j = 0
    while j < len(opts):
        if opts[j] == "--only":
            only = opts[j + 1]
            j += 2
        elif opts[j] == "--total-timeout":
            total = float(opts[j + 1])
            j += 2
        elif opts[j] == "--test-timeout":
            TEST_TIMEOUT = float(opts[j + 1])
            j += 2
        elif opts[j] == "--pretty":
            pretty = True
            j += 1
        else:
            j += 1
    if not CMD:
        print("no command after --", file=sys.stderr)
        sys.exit(2)
    res = _run_all(task, only, total)
    print(json.dumps(res, indent=2 if pretty else None))
    sys.exit(0 if res["ok"] else 1)
