"""Random programs that write fields of structs through places with an owner of their own (9.798), run everywhere.

    python fields.py --siq PATH --work DIR --seeds FIRST COUNT [--ref PATH] [--keep]

A program is made from the seed alone: structs with scalar and heap fields (`Big`: `Int`, `Float`, `Str`, `List[Int]`; `Flat`: scalars only), a context
that holds lists of them and a struct that holds one (`c.cur[i].f = v`, `c.flat[i].f += v`, `c.inn.f = v`, `c.inn.big.f = v`, `c.cur[i].kids[j] = v`), helper functions that write through
a `mut` context, a `mut` list or a local, and a `main` that calls them with indexes that are in the list or out of it, between names that hold the context, a list of
it, an element, or a closure of an element (`let snap = c`, `held.push(c.cur[i])`, `c.cur[2] = c.cur[0]`, `|| e.a`), and prints. The interpreter without the
optimizer is the oracle; the interpreter with it, with `--always-copy`, and native code with and without the optimizer (and with `--check-leaks`) must give the same
standard output, the same status and the same first line of the error; with `--ref` the compiler at that path (one from before a change) must give them too.
A finding is the file `DIR/fields-SEED.sq` and a line on standard output. Nothing is downloaded; the scratch files are in DIR.
"""
import argparse
import os
import random
import subprocess
import sys

EXE = ".exe" if os.name == "nt" else ""

HEAD = """struct Big {
    a: Int,
    b: Int,
    x: Float,
    name: Str,
    kids: List[Int],
}
struct Flat {
    p: Int,
    q: Int,
    r: Float,
}
struct Inner {
    n: Int,
    big: Big,
    flat: Flat,
}
struct Ctx {
    cur: List[Big],
    flat: List[Flat],
    k: Int,
    inn: Inner,
}
fn mk(i: Int) -> Big {
    Big { a: i, b: 0, x: 1.5, name: "n{i}", kids: [i, i + 1, i + 2] }
}
fn fresh() -> Ctx {
    Ctx { cur: [mk(0), mk(1), mk(2)], flat: [Flat { p: 1, q: 2, r: 0.5 }, Flat { p: 3, q: 4, r: 1.5 }, Flat { p: 5, q: 6, r: 2.5 }], k: 0, inn: Inner { n: 0, big: mk(9), flat: Flat { p: 7, q: 8, r: 3.5 } } }
}
fn show(c: Ctx) -> Str {
    var s = ""
    for e in c.cur {
        s += "{e.a}/{e.b}/{e.x}/{e.name}/{e.kids} "
    }
    for f in c.flat {
        s += "[{f.p} {f.q} {f.r}] "
    }
    s + "k={c.k} n={c.inn.n} {c.inn.big.a}/{c.inn.big.b}/{c.inn.big.name}/{c.inn.big.kids} {c.inn.flat.p}/{c.inn.flat.q}/{c.inn.flat.r}"
}
"""


def program(seed):
    r = random.Random(seed * 104729 + 31)
    out = [HEAD]
    w = out.append
    # the writers: each takes `mut c`, an index and a value
    writers = []

    def add(body, kind="ci"):
        n = len(writers)
        sig = {"ci": "mut c: Ctx, i: Int, v: Int", "c": "mut c: Ctx, v: Int", "cf": "mut c: Ctx, i: Int, v: Float"}[kind]
        w(f"fn w{n}({sig}) {{")
        for line in body:
            w("    " + line)
        w("}")
        writers.append(kind)

    pool = [
        (["c.cur[i].b = v"], "ci"),
        (["c.cur[i].a += v"], "ci"),
        (["c.cur[i].x = v.to[Float]() * 0.5"], "ci"),
        (["c.cur[i].name = \"s{v}\""], "ci"),
        (["c.cur[i].kids[1] = v"], "ci"),
        (["c.flat[i].p += v"], "ci"),
        (["c.flat[i].q = v"], "ci"),
        (["c.flat[i].r = v.to[Float]()"], "ci"),
        (["c.inn.n += v"], "c"),
        (["c.inn.big.a = v"], "c"),
        (["c.inn.big.kids[0] = v"], "c"),
        (["c.inn.flat.q = v"], "c"),
        (["c.k += 1", "c.cur[i].b = c.k + v"], "ci"),
        (["let t = c.cur[i].a", "c.cur[i].b = t + v"], "ci"),
        (["c.cur[i].b = v", "c.flat[i].p = v"], "ci"),
        (["c.inn.flat.p = c.inn.n + v", "c.inn.n += 1"], "c"),
        (["if v % 2 == 0 {", "    c.cur[i].a = v", "} else {", "    c.flat[i].q = v", "}"], "ci"),
        (["for k in 0..3 {", "    c.cur[k].b += v", "}"], "ci"),
    ]
    r.shuffle(pool)
    for body, kind in pool[: r.choice([6, 8, 10])]:
        add(body, kind)
    # writers through a list parameter and an owned context
    w("fn wl(mut l: List[Big], i: Int, v: Int) {")
    w("    l[i].b = v")
    w("}")
    w("fn wfl(mut l: List[Flat], i: Int, v: Int) {")
    w("    l[i].q += v")
    w("}")
    w("fn own_twice(own c: Ctx, i: Int, v: Int) -> Ctx {")
    w("    var e = c")
    w("    e.cur[i].a = v")
    w("    e.inn.big.b = v")
    w("    e")
    w("}")
    w("fn main() {")
    w("    var c = fresh()")
    w("    var snaps: List[Ctx] = []")
    w("    var held: List[Big] = []")
    w("    var rows: List[List[Big]] = []")
    for step in range(r.choice([8, 12, 16])):
        act = r.randrange(14)
        i = r.randrange(3)
        if r.random() < 0.05:
            i = 3
        v = r.choice([0, 1, 2, 5, 7, -3, 100])
        if act <= 5:
            n = r.randrange(len(writers))
            kind = writers[n]
            if kind == "ci":
                w(f"    w{n}(mut c, {i}, {v})")
            elif kind == "c":
                w(f"    w{n}(mut c, {v})")
        elif act == 6:
            w("    snaps.push(c)")
        elif act == 7:
            w(f"    held.push(c.cur[{i % 3}])")
        elif act == 8:
            w(f"    c.cur[{i % 3}] = c.cur[{r.randrange(3)}]")
        elif act == 9:
            w("    rows.push(c.cur)")
        elif act == 10:
            w(f"    wl(mut c.cur, {i}, {v})")
        elif act == 11:
            w(f"    wfl(mut c.flat, {i}, {v})")
        elif act == 12:
            w(f"    let k{step} = c")
            w(f"    let o{step} = own_twice(own c, {i % 3}, {v})")
            w(f'    print("{{show(k{step})}} | {{show(o{step})}}")')
            w(f"    c = o{step}")
        else:
            w(f"    let e{step} = c.cur[{i % 3}]")
            w(f"    let f{step} = || \"{{e{step}.a}} {{e{step}.b}}\"")
            n = r.randrange(len(writers))
            if writers[n] == "ci":
                w(f"    w{n}(mut c, {i % 3}, {v})")
            elif writers[n] == "c":
                w(f"    w{n}(mut c, {v})")
            w(f'    print("{{f{step}()}}")')
        w('    print(show(c))')
    w('    print("{snaps.len()} {held.len()} {rows.len()}")')
    w("    for s in snaps {")
    w("        print(show(s))")
    w("    }")
    w("    for h in held {")
    w('        print("{h.a}/{h.b}/{h.name}/{h.kids}")')
    w("    }")
    w("    for rw in rows {")
    w("        var t = 0")
    w("        for e in rw {")
    w("            t += e.b + e.kids[1]")
    w("        }")
    w('        print("{t}")')
    w("    }")
    w("}")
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
    ap.add_argument("--ref")
    ap.add_argument("--work", required=True)
    ap.add_argument("--seeds", nargs=2, type=int, default=[1, 50])
    ap.add_argument("--keep", action="store_true")
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    bad = 0
    for seed in range(a.seeds[0], a.seeds[0] + a.seeds[1]):
        src = os.path.join(a.work, f"fields-{seed}.sq")
        with open(src, "w", newline="\n") as f:
            f.write(program(seed))
        want = run([a.siq, "run", "--no-opt", src], a.work)
        got = {"interp": run([a.siq, "run", src], a.work), "always-copy": run([a.siq, "run", "--always-copy", src], a.work)}
        if a.ref:
            got["ref"] = run([a.ref, "run", "--no-opt", src], a.work)
        for tag, flags in (("native", []), ("native-noopt", ["--no-opt"]), ("native-leaks", ["--check-leaks"])):
            exe = os.path.join(a.work, f"fields-{seed}-{tag}{EXE}")
            b = subprocess.run([a.siq, "build", src, "-o", exe] + flags, capture_output=True, text=True, cwd=a.work)
            got[tag] = run([exe], a.work) if b.returncode == 0 else ("build", b.stderr[-200:], "")
            if os.path.exists(exe):
                os.remove(exe)
        diff = [t for t, v in got.items() if v != want]
        if want[0] == "timeout" or want[2].startswith("error["):
            diff.append("oracle")
        if diff:
            bad += 1
            print(f"seed {seed}: differs on {diff} (want {want[0]} {want[2]!r})", flush=True)
        elif not a.keep:
            os.remove(src)
    print(f"{a.seeds[1]} programs, {bad} findings")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
