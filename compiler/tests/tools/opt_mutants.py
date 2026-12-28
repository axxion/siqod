#!/usr/bin/env python3
"""Mutation test of the optimizer check (docs/verification.md): each mutant is a copy of `selfhost/` with a few
characters of one rule changed, built with a seed compiler; the check must notice. A mutant is caught when
`siq selfcheck-opt part K` prints a `FAIL` line or ends with a trap for some part K (`opt_exh.rs` reports a trap as a
`FAIL part K ended ...` line), when the interval line shows a change of precision (also asserted there), or when the Python
oracle (`opt_oracle.py --quick`) fails; otherwise it survived, which is a gap in the check.

    python opt_mutants.py --seed PATH --work DIR [--jobs N] [--only m01,m02]

PATH is a compiler that can build `selfhost/` (the pinned seed), DIR a scratch directory (deleted at the end).
Nothing in the repository is changed. A new rule in `opt.sq`, `ranges.sq`, `opt_sum.sq`, `codegen.sq` (`magic`) or
`interp.sq` should come with a mutant here. Standard library only.
"""
import concurrent.futures
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))

# (name, what, [(file, old, new)]): `old` must occur exactly once in the file (lines are joined with \n).
MUTANTS = [
    ("m01", "x <= x folded to false (x < x stays false)",
     [("opt.sq", "if op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge{\nreturn Fold.FConst(sir.Const.KBool(true))",
       "if op==sir.SBin.Eq or op==sir.SBin.Ge{\nreturn Fold.FConst(sir.Const.KBool(true))"),
      ("opt.sq", "if op==sir.SBin.Ne or op==sir.SBin.Lt or op==sir.SBin.Gt{\nreturn Fold.FConst(sir.Const.KBool(false))",
       "if op==sir.SBin.Ne or op==sir.SBin.Lt or op==sir.SBin.Gt or op==sir.SBin.Le{\nreturn Fold.FConst(sir.Const.KBool(false))")]),
    ("m02", "a shift by the width folded", [("opt.sq", "y<types.int_bits(t)and y<=31", "y<=types.int_bits(t)and y<=31")]),
    ("m03", "0 - x rewritten to x",
     [("opt.sq", "}else if op==sir.SBin.Sub or op==sir.SBin.Shl or op==sir.SBin.Shr{\nif ky==some(0){",
       "}else if op==sir.SBin.Sub or op==sir.SBin.Shl or op==sir.SBin.Shr{\nif kx==some(0)and op==sir.SBin.Sub{\nreturn Fold.FCopy(b)\n}\nif ky==some(0){")]),
    ("m04", "x % 2 folded to 0", [("opt.sq", "}else if op==sir.SBin.Rem{\nif ky==some(1){", "}else if op==sir.SBin.Rem{\nif ky==some(2){")]),
    ("m05", "1 / x rewritten to x",
     [("opt.sq", "}else if op==sir.SBin.Div{\nif ky==some(1){", "}else if op==sir.SBin.Div{\nif kx==some(1){\nreturn Fold.FCopy(b)\n}\nif ky==some(1){")]),
    ("m06", "x / x folded to 1 (the trap at 0 is dropped)",
     [("opt.sq", "if a==b{\nif op==sir.SBin.Sub or op==sir.SBin.Xor{", "if a==b{\nif op==sir.SBin.Div{\nreturn Fold.FConst(sir.Const.KInt(1))\n}\nif op==sir.SBin.Sub or op==sir.SBin.Xor{")]),
    ("m07", "x % x folded to 0 (the trap at 0 is dropped)",
     [("opt.sq", "if a==b{\nif op==sir.SBin.Sub or op==sir.SBin.Xor{", "if a==b{\nif op==sir.SBin.Rem{\nreturn Fold.FConst(sir.Const.KInt(0))\n}\nif op==sir.SBin.Sub or op==sir.SBin.Xor{")]),
    ("m08", "x < x folded to true",
     [("opt.sq", "if op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge{\nreturn Fold.FConst(sir.Const.KBool(true))",
       "if op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge or op==sir.SBin.Lt{\nreturn Fold.FConst(sir.Const.KBool(true))")]),
    ("m09", "negation folded one value past the range", [("opt.sq", "if-x>=r.0 and-x<=r.1{", "if-x>=r.0 and-x<=r.1+1{")]),
    ("m10", "unsigned ~x off by one", [("opt.sq", "(1<<types.int_bits(t))-1-x", "(1<<types.int_bits(t))-2-x")]),
    ("m11", "x == x folded to true on floats",
     [("opt.sq", "TChar=>return Fold.FConst(sir.Const.KBool(op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge))\n_=>{}",
       "TChar=>return Fold.FConst(sir.Const.KBool(op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge))\nTFloat(_)=>return Fold.FConst(sir.Const.KBool(op==sir.SBin.Eq))\n_=>{}")]),
    ("m12", "x - x folded to 0 on floats",
     [("opt.sq", "// Booleans and characters compared with themselves.\nif a==b and is_cmp(op){",
       "// Booleans and characters compared with themselves.\nif a==b and op==sir.SBin.Sub{\nreturn Fold.FConst(sir.Const.KInt(0))\n}\nif a==b and is_cmp(op){")]),
    ("m13", "a fold result one past the type's range accepted", [("opt.sq", "if v>=r.0 and v<=r.1{\nreturn Fold.FConst(sir.Const.KInt(v))", "if v>=r.0 and v<=r.1+1{\nreturn Fold.FConst(sir.Const.KInt(v))")]),
    ("m14", "is_pure: x / 0 droppable", [("opt.sq", "some(KInt(i))=>return i>0 and i<LIM", "some(KInt(i))=>return i>=0 and i<LIM")]),
    ("m15", "is_pure: a shift by the width droppable", [("opt.sq", "some(KInt(i))=>return i>=0 and i<types.int_bits(t)", "some(KInt(i))=>return i>=0 and i<=types.int_bits(t)")]),
    ("m16", "1 * x rewritten to the wrong operand", [("opt.sq", "if kx==some(1){\nreturn Fold.FCopy(b)", "if kx==some(1){\nreturn Fold.FCopy(a)")]),
    ("m17", "3-way compare says less for equal", [("opt.sq", "fn cmp3(x:Int,y:Int)->Int{\nif x<y{", "fn cmp3(x:Int,y:Int)->Int{\nif x<=y{")]),
    ("m18", "ranges.result, sum: upper test one too weak (the sum overflows)", [("ranges.sq", "not((b>0 and a>TOP-b)", "not((b>1 and a>TOP-b+1)")]),
    ("m19", "ranges.result, sum: gives up one value early (sound, less precise)", [("ranges.sq", "not((b>0 and a>TOP-b)", "not((b>0 and a>=TOP-b)")]),
    ("m20", "ranges.result, product: upper end one too small (unsound)", [("ranges.sq", "r=(lo,hi)\n}\nDiv", "r=(lo,hi-1)\n}\nDiv")]),
    ("m21", "ranges.result, product: a corner left out (unsound)", [("ranges.sq", "for c in[q.0,q.1]{", "for c in[q.0,q.0]{")]),
    ("m22", "magic: shift off by one", [("codegen.sq", "(ms,p-64)", "(ms,p-63)")]),
    ("m23", "magic: multiplier off by one", [("codegen.sq", "let m=q2+1\n", "let m=q2+2\n")]),
    ("m24", "interpreter: a shift by the width accepted", [("interp.sq", "if y>=0 and y<bits{\nreturn ok(y)", "if y>=0 and y<=bits{\nreturn ok(y)")]),
    ("m25", "interpreter: MIN % -1 is not 0",
     [("interp.sq", "return fit_mag(wide.mag_neg(wide.mag_of_int(x)),it)\n}\nreturn ok(Rv.RInt(0))", "return fit_mag(wide.mag_neg(wide.mag_of_int(x)),it)\n}\nreturn fit_mag(wide.mag_neg(wide.mag_of_int(x)),it)")]),
    ("m26", "the U32 product bug of 6.9 put back", [("wide.sq", "m.lo>=0 and m.lo<(1<<bits)", "m.lo<(1<<bits)")]),
    ("m27", "constant fold of % with the sign of the divisor", [("opt.sq", "res=some(x%y)", "res=some((x%y+y)%y)")]),
    ("m28", ">> folded by division (rounds a negative value toward zero)",
     [("opt.sq", "if x>=0 and y>=0 and y<types.int_bits(t){\nres=some(x>>y)", "if y>=0 and y<types.int_bits(t){\nres=some(x/(1<<y))")]),
    # SP.7 / 9.21 rule-family mutants (caught by opt_exh sweeps):
    ("m29", "rem_test: bitmask off by one (m0 - 2 instead of m0 - 1)",
     [("opt.sq", "sir.Inst.IConst(sir.Const.KInt(m0-1))", "sir.Inst.IConst(sir.Const.KInt(m0-2))")],
     "rem_test_exhaustive_8bit_and_sampled_16bit_64bit"),
    ("m30", "imul 3/5/9 -> lea: scale off by one",
     [("codegen.sq", "self.a.lea(w,x64.mem_indexed(xr,xr,self.imm[y]-1,0))", "self.a.lea(w,x64.mem_indexed(xr,xr,self.imm[y]-2,0))")],
     "imul_3_5_9_lea_exhaustive_8bit_and_boundaries"),
    ("m31", "thread_cond: threads edge to the wrong target",
     [("opt.sq", "let pick=if passes&TMUT!=0{not j.2}else{j.2}", "let pick=not j.2")],
     "thread_cond_exhaustive_and_mutant"),
    ("m32", "flat_pops: reads element from list after drop_at instead of before",
     [("opt.sq", "if e>=0 and uses[e]>0{\nf.values[e].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"index\",[xs,at]))\nkeep.push(e)\n}\nf.values[l].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"List.drop_at\",[xs,at]))\nkeep.push(l)",
       "f.values[l].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"List.drop_at\",[xs,at]))\nkeep.push(l)\nif e>=0 and uses[e]>0{\nf.values[e].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"index\",[l,at]))\nkeep.push(e)\n}")],
     "flat_pops_exhaustive_and_disable"),
    ("m33", "pair_fuse: uses longer source length instead of shorter",
     [("opt.sq", "let mm=if passes&PMUT_LEN!=0{", "let mm=if true{")],
     "pair_fuse_exhaustive_and_mutants"),
    ("m34", "vector_loops: skips scalar tail element",
     [("opt.sq", "if passes&VMUT_TAIL!=0{", "if true{")],
     "vector_loops_unit_stride_sweep_and_mutants"),
    # Caught by programs whose output is recorded (`BINARY::TEST`):
    ("m35", "sums: one sum given to two variables keeps the second one's number where the condition is false",
     [("opt_sum.sq", "if s>=0 and other.args[k]!=s{\nreturn false\n}\n", "")], "range_programs::native_code_prints_the_same"),
    ("m36", "sums: x - s taken for s - x", [("opt_sum.sq", "}else if other.args[k]==y and op==sir.SBin.Add{", "}else if other.args[k]==y{")],
     "range_programs::generated_programs_agree_with_the_interpreter"),
    ("m37", "sums: the opposite of `<` is `>`", [("opt_sum.sq", 'Lt=>if taken{"lt"}else{"ge"}', 'Lt=>if taken{"lt"}else{"gt"}')],
     "range_programs::generated_programs_agree_with_the_interpreter"),
    ("m38", "sums: a variable that gets another number in the arm is not looked at",
     [("opt_sum.sq", "if x!=other.args[k]and not sums.any(|m|m.0==x){", "if false and x!=other.args[k]and not sums.any(|m|m.0==x){")],
     "range_programs::generated_programs_agree_with_the_interpreter"),
    ("m39", "equal calls: a call with an effect is made once", [("opt.sq", "if pure[g]and flat_scalar(f.ty(v))and args.all(", "if flat_scalar(f.ty(v))and args.all(")],
     "same_calls::an_equal_operation_or_pure_call_is_made_once"),
    ("m40", "equal calls: the arguments are not compared", [("opt.sq", 'key="{key} {first_const(f,mut ints,find(rep,a))}"', 'key="{key} {first_const(f,mut ints,find(rep,a))*0}"')],
     "range_programs::native_code_prints_the_same"),
    # (The test of the types in `first_const` has no mutant: the other operand, or the parameter of the function, gives both constants one type.)
    ("m41", "rounding (AArch64 hosts): `floor` and `ceil` change places",
     [("codegen.sq", 'if name=="math.sys_ceil"{1}else if name=="math.sys_floor"{2}', 'if name=="math.sys_ceil"{2}else if name=="math.sys_floor"{1}')],
     "range_programs::native_code_prints_the_same"),
    ("m42", "rounding (AArch64 hosts): a program's own `floor` of `Float` is taken for the library's",
     [("opt.sq", 'if out[i].library and out[i].name=="Float.{r}"', 'if out[i].name=="Float.{r}"')], "range_programs::native_code_prints_the_same"),
    ("m43", "fusion: a program's own `filter` of `List` is taken for the library's",
     [("opt.sq", "if g>=funcs.len()or args.len()<2 or not funcs[g].library{", "if g>=funcs.len()or args.len()<2{")], "range_programs::native_code_prints_the_same"),
    ("m44", "fusion: a program's own `zip` of `List` is taken for the library's",
     [("opt.sq", "if g>=funcs.len()or zbad[v]or not funcs[g].library{", "if g>=funcs.len()or zbad[v]{"),
      ("opt.sq", "if h>=funcs.len()or not funcs[h].library or not(funcs[h].name", "if h>=funcs.len()or not(funcs[h].name")], "range_programs::native_code_prints_the_same"),
    ("m45", "ranges: a read of 4 bytes is said to have 31 bits", [("ranges.sq", "return((0,(1<<(8*w.size))-1),false)", "return((0,(1<<(8*w.size-1))-1),false)")],
     "range_programs::native_code_prints_the_same"),
]


def run(cmd, cwd=None, timeout=900):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return -999, "", "timed out"


def mutant(seed, work, m):
    name, what, edits = m[0], m[1], m[2]
    exh_test = m[3] if len(m) > 3 else None
    dst = os.path.join(work, name)
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    for file, old, new in edits:
        path = os.path.join(dst, "src", file)
        text = open(path, "rb").read().decode("utf-8")
        if text.count(old) != 1:
            return name, what, "BROKEN", f"the edit of {file} matches {text.count(old)} times: {old[:60]!r}"
        open(path, "wb").write(text.replace(old, new).encode("utf-8"))
    exe = os.path.join(dst, "m.exe" if os.name == "nt" else "m")
    code, out, err = run([seed, "build", "-o", exe], cwd=dst)
    if code != 0:
        return name, what, "BROKEN", "the mutant does not build: " + (out + err)[:300]
    if exh_test:
        binary, _, test = exh_test.rpartition("::")
        binary = binary or "opt_exh"
        env = dict(os.environ)
        env["SIQ"] = exe
        p = subprocess.run(
            ["cargo", "test", "--release", "--offline", "--test", binary, "--", test, "--exact"],
            cwd=os.path.join(ROOT, "compiler"), env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=1800,
        )
        verdict = "CAUGHT" if p.returncode != 0 else "SURVIVED"
        detail = f"{binary}::{test} exit={p.returncode}"
        if "running 1 test" not in p.stdout.decode("utf-8", "replace"):
            verdict, detail = "BROKEN", f"{binary}::{test} did not run"
        shutil.rmtree(dst, ignore_errors=True)
        return name, what, verdict, detail
    fails, crashed, loose = [], [], ""
    for k in range(10):
        code, out, err = run([exe, "selfcheck-opt", "part", str(k)], timeout=300)
        lines = out.splitlines()
        fails += [l for l in lines if l.startswith("FAIL")]
        if code != 0:
            crashed.append(f"part {k}: {(err.strip().splitlines() or ['?'])[0]}")
        loose += "".join(l for l in lines if "interval pairs" in l and "range_add: 0 wider than exact, 0 none though it fits; range_mul: 0 wider than exact, 0 none though it fits" not in l)
    result = []
    if fails:
        result.append(f"{len(fails)} FAIL lines, first: {fails[0][:110]}")
    if crashed:
        result.append("ended with a trap: " + "; ".join(crashed))
    if loose:
        result.append("precision changed (info line, asserted by opt_exh.rs)")
    oracle = ""
    if not fails and not crashed:
        code, out, err = run([sys.executable, "-I", os.path.join(HERE, "opt_oracle.py"), "--siq", exe, "--quick"], timeout=900)
        if code != 0:
            oracle = "the Python oracle fails: " + ((out + err).strip().splitlines() or ["?"])[-1][:110]
            result.append(oracle)
    # A trap inside a part is a failure the driver of `opt_exh.rs` reports as a `FAIL part K ended ...` line; a change of precision is
    # the assertion on the interval line there.
    verdict = "CAUGHT" if (fails or oracle or crashed or loose) else "SURVIVED"
    shutil.rmtree(dst, ignore_errors=True)
    return name, what, verdict, "; ".join(result)


def main(argv):
    seed = work = None
    jobs = 3
    only = None
    i = 0
    while i < len(argv):
        if argv[i] == "--seed":
            seed = os.path.abspath(argv[i + 1]); i += 2
        elif argv[i] == "--work":
            work = os.path.abspath(argv[i + 1]); i += 2
        elif argv[i] == "--jobs":
            jobs = int(argv[i + 1]); i += 2
        elif argv[i] == "--only":
            only = argv[i + 1].split(","); i += 2
        else:
            print(__doc__); return 2
    if not seed or not work:
        print(__doc__); return 2
    os.makedirs(work, exist_ok=True)
    chosen = [m for m in MUTANTS if only is None or m[0] in only]
    counts = {}
    with concurrent.futures.ThreadPoolExecutor(jobs) as ex:
        for name, what, verdict, detail in ex.map(lambda m: mutant(seed, work, m), chosen):
            counts[verdict] = counts.get(verdict, 0) + 1
            print(f"{name} {verdict:14} {what}: {detail}", flush=True)
    print("summary: " + ", ".join(f"{v} {n}" for v, n in sorted(counts.items())) + f" of {len(chosen)}")
    return 0 if set(counts) <= {"CAUGHT"} else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
