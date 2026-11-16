"""Run the 24 reference programs under their scripts and compare each dump with the task's `expected.txt`.

    python refs.py [--update] [TASK ...]

`--update` writes `expected.txt` from the frame-loop reference (the expected dump is reviewed by hand: it is what the
task text says, and both shapes must print exactly it). Exit status 1 when a reference fails.
"""

import glob
import os
import sys

import run

HERE = os.path.dirname(os.path.abspath(__file__))


def tasks(names=()):
    dirs = sorted(d for d in glob.glob(os.path.join(HERE, "tasks", "*")) if os.path.isdir(d))
    return [d for d in dirs if not names or any(n in os.path.basename(d) for n in names)]


def main():
    update = "--update" in sys.argv
    names = [a for a in sys.argv[1:] if not a.startswith("--")]
    failed = 0
    for d in tasks(names):
        script = os.path.join(d, "script.txt")
        expected = os.path.join(d, "expected.txt")
        if update:
            code, out, err = run.run("frame", os.path.join(d, "ref_frame.sq"), script)
            if code != 0:
                print(f"{os.path.basename(d)}: the frame reference failed\n{err}")
                failed += 1
                continue
            open(expected, "w", encoding="utf8", newline="\n").write(out)
        want = open(expected, encoding="utf8").read().replace("\r\n", "\n")
        row = []
        for shape, ref in (("frame", "ref_frame.sq"), ("elm", "ref_elm.sq")):
            code, out, err = run.run(shape, os.path.join(d, ref), script)
            msg = run.diff(want, out) if code == 0 else "failed:\n" + err
            row.append((shape, msg))
            if msg:
                failed += 1
        print(f"{os.path.basename(d):<18}" + "  ".join(f"{s} {'ok' if not m else 'FAIL'}" for s, m in row))
        for s, m in row:
            if m:
                print(f"--- {s}\n{m}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
