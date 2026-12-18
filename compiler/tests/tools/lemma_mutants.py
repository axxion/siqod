#!/usr/bin/env python3
"""Planted mutants of the lemmas of the contract prover (9.306, docs/verification.md, "What a proved claim rests on").

`proofcheck.sq` re-checks a refutation from the hypothesis rows it is given, and cannot tell whether a row is true. The rows that say what
`x / c`, `x % c`, `abs`, `min`, `max`, `clamp` and the range of a type mean are built by the functions `lemma_*` and `range_f` of
`selfhost/src/contracts.sq`, and their laws are in `selfhost/src/lemma_tests.sq` (`siq selfcheck-proofs`). This tool plants a wrong edit in
each lemma (the style of 9.63: a copy of `selfhost/`, one edit, built with a seed) and runs `siq selfcheck-proofs`: a mutant is caught when a
line `FAIL lemma ...` comes out (or the command fails). Each of the first five is a way the division lemmas could be wrong; all must be caught.

    python lemma_mutants.py --seed SEED_SIQ --work DIR [--jobs 3] [--only divrem-01,abs-01] [--control]

Nothing in the repository changes. Standard library only.
"""
import argparse
import concurrent.futures
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
CONTRACTS = "src/contracts.sq"

# name: (what it breaks, [(old text, new text)]) in contracts.sq; each old text occurs exactly once.
MUTANTS = {
    "divrem-01": ("the remainder of a non-negative dividend may be c, not c - 1",
                  [("mk_le(lsub(lvar(rv),lconst(c-1)))", "mk_le(lsub(lvar(rv),lconst(c)))")]),
    "divrem-02": ("the two sign cases of `x / c` swapped",
                  [("let pos=fand(fand(mk_le(lscale(x,-1)),mk_le(lscale(lvar(rv),-1)))", "let pos=fand(fand(mk_le(ladd(x,lconst(1))),mk_le(lscale(lvar(rv),-1)))"),
                   ("let neg=fand(fand(mk_le(ladd(x,lconst(1))),mk_le(lsub(lconst(1-c)", "let neg=fand(fand(mk_le(lscale(x,-1)),mk_le(lsub(lconst(1-c)")]),
    "divrem-03": ("the remainder of a negative dividend may be -c, not 1 - c",
                  [("lsub(lconst(1-c),lvar(rv))", "lsub(lconst(-c),lvar(rv))")]),
    "divrem-04": ("the case y == -1 of the quotient's definedness dropped",
                  [("fand(mk_eq(ladd(y,lconst(1))),range_f(lscale(x,-1),k))", "F.FFalse")]),
    "divrem-05": ("`y >= 1` replaced by `y <= 0` in the quotient by a variable",
                  [("pub fn lemma_divv(x:Lin,y:Lin,l:Lin,isdiv:Bool)->F{\nlet ge1=mk_le(lsub(lconst(1),y))", "pub fn lemma_divv(x:Lin,y:Lin,l:Lin,isdiv:Bool)->F{\nlet ge1=mk_le(y)")]),
    "divrem-06": ("the remainder by a variable may be y, not y - 1",
                  [("mk_le(lsub(l,lsub(y,lconst(1))))", "mk_le(lsub(l,y))")]),
    "divrem-07": ("the negative-dividend case of the quotient by a variable dropped",
                  [("return forr(le0,forr(up,down))\n}\nlet up", "return forr(le0,up)\n}\nlet up")]),
    "divrem-08": ("the equation of `x / c` is `x == q * c - r`",
                  [("mk_eq(lsub(x,ladd(lscale(lvar(q),c),lvar(rv))))", "mk_eq(lsub(x,lsub(lscale(lvar(q),c),lvar(rv))))")]),
    "abs-01": ("`abs` of a negative value is `x`, not `-x`",
               [("fand(mk_le(ladd(x,lconst(1))),mk_eq(ladd(r,x)))", "fand(mk_le(ladd(x,lconst(1))),mk_eq(lsub(r,x)))")]),
    "minmax-01": ("min and max swapped",
                  [("let blt=if ismin{mk_le(ladd(lsub(b,a),lconst(1)))}else{mk_le(ladd(lsub(a,b),lconst(1)))}", "let blt=if ismin{mk_le(ladd(lsub(a,b),lconst(1)))}else{mk_le(ladd(lsub(b,a),lconst(1)))}")]),
    "clamp-01": ("`x < lo` is `x <= lo` (a boundary value takes the other branch)",
                 [("let below=mk_le(ladd(lsub(x,lo),lconst(1)))", "let below=mk_le(lsub(x,lo))")]),
    "range-01": ("the greatest value of an 8-bit type is one more",
                 [("some(r)=>fand(mk_le(lsub(l,lconst(r.1))),mk_le(lsub(lconst(r.0),l)))", "some(r)=>fand(mk_le(lsub(l,lconst(r.1+1))),mk_le(lsub(lconst(r.0),l)))")]),
    "shr-01": ("the remainder of a shift may be 2^j, not 2^j - 1",
               [("fand(mk_eq(lsub(x,ladd(lscale(lvar(q),p),lvar(rv)))),fand(mk_le(lscale(lvar(rv),-1)),mk_le(lsub(lvar(rv),lconst(p-1)))))", "fand(mk_eq(lsub(x,ladd(lscale(lvar(q),p),lvar(rv)))),fand(mk_le(lscale(lvar(rv),-1)),mk_le(lsub(lvar(rv),lconst(p)))))")]),
    "shr-02": ("the equation of a shift is `x == 2^j * q - r`",
               [("mk_eq(lsub(x,ladd(lscale(lvar(q),p),lvar(rv))))", "mk_eq(lsub(x,lsub(lscale(lvar(q),p),lvar(rv))))")]),
    "and-01": ("`x & y` with y == -1 is bounded by y",
               [("fand(forr(mk_le(ladd(y,lconst(1))),ry)", "fand(forr(mk_le(ladd(y,lconst(2))),ry)")]),
    "or-01": ("`x | y` is not bounded below by y",
              [("fand(sum,fand(mk_le(lsub(x,r)),mk_le(lsub(y,r))))", "fand(sum,mk_le(lsub(x,r)))")]),
    "xor-01": ("`x ^ y` may be x + y + 1",
               [("let sum=mk_le(lsub(r,ladd(x,y)))", "let sum=mk_le(lsub(r,ladd(ladd(x,y),lconst(1))))")]),
    "shl-01": ("`x << j` is x * 2^j where it does not fit",
               [("forr(fneg(range_f(prod,k)),mk_eq(lsub(r,prod)))", "forr(range_f(prod,k),mk_eq(lsub(r,prod)))")]),
    "shl-02": ("`x << j` is not kept in its type",
               [("fand(range_f(r,k),forr(fneg(range_f(prod,k))", "fand(F.FTrue,forr(fneg(range_f(prod,k))")]),
}


def run(cmd, cwd=None, timeout=900):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def build(seed, work, name, edits):
    dst = os.path.join(work, name)
    if os.path.exists(dst):
        shutil.rmtree(dst)
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    path = os.path.join(dst, CONTRACTS)
    text = open(path, "rb").read().decode("utf-8")
    for old, new in edits:
        if text.count(old) != 1:
            return None, f"edit does not apply exactly once ({text.count(old)}): {old[:60]}"
        text = text.replace(old, new)
    open(path, "wb").write(text.encode("utf-8"))
    exe = os.path.join(work, name + (".exe" if os.name == "nt" else ""))
    code, out, err = run([seed, "build", "-o", exe], cwd=dst)
    if code != 0:
        return None, "does not build: " + (out + err)[-300:]
    return exe, ""


def judge(seed, work, name):
    what, edits = MUTANTS.get(name, ("the unmutated tree", []))
    exe, why = build(seed, work, name, edits)
    if exe is None:
        return name, what, "NOBUILD", why
    code, out, err = run([exe, "selfcheck-proofs"], timeout=300)
    fails = [l for l in out.splitlines() if l.startswith("FAIL")]
    lemma = [l for l in fails if l.startswith("FAIL lemma")]
    if lemma or fails or code != 0:
        first = (lemma or fails or [err.strip()[:200]])[0]
        return name, what, "caught", first
    return name, what, "SURVIVED", ""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seed", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--jobs", type=int, default=3)
    ap.add_argument("--only")
    ap.add_argument("--control", action="store_true")
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    names = a.only.split(",") if a.only else list(MUTANTS)
    if a.control:
        names = ["control"]
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        res = list(ex.map(lambda n: judge(a.seed, a.work, n), names))
    survived = 0
    for name, what, verdict, line in res:
        print(f"{name:10} {verdict:9} {what}" + (f"\n{'':20}{line}" if line else ""))
        if verdict != "caught":
            survived += 1
    caught = sum(1 for r in res if r[2] == "caught")
    print(f"caught {caught} of {len(res)}")
    if a.control:
        sys.exit(0 if survived == 1 and res[0][2] == "SURVIVED" else 1)
    sys.exit(0 if survived == 0 else 1)


if __name__ == "__main__":
    main()
