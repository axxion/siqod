"""Leftover processes and listeners of the large-task checks (6.1d): `python strays.py` lists them, exit 1 when there are any.

A check starts programs from a directory named `t61l-*` (large.py) and servers that listen on loopback; the test driver
kills them by process tree and large.py runs the whole driver inside a job object (Windows) or sweeps by an environment tag
(Linux), so after any run nothing of this should exist. This module looks for it independently, on the host and in WSL:
  * processes whose command line mentions a marker (`t61l-`, `t61w-`, `t61p-`, `eval61_`, `measure.py`),
  * listening TCP ports on 127.0.0.1 that were not listening in the snapshot `before` (from `snapshot()`).
"""
import json
import os
import re
import subprocess
import sys

MARKERS = ("\\t61l-", "/t61l-", "\\t61w-", "/t61w-", "\\t61p-", "/t61p-", "\\eval61_", "/eval61_", "\\eval61\\measure.py", "/eval61/measure.py")
WIN = os.name == "nt"
DISTRO = "Ubuntu"


def _run(cmd, t=90):
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=t)
        return r.stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def host_processes():
    if WIN:
        out = _run(["powershell", "-NoProfile", "-Command",
                    "Get-CimInstance Win32_Process | Select-Object ProcessId,Name,CommandLine | ConvertTo-Json -Compress"])
        try:
            rows = json.loads(out)
        except ValueError:
            return []
        if isinstance(rows, dict):
            rows = [rows]
        return [(r["ProcessId"], r["Name"], r.get("CommandLine") or "") for r in rows]
    out = _run(["ps", "-eo", "pid,args"])
    return [(int(m.group(1)), "", m.group(2)) for m in (re.match(r"\s*(\d+)\s+(.*)", ln) for ln in out.splitlines()[1:]) if m]


def wsl_processes():
    if not WIN:
        return []
    out = _run(["wsl", "-d", DISTRO, "-u", "root", "--", "ps", "-eo", "pid,args"])
    return [(int(m.group(1)), "wsl", m.group(2)) for m in (re.match(r"\s*(\d+)\s+(.*)", ln) for ln in out.splitlines()[1:]) if m]


def listeners():
    ports = set()
    if WIN:
        for ln in _run(["netstat", "-ano", "-p", "TCP"]).splitlines():
            m = re.search(r"127\.0\.0\.1:(\d+)\s+\S+\s+LISTENING", ln)
            if m:
                ports.add(("win", int(m.group(1))))
        out = _run(["wsl", "-d", DISTRO, "-u", "root", "--", "ss", "-ltnH"])
    else:
        out = _run(["ss", "-ltnH"])
    for ln in out.splitlines():
        m = re.search(r"127\.0\.0\.1:(\d+)", ln)
        if m:
            ports.add(("wsl" if WIN else "host", int(m.group(1))))
    return ports


def snapshot():
    return {"listeners": listeners()}


def find(before=None):
    """(stray processes: those with a marker in the command line except this one, listeners that are new since `before`)."""
    me = os.getpid()
    procs = [(p, n, c) for p, n, c in host_processes() + wsl_processes() if any(m in c.replace("eval61_large", "") for m in MARKERS) and p != me]
    new = sorted(listeners() - before["listeners"]) if before else []
    return procs, new


def main():
    procs, _ = find()
    for p, n, c in procs:
        print(f"pid {p} {n} {c[:160]}")
    for w, port in sorted(listeners()):
        print(f"listening {w} 127.0.0.1:{port}")
    return 1 if procs else 0


if __name__ == "__main__":
    sys.exit(main())
