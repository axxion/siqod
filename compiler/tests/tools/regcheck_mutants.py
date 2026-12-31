#!/usr/bin/env python3
"""Mutation test of the register allocation checker (docs/verification.md, "The register allocation checker"): each mutant is a copy of
`selfhost/` with one deliberate bug in the allocator or in the code generator's moves and frames, built with a seed compiler. A mutant is
caught when the compiler it makes, run as `siq build --verify-regs` on the probes, reports `internal error: register allocation` (the
checker found the bug before any program ran). A mutant that the checker does not report is a SURVIVOR: either an edit that cannot change
the code (kind `equiv`) or a bug of the emitted instructions, which the checker does not look at (kind `emitter`).

    python regcheck_mutants.py --seed PATH --work DIR [--jobs N] [--only m01,m02] [--control] [--check-edits]

PATH is a compiler that can build `selfhost/` (the pinned seed), DIR a scratch directory (deleted at the end). Nothing in the repository is
changed. `--control` builds the unmutated tree and runs the probes: nothing may be reported. `--check-edits` only checks that each edit
matches the source exactly once. Standard library only.
"""
import concurrent.futures
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
MARK = "internal error: register allocation"

# (name, what, kind, [(file, old, new)]): `old` must occur exactly once in the file (lines are joined with \n). `kind` is `alloc` (the
# checker is expected to see it), `emitter` (a bug of an emitted instruction: out of the checker's reach, expected to survive) or `equiv`.
MUTANTS = [
    ("m01", "a register is freed one position early", "alloc",
     [("regalloc.sq", "for a in active{\nif a.0<iv.start{", "for a in active{\nif a.0<=iv.start{")]),
    ("m02", "a spill slot is given out again while its value is live", "alloc",
     [("regalloc.sq", "slots+=n\nl=Loc.LocStack(slots-n)", "slots+=n\nl=Loc.LocStack(if slots>n{slots-n-1}else{slots-n})")]),
    ("m03", "no value is live across a call (the crossing test never holds)", "alloc",
     [("regalloc.sq", "if start<c and c<stop{\ncrosses=true", "if start<c and c<start{\ncrosses=true")]),
    ("m04", "r9 is missing from the call-clobber set (a value across a call may take it)", "alloc",
     [("regalloc.sq", "not crosses_call or callee.contains(r)\n", "not crosses_call or callee.contains(r)or r==9\n")]),
    ("m05", "the callee-saved r12 is used and not recorded for the prologue", "alloc",
     [("regalloc.sq", "if callee.contains(r)and not used_callee.contains(r){", "if callee.contains(r)and r!=12 and not used_callee.contains(r){")]),
    ("m06", "rdx, which division and multiplication clobber, is handed out", "alloc",
     [("regalloc.sq", "var free_int:List[Int]=[]\nfor r in caller{", "var free_int:List[Int]=[2]\nfor r in caller{")]),
    ("m07", "liveness at the end of a block is dropped (a value live around a loop is freed in it)", "alloc",
     [("regalloc.sq", "if live_out[b][v]{\nif pos_end[b]>stop{", "if live_out[b][v]and false{\nif pos_end[b]>stop{")]),
    ("m08", "back edges are left out of the liveness dataflow", "alloc",
     [("regalloc.sq", "let row=live_in[s]\nfor k in 0..nv{\nif row[k]{\nout.set(k,true)", "let row=live_in[s]\nfor k in 0..nv{\nif row[k]and s>b{\nout.set(k,true)")]),
    ("m09", "the result of `a - b` may take the register of b", "alloc",
     [("regalloc.sq", "Sub=>1\nMul=>1", "Sub=>2\nMul=>1")]),
    ("m10", "the prologue does not push the last callee-saved register", "alloc",
     [("codegen.sq", "for r in self.saved{\nself.a.push(r)\ncfa+=8", "for r in self.saved{\nif r!=self.saved[self.saved.len()-1]{\nself.a.push(r)\n}\ncfa+=8")]),
    ("m11", "the epilogue does not restore rbx", "alloc",
     [("codegen.sq", "for r in self.saved.reversed(){\nself.a.pop(r)\n}", "for r in self.saved.reversed(){\nif r!=3{\nself.a.pop(r)\n}\n}")]),
    ("m12", "the parallel move takes a swap for two independent moves", "alloc",
     [("codegen.sq", "if same_reg(m.1,pending[i].0){\nblocked=true", "if same_reg(m.1,pending[i].0)and pending.len()>2{\nblocked=true")]),
    ("m13", "the last block parameter of an edge gets no move", "alloc",
     [("codegen.sq", "if i<args.len(){\nmoves.push((self.loc[params[i]]", "if i+1<args.len(){\nmoves.push((self.loc[params[i]]")]),
    ("m14", "r9, which the function allocates, is not saved around out-of-line calls", "alloc",
     [("codegen.sq", "if caller.contains(r)and not keep_g.contains(r){", "if caller.contains(r)and r!=9 and not keep_g.contains(r){")]),
    ("m15", "the registers the function reserves are handed out", "alloc",
     [("regalloc.sq", "for r in caller{\nif not reserve.contains(r){", "for r in caller{\nif true{")]),
    ("m16", "the operands an allocating instruction reads after its call die at the call", "alloc",
     [("codegen.sq", "let a=if inst_call_inside(cx,f,i){1}else{0}", "let a=if inst_call_inside(cx,f,i){0}else{0}")]),
    ("m17", "a result takes the register of an operand that is still live", "alloc",
     [("regalloc.sq", "if k<0 and active[j].1==u and active[j].0==iv.start{\nk=j\n}\n}\nif k>=0{\nmatch active[k].2{\nLocReg(r)=>{", "if k<0 and active[j].1==u and active[j].0>=iv.start{\nk=j\n}\n}\nif k>=0{\nmatch active[k].2{\nLocReg(r)=>{")]),
    ("m18", "a vector that lives in the frame gets one slot, not two", "alloc",
     [("regalloc.sq", "let n=if iv.wide{2}else{1}\nslots+=n", "let n=1\nslots+=n")]),
    ("m19", "a cycle of moves is broken through r10, which holds the cached element", "alloc",
     [("codegen.sq", "let tmp=if kind==Mv.MvI{Loc.LocReg(SCRATCH)}", "let tmp=if kind==Mv.MvI{Loc.LocReg(R10)}")]),
    ("m22", "a value the terminator reads is dead one position early", "alloc",
     [("regalloc.sq", "uses[u].push(pos_end[b])", "uses[u].push(pos_end[b]-2)")]),
    ("m23", "a spill may take a caller-saved register for a value that lives across a call (equivalent: an interval that outlives one that spans a call spans it too, so it is in a callee-saved register already)", "equiv",
     [("regalloc.sq", "LocReg(r)=>ok_=not iv.is_float and(not iv.crosses_call or callee.contains(r))", "LocReg(r)=>ok_=not iv.is_float")]),
    ("m24", "a float that lives across a call may take an xmm register", "alloc",
     [("regalloc.sq", "if not iv.crosses_call{\nif iv.wide and arm{", "if true{\nif iv.wide and arm{")]),
    ("m26", "the result of a float subtraction may take the register of its second operand (9.422)", "alloc",
     [("regalloc.sq", "op==sir.SBin.Div){\nreuse[v].push(Hint.HReuse(x))\n", "op==sir.SBin.Div){\nreuse[v].push(Hint.HReuse(y))\n")]),
    ("m27", "a float that lives across a call may take the register of its operand or of a block parameter (9.422)", "alloc",
     [("regalloc.sq", "if iv.is_float and not iv.crosses_call{\n// 9.422", "if iv.is_float{\n// 9.422")]),
    ("m28", "the result of a vector operation may take the register of its second operand (9.422)", "alloc",
     [("regalloc.sq", "is_some(){\nreuse[v].push(Hint.HReuse(args[0]))", "is_some(){\nreuse[v].push(Hint.HReuse(args[1]))")]),
    ("m29", "a float block parameter takes the register of its argument although another value holds it (the hint ignores that the register is taken)", "alloc",
     [("regalloc.sq", "let k=free_index(free_f,x)\nif k>=0 and(x<16 or x>=24){\nlet _gone=free_f.remove(k)\ngot=some(Loc.LocXmm(x))", "let k=free_index(free_f,x)\nif x<16 or x>=24{\nif k>=0{\nlet _gone=free_f.remove(k)\n}\ngot=some(Loc.LocXmm(x))")]),
    ("m30", "xmm15 is the scratch register of floats and of the cycles of parallel moves and is also handed out (9.424)", "alloc",
     [("codegen.sq", "if self.a.arm or self.a.rv{\n15\n}else{\n13\n}", "if self.a.arm or self.a.rv{\n15\n}else{\n15\n}")]),
    ("p01", "parked value is not saved before the call (SP.6)", "park", []),
    ("p02", "parked value is not reloaded after the call (SP.6)", "park", []),
    ("p03", "parked value is reloaded into the wrong register (SP.6)", "park", []),
    ("p04", "park slot is shared with another live value (SP.6)", "park", []),
    ("p05", "parked value is reloaded before the call result move (SP.6)", "park", []),
    ("p06", "parked value is saved after argument parallel moves (SP.6)", "park", []),
    ("m25", "the entry block's last parameter is not moved from its argument register (emitted code)", "emitter",
     [("codegen.sq", "some(src)=>moves.push((self.loc[params[i]],src,self.mv(params[i])))", "some(src)=>{\nif i+1<params.len(){\nmoves.push((self.loc[params[i]],src,self.mv(params[i])))\n}\n}")]),
    ("m20", "an out-of-line call path does not save its last register (emitted code)", "emitter",
     [("codegen.sq", "for r in self.keep_g{\nself.a.store(B64,x64.mem_base(RSP,at),r)\nat+=8", "for r in self.keep_g{\nif r!=9{\nself.a.store(B64,x64.mem_base(RSP,at),r)\n}\nat+=8")]),
    ("m21", "a move between two frame slots reads the slot above (emitted code)", "emitter",
     [("codegen.sq", "self.a.load(x64.Size.B64,RAX,self.mem(j))\nself.a.store(x64.Size.B64,self.mem(i),RAX)", "self.a.load(x64.Size.B64,RAX,self.mem(j+1))\nself.a.store(x64.Size.B64,self.mem(i),RAX)")]),
]

# What the mutated compiler builds, in the order it is tried: the compiler itself, then programs of the test suite that need many
# registers (SIMD vectors, a big frame, floats, the cached element pointers).
PROBES = [
    ("selfhost", ["build", "SELFHOST", "--verify-regs"]),
    ("simd", ["build", "ROOT/compiler/tests/lib/simd.sq", "--verify-regs"]),
    ("simd_big_frame", ["build", "ROOT/compiler/tests/lib/simd_big_frame.sq", "--verify-regs"]),
    ("float_regs", ["build", "ROOT/compiler/tests/lib/float_regs.sq", "--verify-regs"]),
    ("vector_regs", ["build", "ROOT/compiler/tests/lib/vector_regs.sq", "--verify-regs"]),
]


def run(cmd, cwd=None, timeout=1200):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return -999, "", "timed out"


def probe(exe, dst, selfhost):
    """The first probe whose output carries the checker's message: (probe, first line), else (None, why not)."""
    notes = []
    for name, args in PROBES:
        args = [a.replace("SELFHOST", selfhost).replace("ROOT", ROOT) for a in args]
        out = os.path.join(dst, "probe_" + name + (".exe" if os.name == "nt" else ""))
        code, so, se = run([exe] + args + ["-o", out], timeout=1500)
        text = so + se
        if MARK in text:
            line = [l for l in text.splitlines() if MARK in l][0]
            return name, line.strip()
        if code == -999:
            notes.append(f"{name} timed out")
        elif code != 0:
            first = [l for l in text.splitlines() if l.startswith("error")]
            notes.append(f"{name} fails: {(first or ['?'])[0][:90]}")
    return None, "; ".join(notes)


def mutant(seed, work, m):
    name, what, kind, edits = m
    dst = os.path.join(work, name)
    if kind == "park":
        script = os.path.join(ROOT, "compiler", "tests", "fuzz", "park_fuzz.py")
        code, out, err = run([sys.executable, script, "--seed", seed, "--work", dst, "--mode", name])
        text = out + err
        shutil.rmtree(dst, ignore_errors=True)
        if code == 0 and MARK in text:
            line = [l for l in text.splitlines() if MARK in l][0]
            return name, what, kind, "CAUGHT", line.strip()
        return name, what, kind, "SURVIVED", text.strip()[:200]
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    for file, old, new in edits:
        path = os.path.join(dst, "src", file)
        text = open(path, "rb").read().decode("utf-8")
        if text.count(old) != 1:
            return name, what, kind, "BROKEN", f"the edit of {file} matches {text.count(old)} times: {old[:60]!r}"
        open(path, "wb").write(text.replace(old, new).encode("utf-8"))
    exe = os.path.join(dst, "m.exe" if os.name == "nt" else "m")
    code, out, err = run([seed, "build", "-o", exe], cwd=dst)
    if code != 0:
        return name, what, kind, "BROKEN", "the mutant does not build: " + (out + err)[:300]
    hit, detail = probe(exe, dst, os.path.join(ROOT, "selfhost"))
    shutil.rmtree(dst, ignore_errors=True)
    return name, what, kind, ("CAUGHT" if hit else "SURVIVED"), (f"{hit}: {detail}" if hit else detail)


def control(seed, work):
    dst = os.path.join(work, "control")
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    exe = os.path.join(dst, "m.exe" if os.name == "nt" else "m")
    code, out, err = run([seed, "build", "-o", exe], cwd=dst)
    if code != 0:
        print("the unmutated tree does not build:", (out + err)[:300])
        return 1
    hit, detail = probe(exe, dst, os.path.join(ROOT, "selfhost"))
    shutil.rmtree(dst, ignore_errors=True)
    print("control:", ("REPORTED (a finding on the unmutated tree): " + detail) if hit else "nothing reported " + detail)
    return 1 if hit else 0


def main(argv):
    seed = work = None
    jobs = 3
    only = None
    ctl = dry = False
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
        elif argv[i] == "--control":
            ctl = True; i += 1
        elif argv[i] == "--check-edits":
            dry = True; i += 1
        else:
            print(__doc__); return 2
    chosen = [m for m in MUTANTS if only is None or m[0] in only]
    if dry:
        bad = 0
        for name, what, kind, edits in chosen:
            for file, old, _new in edits:
                n = open(os.path.join(ROOT, "selfhost", "src", file), "rb").read().decode("utf-8").count(old)
                if n != 1:
                    bad += 1
                    print(f"{name}: the edit of {file} matches {n} times")
        print("edits ok" if not bad else f"{bad} edits do not match")
        return 1 if bad else 0
    if not seed or not work:
        print(__doc__); return 2
    os.makedirs(work, exist_ok=True)
    if ctl:
        return control(seed, work)
    counts = {}
    with concurrent.futures.ThreadPoolExecutor(jobs) as ex:
        for name, what, kind, verdict, detail in ex.map(lambda m: mutant(seed, work, m), chosen):
            counts[(kind, verdict)] = counts.get((kind, verdict), 0) + 1
            print(f"{name} {verdict:9} [{kind}] {what}: {detail}", flush=True)
    seen = [m for m in chosen if m[2] in ("alloc", "park")]
    caught = counts.get(("alloc", "CAUGHT"), 0) + counts.get(("park", "CAUGHT"), 0)
    print("summary: " + ", ".join(f"{k[0]} {k[1]} {n}" for k, n in sorted(counts.items())) + f"; the checker caught {caught} of {len(seen)} allocator+park mutants")
    return 0 if caught == len(seen) and not any(k[1] == "BROKEN" for k in counts) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
