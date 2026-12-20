#!/usr/bin/env python3
"""Build and run the `regcheck.sq` park-mode checker test and fuzzer (SP.6).

Copies `selfhost/` into a scratch directory, replaces `src/main.sq` with `park_fuzz.sq`,
builds the native driver with the given compiler, and executes either `all`, `valid`, `p01`..`p06`,
or `fuzz <N> [seed]`. Standard library only.
"""
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))


def main(argv):
    seed = None
    work = None
    iters = 20000
    prng_seed = 20261220
    mode = "all"
    i = 0
    while i < len(argv):
        if argv[i] == "--seed":
            seed = os.path.abspath(argv[i + 1]); i += 2
        elif argv[i] == "--work":
            work = os.path.abspath(argv[i + 1]); i += 2
        elif argv[i] == "--iters":
            iters = int(argv[i + 1]); i += 2
        elif argv[i] == "--prng-seed":
            prng_seed = int(argv[i + 1]); i += 2
        elif argv[i] == "--mode":
            mode = argv[i + 1]; i += 2
        else:
            print(__doc__); return 2
    if not seed or not work:
        print("usage: park_fuzz.py --seed SIQ_EXE --work DIR [--mode all|fuzz|valid|bigframe|p01..p06] [--iters N]")
        return 2
    dst = os.path.join(work, "park_fuzz_pkg")
    if os.path.exists(dst):
        shutil.rmtree(dst)
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    shutil.copyfile(os.path.join(HERE, "park_fuzz.sq"), os.path.join(dst, "src", "main.sq"))
    exe = os.path.join(dst, "park_fuzz.exe" if os.name == "nt" else "park_fuzz")
    p = subprocess.run([seed, "build", "-o", exe], cwd=dst, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if p.returncode != 0:
        sys.stderr.write(p.stdout.decode("utf-8", "replace") + p.stderr.decode("utf-8", "replace"))
        return 1
    cmd = [exe, mode]
    if mode == "fuzz":
        cmd += [str(iters), str(prng_seed)]
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    sys.stdout.write(r.stdout.decode("utf-8", "replace"))
    sys.stderr.write(r.stderr.decode("utf-8", "replace"))
    shutil.rmtree(dst, ignore_errors=True)
    return r.returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
