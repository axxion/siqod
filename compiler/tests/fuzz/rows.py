"""Random programs of counted loops that read and store the rows of a list of lists (9.735, 9.797, `opt.version_loop` and `opt.version_blocks`), run everywhere.

    python rows.py --siq PATH --work DIR --seeds FIRST COUNT [--keep]

A program is made from the seed alone: a list of lists of `Int` or `Float` (some rows shorter than the loops need), helper functions whose bodies are loops over
`k` (a literal count that is written out, a literal count that is not, a count that is a parameter) that read and store `g[i][k]`, `g[j][k + c]` and `g[i][c]` in
sums, `if`s and `let`s, and a `main` that calls them with row indexes that are in the list or out of it, between names that hold the list, a row of it or a closure of a
row (`let snap = g`, `g[2] = g[0]`, `held.push(g[r])`, `|| row[0]`), and prints. The interpreter without the optimizer is the oracle; the interpreter with it, with
`--always-copy`, and native code with and without the optimizer (and with `--check-leaks`) must give the same standard output, the same status and the same first line of the error.
A finding is the file `DIR/rows-SEED.sq` and a line on standard output. Nothing is downloaded; the scratch files are in DIR.
"""
import argparse
import os
import random
import subprocess
import sys

EXE = ".exe" if os.name == "nt" else ""


def program(seed):
    r = random.Random(seed * 7919 + 17)
    kind = r.choice(["Int", "Float", "F32"])
    flt = kind != "Int"
    T = kind
    one = "1.0" if flt else "1"
    nrows = r.choice([2, 3, 4])
    width = r.choice([8, 12, 24, 40])
    lit = (lambda v: f"{v}.0") if flt else (lambda v: f"{v}")
    out = []
    w = out.append
    w(f"fn mk() -> List[List[{T}]] {{")
    w(f"  var g: List[List[{T}]] = []")
    for i in range(nrows):
        n = width if r.random() < 0.85 else r.choice([2, 3, 5])
        w(f"  g.push([{', '.join(lit(i * 10 + k) for k in range(n))}])")
    w("  g")
    w("}")

    def idx():
        return r.choice(["k", "k", "k + 1", "k + 2", "k + 3", "0", "1", "6"])

    mod = r.choice([2, 3, 4])

    def stmt(ind):
        kind = r.randrange(8)
        a, b = idx(), idx()
        c = lit(r.choice([1, 2, 3])) if flt else str(r.choice([1, 2, 3]))
        op = r.choice(["+", "-"])
        if kind == 0:
            return [f"{ind}g[i][{a}] {op}= g[j][{b}] * {c}"]
        if kind == 1:
            return [f"{ind}g[j][{a}] = g[i][{b}]"]
        if kind == 2:
            return [f"{ind}let t = g[i][{a}]", f"{ind}g[j][{b}] = t {op} {c}"]
        if kind == 3:
            return [f"{ind}if k % 2 == 0 {{", f"{ind}  g[i][{a}] {op}= {c}", f"{ind}}}"]
        if kind == 4:
            return [f"{ind}g[i][{a}] {op}= g[i][{b}]"]
        if kind == 6:
            # 9.797: a row handed over as `mut` and stored at `k % m` (the take, the read, the store and the put back are one `List.put2`)
            return [f"{ind}bumpm(mut g[i], k)"]
        if kind == 7:
            return [f"{ind}g[j][k % {mod}] {op}= {c}"]
        return [f"{ind}g[j][{a}] {op}= {c}"]

    w(f"fn bumpm(mut r: List[{T}], k: Int) {{")
    w(f"  r[k % {mod}] += {lit(1)}")
    w("}")
    nfn = r.choice([2, 3])
    counts = []
    for f in range(nfn):
        mode = r.choice(["small", "small", "big", "param"])
        n = {"small": str(r.choice([2, 3, 4, 6, 8])), "big": str(r.choice([12, 20, 30])), "param": "n"}[mode]
        counts.append(mode)
        w(f"fn f{f}(mut g: List[List[{T}]], i: Int, j: Int, n: Int) {{")
        w(f"  for k in 0..{n} {{")
        for _ in range(r.choice([1, 2, 3, 4])):
            out.extend(stmt("    "))
        w("  }")
        w("}")
    w(f"fn own_twice(own g: List[List[{T}]], i: Int) -> List[List[{T}]] {{")
    w("  var h = g")
    w(f"  for k in 0..{r.choice([4, 6, 7])} {{")
    w(f"    h[i][k] += h[i][k + 1]")
    w("  }")
    w("  h")
    w("}")
    w(f"fn wrapped(own g: List[List[{T}]], i: Int, j: Int, n: Int) -> List[List[{T}]] {{")
    w("  var h = g")
    w(f"  f{r.randrange(nfn)}(mut h, i, j, n)")
    w("  h")
    w("}")
    w("var g = mk()")
    w(f"var held: List[List[{T}]] = []")
    w(f"var snaps: List[List[List[{T}]]] = []")
    for step in range(r.choice([4, 6, 8])):
        act = r.randrange(11)
        i, j = r.randrange(nrows), r.randrange(nrows)
        if r.random() < 0.06:
            i = nrows + r.choice([0, 1])
        n = r.choice([1, 2, 3, 4, width - 4, width - 3, width])
        if act <= 3:
            w(f"f{r.randrange(nfn)}(mut g, {i}, {j}, {n})")
        elif act == 4:
            w("snaps.push(g)")
        elif act == 5:
            w(f"g[{i % nrows}] = g[{j % nrows}]")
        elif act == 6:
            w(f"held.push(g[{i % nrows}])")
        elif act == 7:
            w(f"let rw{step} = g[{i % nrows}]")
            w(f"let cl{step} = || rw{step}[0]")
            w(f"f{r.randrange(nfn)}(mut g, {i % nrows}, {j % nrows}, {n})")
            w(f'print("{{cl{step}()}}")')
        elif act == 8:
            w(f"g = own_twice(own g, {i % nrows})")
        elif act == 9:
            # the caller keeps the list that it gives away
            w(f"let ka{step} = g")
            w(f"let ob{step} = own_twice(own g, {i % nrows})")
            w(f'print("{{ka{step}}} {{ob{step}}}")')
            w(f"g = ob{step}")
        else:
            w(f"let kb{step} = g")
            w(f"let oc{step} = wrapped(own g, {i % nrows}, {j % nrows}, {n})")
            w(f'print("{{kb{step}}} {{oc{step}}}")')
            w(f"g = oc{step}")
        w('print("{g}")')
    w('print("{snaps} {held}")')
    return "\n".join(out) + "\n"


def run(cmd, cwd, timeout=120):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, cwd=cwd)
    except subprocess.TimeoutExpired:
        return ("timeout", "", "")
    err = [l for l in p.stderr.splitlines() if l.startswith("error")]
    return (p.returncode, p.stdout, err[0] if err else "")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--seeds", nargs=2, type=int, default=[1, 50])
    ap.add_argument("--keep", action="store_true")
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    bad = 0
    for seed in range(a.seeds[0], a.seeds[0] + a.seeds[1]):
        src = os.path.join(a.work, f"rows-{seed}.sq")
        with open(src, "w", newline="\n") as f:
            f.write(program(seed))
        want = run([a.siq, "run", "--no-opt", src], a.work)
        got = {"interp": run([a.siq, "run", src], a.work), "always-copy": run([a.siq, "run", "--always-copy", src], a.work)}
        for tag, flags in (("native", []), ("native-noopt", ["--no-opt"]), ("native-leaks", ["--check-leaks"])):
            exe = os.path.join(a.work, f"rows-{seed}-{tag}{EXE}")
            b = subprocess.run([a.siq, "build", src, "-o", exe] + flags, capture_output=True, text=True, cwd=a.work)
            got[tag] = run([exe], a.work) if b.returncode == 0 else ("build", b.stderr[-200:], "")
            if os.path.exists(exe):
                os.remove(exe)
        diff = [t for t, v in got.items() if v != want]
        if diff:
            bad += 1
            print(f"seed {seed}: differs on {diff} (want {want[0]} {want[2]!r})", flush=True)
        elif not a.keep:
            os.remove(src)
    print(f"{a.seeds[1]} programs, {bad} findings")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
