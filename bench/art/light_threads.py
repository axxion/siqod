"""Milliseconds of one lit frame of `std.light` (640 x 360 gouache, the six set-ups of 5.11h) with the number of threads.

    python light_threads.py [--siq path/to/siq] [--threads 1,2,4,8,24] [--reps 20] [--zoom 1] [--mode par]
                            [--rounds 3] [--mask 0xFF] [--out DIR] [--exe BUILT] [--start 13.0] [--stat least|median]

`examples/art/village_frame` is built once (or `--exe` names a build of it) (into DIR, default a new temporary directory, which is removed at the end) and run as
`village_frame lightbench REPS 2 -1 ZOOM MODE` with `SIQ_THREADS` set to each count; each cell is the least of REPS renders in
the least of ROUNDS processes (another program's work on the machine only adds, so the least is the one to trust; the spread
between the rounds is printed). `--mode` is `par` (render only, default), `into` (`light.render_into` with a kept buffer) or
`gap` (an 8 ms sleep before each frame, the pool's threads asleep), or one of the three of `light.render_cached` (the cache of 5.11h): `still` (the same
frame, the time going on by 1/60 s a frame), `moving` (the villager walking from `--start` metres of her round, 13.0 is next to the hearth's fire, 0.0 is far from
it) and `cold` (the cache emptied before each frame); each cell is then the `--stat` (default `least`, or `median`) of the frames after the first. `--mask` pins the process to those logical processors
(Windows and Linux): `0xFF` on a 12-core 24-thread Ryzen is four cores with two threads each, what a 4-core 8-thread laptop
has; `0x5555` is eight cores with one thread each.
"""

import os
import re
import subprocess
import sys
import tempfile
import shutil

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")


def arg(name, default):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default


siq = arg("--siq", os.path.join(ROOT, "bin", "siq"))
if os.name == "nt" and not siq.endswith(".exe"):
    siq += ".exe"
counts = [int(x) for x in arg("--threads", "1,2,4,8,24").split(",")]
reps = int(arg("--reps", "20"))
zoom = arg("--zoom", "1")
mode = arg("--mode", "par")
rounds = int(arg("--rounds", "3"))
mask = int(arg("--mask", "0"), 0)
start = arg("--start", "13.0")
stat = arg("--stat", "least")
out = arg("--out", "")
work = out or tempfile.mkdtemp(prefix="siqod-lightthreads-")
os.makedirs(work, exist_ok=True)
exe = arg("--exe", "")
if not exe:
    exe = os.path.join(work, "village_frame" + (".exe" if os.name == "nt" else ""))
    src = os.path.join(ROOT, "examples", "art", "village_frame")
    subprocess.run([siq, "build", os.path.join("src", "village_frame.sq"), "-o", exe], cwd=src, check=True)


def pin(proc):
    if not mask:
        return
    if os.name == "nt":
        import ctypes
        k = ctypes.windll.kernel32
        k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        h = k.OpenProcess(0x0200 | 0x0400, False, proc.pid)  # PROCESS_SET_INFORMATION | PROCESS_QUERY_INFORMATION
        k.SetProcessAffinityMask(h, mask)
        k.CloseHandle(h)
    else:
        os.sched_setaffinity(proc.pid, [i for i in range(64) if mask >> i & 1])


cells = {}
order = []
for n in counts:
    for _ in range(rounds):
        env = dict(os.environ, SIQ_THREADS=str(n))
        p = subprocess.Popen([exe, "lightbench", str(reps), "2", "-1", zoom, mode, start], stdout=subprocess.PIPE, env=env, text=True)
        pin(p)
        text = p.communicate()[0]
        for line in text.splitlines():
            m = re.search(r"look, (.+?): (?:[0-9.]+ ms on one thread, )?([0-9.]+) ms on", line)
            c = re.search(r"look, (.+?), (?:still|moving|cold): least ([0-9.]+) median ([0-9.]+)", line)
            if m or c:
                name, ms = (m.group(1), float(m.group(2))) if m else (c.group(1), float(c.group(3 if stat == "median" else 2)))
                if name not in order:
                    order.append(name)
                cells.setdefault((name, n), []).append(ms)

print(f"640 x 360 gouache, zoom {zoom}, mode {mode}, mask {hex(mask) if mask else 'none'}, least of {reps} renders, least (and worst) of {rounds} processes, ms")
print("| set-up | " + " | ".join(f"{n} thr" for n in counts) + " |")
print("|---|" + "---|" * len(counts))
for name in order:
    row = []
    for n in counts:
        v = cells.get((name, n), [float("nan")])
        row.append(f"{min(v):.2f} ({max(v):.2f})")
    print(f"| {name} | " + " | ".join(row) + " |")
if not out:
    shutil.rmtree(work, ignore_errors=True)
