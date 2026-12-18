"""Runs one Python reference program on many cases in a single process (starting Python costs about a second on some
machines, and a set has about 1700 cases). Reads a JSON job from standard input: {"code", "cases", "out_files", "dir"};
writes a JSON list with one result per case: {"out", "files", "err"}. Each case runs in a fresh folder with its files."""
import io
import json
import os
import shutil
import sys
import traceback


def main():
    job = json.loads(sys.stdin.read())
    code = compile(job["code"], "ref", "exec")
    results = []
    real_out, real_in = sys.stdout, sys.stdin
    for i, c in enumerate(job["cases"]):
        d = os.path.join(job["dir"], "c%d" % i)
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
        for n, v in c["files"].items():
            with open(os.path.join(d, n), "w", encoding="utf-8", newline="\n") as f:
                f.write(v)
        os.chdir(d)
        sys.stdin = io.StringIO(c["stdin"])
        sys.stdout = buf = io.StringIO()
        err = ""
        try:
            exec(code, {"__name__": "__main__"})
        except SystemExit as e:
            if e.code not in (None, 0):
                err = "exit %s" % (e.code,)
        except BaseException:
            err = traceback.format_exc()[-300:]
        sys.stdout, sys.stdin = real_out, real_in
        files = {}
        for n in job["out_files"]:
            p = os.path.join(d, n)
            files[n] = open(p, encoding="utf-8", newline="").read() if os.path.exists(p) else ""
        os.chdir(job["dir"])
        shutil.rmtree(d, ignore_errors=True)
        results.append({"out": buf.getvalue(), "files": files, "err": err})
    sys.stdout.write(json.dumps(results))


if __name__ == "__main__":
    main()
