"""Run one answer program of the UI spike under a script, and compare its dump with the expected one.

    python run.py SHAPE ANSWER.sq SCRIPT.txt [--expect EXPECTED.txt] [--check]

SHAPE is `frame` (the frame loop, `frame/src/ui.sq`) or `elm` (the Elm architecture, `elm/src/ui.sq`). The answer
becomes `src/main.sq` of a package made in `.work/` from the library of its shape; `siq run -- SCRIPT.txt` prints
the dump of the semantic tree after each step of the script. With `--check` only `siq check --brief` runs (what a
model gets back as its repair message when the program does not compile).

As a module: `run(shape, answer, script)` gives (exit status, stdout, stderr), `check(shape, answer)` the compiler's
`--brief` lines, `diff(expected, got)` the first differing step as the text a model is given back.
"""

import hashlib
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
SHAPES = ("frame", "elm")


def siq():
    if os.environ.get("SIQ"):
        return os.environ["SIQ"]
    for name in ("siq.exe", "siq"):
        p = os.path.join(ROOT, "bin", name)
        if os.path.exists(p):
            return p
    return "siq"


def package(shape, answer):
    """The package directory for this answer (made again when the library or the answer changed)."""
    with open(answer, "rb") as f:
        body = f.read()
    lib = open(os.path.join(HERE, shape, "src", "ui.sq"), "rb").read()
    common = open(os.path.join(HERE, "common", "src", "script.sq"), "rb").read()
    key = hashlib.sha1(body + lib + common).hexdigest()[:12]
    d = os.path.join(HERE, ".work", f"{shape}-{key}")
    if not os.path.exists(os.path.join(d, "src", "main.sq")):
        os.makedirs(os.path.join(d, "src"), exist_ok=True)
        toml = open(os.path.join(HERE, shape, "siq.toml"), encoding="utf8").read()
        toml = toml.replace('"../common"', '"' + os.path.join(HERE, "common").replace("\\", "/") + '"')
        open(os.path.join(d, "siq.toml"), "w", encoding="utf8").write(toml)
        shutil.copyfile(os.path.join(HERE, shape, "src", "ui.sq"), os.path.join(d, "src", "ui.sq"))
        open(os.path.join(d, "src", "main.sq"), "wb").write(body)
    return d


def run(shape, answer, script, timeout=60):
    d = package(shape, answer)
    try:
        p = subprocess.run([siq(), "run", "--", os.path.abspath(script)], cwd=d, capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return 124, "", "time limit"
    return p.returncode, p.stdout.decode("utf8", "replace").replace("\r\n", "\n"), p.stderr.decode("utf8", "replace").replace("\r\n", "\n")


def check(shape, answer, timeout=60):
    """The compiler's brief diagnostics of the answer (a library file's own warnings left out)."""
    d = package(shape, answer)
    p = subprocess.run([siq(), "check", "--brief"], cwd=d, capture_output=True, timeout=timeout)
    text = (p.stdout + p.stderr).decode("utf8", "replace").replace("\r\n", "\n")
    lines = [l for l in text.split("\n") if l.strip() and "src/ui.sq" not in l and "ui.sq:" not in l]
    return p.returncode, "\n".join(lines)


def steps(text):
    """The dump split into its steps: [(header, [lines])]."""
    out = []
    for line in text.split("\n"):
        if line.startswith("# "):
            out.append((line, []))
        elif out:
            out[-1][1].append(line)
    return out


def diff(expected, got):
    """Empty when the dumps are equal, else the first step that differs, expected and got, as a message."""
    if expected.strip() == got.strip():
        return ""
    e, g = steps(expected), steps(got)
    for i in range(max(len(e), len(g))):
        if i >= len(g):
            return f"the run ended before step {e[i][0]}"
        if i >= len(e):
            return f"extra step {g[i][0]}"
        if e[i] != g[i]:
            return f"step {e[i][0]}\nexpected:\n" + "\n".join(e[i][1]) + "\ngot:\n" + "\n".join(g[i][1])
    return "the dumps differ"


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if len(args) < 2 or args[0] not in SHAPES:
        sys.exit(__doc__)
    if "--check" in sys.argv:
        code, text = check(args[0], args[1])
        print(text or "ok")
        sys.exit(code)
    code, out, err = run(args[0], args[1], args[2])
    if "--expect" in sys.argv:
        want = open(sys.argv[sys.argv.index("--expect") + 1], encoding="utf8").read().replace("\r\n", "\n")
        d = diff(want, out) if code == 0 else "the program failed:\n" + err
        print(d or "pass")
        sys.exit(1 if d else 0)
    sys.stdout.write(out)
    sys.stderr.write(err)
    sys.exit(code)


if __name__ == "__main__":
    main()
