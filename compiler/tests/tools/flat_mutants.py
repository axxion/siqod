#!/usr/bin/env python3
"""Mutation test of `--flat-lists` (docs/performance.md, 9.20 S2h and S2i): each mutant is a copy of `selfhost/` with a few characters of one
rule changed, built with a seed compiler; the programs of `compiler/tests/flatlist/` must notice. A mutant is caught when one of them does not
build with `--flat-lists` or prints something else than its `.out` file (which the interpreter prints as well), on one thread and on six.

    python flat_mutants.py --seed PATH --work DIR [--only lent,mutplace] [--wsl]
    python flat_mutants.py --check

PATH is a compiler that can build `selfhost/`, DIR a scratch directory (deleted at the end). Nothing in the repository is changed. `--wsl` (on
Windows) runs the programs as Linux ones: which registers a call changes differs, so the mutants `lastreg_*` are of one system each.
`--check` builds nothing: it says which edits no longer match the sources. Standard library only.
"""
import os
import shutil
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", ".."))
RELOAD = "a.load(B64,RSI,x64.mem_base(RSP,24))\nrow_words(mut a,RCX,x64.mem_base(RSP,16))\na.jmp(next)"

# (name, what, file, old, new): `old` must occur exactly once in the file.
MUTANTS = [
    ("lent", "a field is owned by the function where its struct was lent", "opt_row.sq", "lent.push(f.borrowed[j])\nparts.push(nv)", "lent.push(false)\nparts.push(nv)"),
    ("mutplace", "the places of the `mut` parameters behind a struct are not moved", "opt_row.sq", "g.mut_params=f.mut_params.map(|m|place[m])", "g.mut_params=f.mut_params"),
    ("key", "one copy of a function for every choice of parameters", "opt_row.sq", 'let key="{c.1}:{c.2}"', 'let key="{c.1}"'),
    ("frame_count", "a struct in the frame has a count of 1: a callee that takes it frees it", "codegen.sq", "self.a.store_imm(B64,x64.mem_base(RAX,0),-1)\nfor k in 0..args.len(){\nself.store_field(8+8*k,args[k])",
     "self.a.store_imm(B64,x64.mem_base(RAX,0),1)\nfor k in 0..args.len(){\nself.store_field(8+8*k,args[k])"),
    ("frame_slots", "all structs in a frame share their slots", "codegen.sq", "self.held_at.insert(v,self.fsave)\nself.fsave+=parts.len()+1", "self.held_at.insert(v,al.slots+concat_parts+lane_slots)\nif self.fsave<al.slots+concat_parts+lane_slots+parts.len()+1{\nself.fsave=al.slots+concat_parts+lane_slots+parts.len()+1\n}"),
    ("frame_word", "the slots of a struct in the frame have no room for the count", "codegen.sq", "self.fsave+=parts.len()+1", "self.fsave+=parts.len()"),
    ("frame_waits", "a function that waits gets a pointer into a frame that is gone", "opt_row.sq", "and not waits[g]and", "and"),
    ("frame_texts", "a struct with texts in the frame: nobody releases them", "opt_row.sq", "fn scalars(cx:tyctx.Cx,t:types.Ty)->Bool{\ncx.str_row(t).0==0", "fn scalars(cx:tyctx.Cx,t:types.Ty)->Bool{\ncx.str_row(t).0>=0"),
    ("row_order", "a struct of the fields of a row in another order is taken for the row", "opt.sq", "if(op.1!=1 and op.1!=2)or op.0!=j or", "if(op.1!=1 and op.1!=2)or"),
    ("row_same", "a struct of the fields of two rows is taken for the first", "opt.sq", "or a.len()!=2 or j>0 and(a[0]!=list or a[1]!=at)or", "or a.len()!=2 or"),
    ("row_type", "a row of another type is taken for the struct", "opt.sq", "if fits and list_elem(f.ty(list))==some(f.ty(v)){", "if fits{"),
    ("row_test", "a whole row is read without the test of the index", "opt.sq", 'IBuiltin(if tested{"index"}else{"index_unchecked"},[list,at])', 'IBuiltin(if tested{"index_unchecked"}else{"index_unchecked"},[list,at])'),
    ("swapcheck", "an exchange without the test of the second index", "opt.sq", 'IBuiltin("List.fld.0",[xs,r.1])', 'IBuiltin("List.fldu.0",[xs,r.1])'),
    ("swapidx", "an exchange with the row of another index", "opt.sq", "if not reads_row(f,x,xs,first.1)or not reads_row(f,y,xs,last.1){", "if not reads_row(f,x,xs,first.1){"),
    ("swapunique", "rows change places in a list that others hold", "runtime.sq", "a.alu_mi(x64.ALU_CMP,B64,x64.mem_base(RDI,0),1)\na.jcc(x64.CC_E,ours)\n", "a.jmp(ours)\n"),
    ("swapkind", "the list of an exchange is not taken over", "rc.sq", '"insert_at","swap_rows"', '"insert_at"'),
    ("insowned", "an inserted row does not own its texts", "codegen.sq", "if d!=0{d|runtime.ROW_OWNED}else{fw})\nself.a.call(if d!=0{self.h.fs_insert_at}", "if d!=0{d}else{fw})\nself.a.call(if d!=0{self.h.fs_insert_at}"),
    ("insshift", "an inserted row starts a word early", "codegen.sq", "d=d|runtime.ROW_OWNED\nfor j in 0..fw{\nself.into(RCX,fs[j])\nself.a.store(B64,x64.mem_base(RSP,16+8*j),RCX)",
     "d=d|runtime.ROW_OWNED\nfor j in 0..fw{\nself.into(RCX,fs[j])\nself.a.store(B64,x64.mem_base(RSP,8+8*j),RCX)"),
    ("block", "the texts of a block of rows are counted for its first row", "runtime.sq", "a.bind(block_end)\na.imul_rr(B64,RSI,RCX)", "a.bind(block_end)"),
]
# `fs_drop` loads its registers again after the release of a text; what a release changes depends on the system (rdi, r9 and rdx on Windows, rdi, r9 and rsi on Linux).
SYSTEMS = {"lastreg_rdi": "both", "lastreg_r9": "both", "lastreg_rdx": "windows", "lastreg_rsi": "linux"}


def edits():
    out = list(MUTANTS)
    text = source("runtime.sq")
    at = text.index(RELOAD)
    for reg in ("RDI", "R9", "RDX", "RSI"):
        # The line that loads `reg`, among the few before the jump (the one of rsi is the first of `RELOAD`).
        start = text.rindex("a.load(B64,%s,x64.mem_base(RSP," % reg, 0, at + 8)
        old = text[start:at + len(RELOAD)]
        out.append(("lastreg_" + reg.lower(), "%s is not loaded again after the release of a text" % reg.lower(), "runtime.sq", old, old.split("\n", 1)[1]))
    return out


def source(name):
    with open(os.path.join(ROOT, "selfhost", "src", name), encoding="utf-8", newline="") as f:
        return f.read()


def check():
    bad = 0
    for name, _what, file, old, new in edits():
        n = source(file).count(old)
        if n != 1 or old == new:
            print("%s: the text occurs %d times in %s" % (name, n, file))
            bad += 1
    return bad


def programs():
    d = os.path.join(ROOT, "compiler", "tests", "flatlist")
    return [os.path.join(d, n[:-3]) for n in sorted(os.listdir(d)) if n.endswith(".out")]


def caught(siq, work, wsl):
    """What the first program that notices says, or None."""
    exe = os.path.join(work, "p.elf" if wsl else "p.exe")
    # The programs that noticed most of the mutants go first.
    first = ["frames", "rowargs", "moves", "big_texts", "texts"]
    for p in sorted(programs(), key=lambda q: first.index(os.path.basename(q)) if os.path.basename(q) in first else 9):
        name = os.path.basename(p)
        cmd = [siq, "build", p + ".sq", "-o", exe, "--flat-lists", "--check-leaks"] + (["--target", "linux"] if wsl else [])
        try:
            o = subprocess.run(cmd, capture_output=True, timeout=300)
        except subprocess.TimeoutExpired:
            return name + ": the build does not end"
        if o.returncode != 0:
            return name + ": does not build"
        with open(p + ".out", encoding="utf-8") as f:
            want = f.read()
        for threads in ("1", "6"):
            run = [exe]
            env = dict(os.environ, SIQ_THREADS=threads)
            if wsl:
                at = "/mnt/" + exe[0].lower() + exe[2:].replace("\\", "/")
                run = ["wsl", "-d", "Ubuntu", "--", "env", "SIQ_THREADS=" + threads, at]
            try:
                r = subprocess.run(run, capture_output=True, env=env, timeout=60)
            except subprocess.TimeoutExpired:
                return "%s: does not end on %s threads" % (name, threads)
            got = r.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
            err = r.stderr.decode("utf-8", "replace").replace("\r\n", "\n")
            if r.returncode != 0:
                got += "trap: " + err.split("\n")[0].replace("error: ", "", 1) + "\n"
            elif err:
                got += err
            if got != want:
                return "%s on %s threads (exit %d)" % (name, threads, r.returncode)
    return None


def main():
    if "--check" in sys.argv:
        return 1 if check() else 0
    opt = {sys.argv[i]: sys.argv[i + 1] for i in range(1, len(sys.argv) - 1) if sys.argv[i] in ("--seed", "--work", "--only")}
    wsl = "--wsl" in sys.argv
    system = "windows" if os.name == "nt" and not wsl else "linux"
    seed, work = os.path.abspath(opt["--seed"]), os.path.abspath(opt["--work"])
    only = opt.get("--only", "").split(",") if "--only" in opt else None
    if check():
        return 1
    survived = []
    os.makedirs(work)
    try:
        for name, what, file, old, new in [("none", "no edit: nothing may be caught", None, "", "")] + edits():
            if only and name not in only or SYSTEMS.get(name, "both") not in ("both", system):
                continue
            tree = os.path.join(work, "src")
            shutil.rmtree(tree, ignore_errors=True)
            shutil.copytree(os.path.join(ROOT, "selfhost"), tree)
            if file:
                with open(os.path.join(tree, "src", file), "w", encoding="utf-8", newline="") as f:
                    f.write(source(file).replace(old, new))
            siq = os.path.join(work, "siq.exe")
            o = subprocess.run([seed, "build", tree, "-o", siq], capture_output=True, text=True, encoding="utf-8", errors="replace")
            if o.returncode != 0:
                print("%-12s does not build: %s" % (name, o.stderr[:300]), flush=True)
                survived.append(name)
                continue
            by = caught(siq, work, wsl)
            print("%-12s %-9s %s (%s)" % (name, "caught" if by else "SURVIVED" if file else "clean", by or "", what), flush=True)
            if (by is None) == bool(file):
                survived.append(name)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print("all caught" if not survived else "not as expected: " + ", ".join(survived))
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
