#!/usr/bin/env python3
"""Mutation testing of the compiler's checking modules (docs/verification.md, "Mutants of the checkers"; tasks 9.63).

`opt_mutants.py` has 28 hand-made edits of the optimizer. This is the sibling for the modules that make the language's promises:
`typeck`, `effects`, `ownership`, `bounds`, `exhaust`, `resolver`, `contracts`, `linarith` and `rc` of `selfhost/src`. A mutant is a
copy of `selfhost/` with one small source edit, built with a seed compiler; it is *caught* when the compiler it makes behaves
differently from the unmutated one on the corpus, and *survived* otherwise. A survivor is either an equivalent mutant (the edit
changes no behaviour: listed in `check_mutants_equiv.txt` with the reason) or a missing negative test: the corpus gets a program
that kills it.

Operators (on the lines of conditions and returns, in the compact style of `selfhost/`):
  cmp      flip one comparison (`==` and `!=`, `<` and `<=`, `>` and `>=`)
  andor    `and` for `or` and `or` for `and`
  cond     the condition of an `if` or `else if` replaced by `false` (the branch is dropped) or by `true`
  push     delete the `push` of a diagnostic that was just made (the error is never reported)
  const    an integer constant in a condition or a return, one more or one less
  cont     delete a `continue`
  ret      `return true` for `return false` and the other way round

The corpus (`--base` is the unmutated compiler, built from the same tree; its outputs are the reference):
  A  `siq check` of every program of `compiler/tests/diag` (the negative corpus the E-code tests record in `tests/expect`);
  E  `siq check --contracts` of the generated programs with clauses (`fuzz/contracts.py`, seeds 1 to 40), the prover's verdicts;
  P  `siq selfcheck-proofs` (hand-made certificates, `linarith` against brute force) and `siq check --verify-proofs` of `tests/proofs`, `tests/proofs/gives_up.sq` (the give-up paths of `linarith`) and of
     the generated programs of E: the certificate checker of `proofcheck.sq` (9.62) sees every refutation the provers make, so a mutant that
     makes a proof the checker rejects, or changes how many there are, is caught here;
  B  `siq check` of `compiler/tests/bounds` and of the programs of `compiler/tests/lib` (what must stay accepted);
  C  `siq check selfhost` (the compiler's own source: no new false alarm);
  D  (modules whose edits change the code and not only the diagnostics: `rc`, `ownership`, `contracts`, `bounds`) a native build of
     generated programs (seeds 1 to 20 plain, 21 to 40 with clauses): the output of every run must be the same.
  S  the fast cargo tests that exercise the module (`CARGO_TESTS`: for `bounds` `bounds` and `bounds_exact`, for `contracts` and `linarith`
     `contracts`, ...), run with the mutant as `SIQ`; a test binary that fails with the unmutated compiler is not used.  `CHECK_MUTANTS_NO_CARGO=1` skips it.
A tier runs only when the ones before it caught nothing; all the programs of a tier run in a thread pool.

    python check_mutants.py --seed SEED_SIQ --base BASE_SIQ --work DIR [--modules typeck,effects] [--per-module 25]
                            [--rng 1] [--jobs 3] [--list] [--control] [--only typeck-03,effects-11]

`--list` prints the candidates it would build; `--control` builds the unmutated tree and checks that nothing is caught (the corpus
and the two compilers agree). Nothing in the repository changes; DIR is scratch and the mutants are built in it. The score of a
module is caught / (caught + survived), not counting equivalents and mutants that do not build. `CHECK_MUTANTS_KEEP=DIR` keeps the compiler of each survivor in DIR: run the cargo tests of the module (`SIQ=DIR/NAME.exe cargo test --release --test bounds`) and the fuzzer (`run.py --contracts`) with it before calling a survivor a missing test. Standard library only.
"""
import concurrent.futures
import hashlib
import json
import os
import random
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
TESTS = os.path.join(ROOT, "compiler", "tests")
FUZZ = os.path.join(TESTS, "fuzz")
MODULES = ["typeck", "core_cap", "core_lower", "ownership", "bounds", "exhaust", "resolver", "contracts", "linarith", "rc"]
BUILD_TIER = {"rc", "ownership", "contracts", "bounds"}
# tier S: the fast cargo tests that exercise the module (`SIQ=mutant cargo test --release --test NAME`); only those that pass with the
# unmutated compiler are used
CARGO_TESTS = {
    "typeck": ["lang_gaps", "first_try", "places", "trust", "editions", "dyn_trait", "task", "constgen"],
    "core_cap": ["lang_gaps", "first_try", "task", "trust", "effect_flow", "effect_values"],
    "core_lower": ["lang_gaps", "first_try", "task", "trust", "effect_flow", "effect_values"],
    "ownership": ["places", "deep", "first_try", "lang_gaps"],
    "bounds": ["bounds", "bounds_exact", "lang_gaps"],
    "exhaust": ["lang_gaps", "first_try", "editions"],
    "resolver": ["lang_gaps", "first_try", "editions", "dyn_trait"],
    "contracts": ["contracts", "first_try", "proofs"],
    "linarith": ["contracts", "bounds_exact", "proofs"],
    "rc": ["deep", "verify", "places"],
}
EQUIV = os.path.join(HERE, "check_mutants_equiv.txt")


def run(cmd, cwd=None, timeout=60, env=None):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout, env=env)
        return p.returncode, p.stdout.decode("utf-8", "replace").replace("\r\n", "\n"), p.stderr.decode("utf-8", "replace").replace("\r\n", "\n")
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


# ---- the operators -------------------------------------------------------------------------------------------------

CMP = re.compile(r"(?<![<>=!\-])(<=|>=|==|!=|<(?![<])|>(?![>]))(?![=>])")
FLIP = {"==": "!=", "!=": "==", "<=": "<", "<": "<=", ">=": ">", ">": ">="}
COND = re.compile(r"^(\s*(?:\}\s*else\s+)?if )(.*)\{$")
WORD = re.compile(r"\b(and|or)\b")
NUM = re.compile(r"(?<![\w.])\d+(?![\w.])")


def mask(line):
    """The line with the insides of string and character literals replaced by spaces (same length)."""
    out, q = [], None
    i = 0
    while i < len(line):
        c = line[i]
        if q:
            if c == "\\":
                out.append("  ")
                i += 2
                continue
            if c == q:
                q = None
                out.append(c)
            else:
                out.append(" ")
        else:
            if c == '"':
                q = c
            out.append(c)
        i += 1
    return "".join(out)


def candidates(path):
    """[(line index, operator, old line, new line)] for one file."""
    lines = open(path, "rb").read().decode("utf-8").split("\n")
    out = []
    for i, line in enumerate(lines):
        s = line.strip()
        if s.startswith("//") or not s:
            continue
        m = mask(line)
        is_cond = bool(re.match(r"^\s*(\}\s*else\s+)?(if|while) ", m)) and " let " not in m
        is_ret = s.startswith("return ")
        if s == "continue":
            out.append((i, "cont", line, ""))
        if re.fullmatch(r"\s*\w[\w.]*\.push\(d\)", line) and any("diag." in lines[j] for j in range(max(0, i - 8), i)):
            out.append((i, "push", line, ""))
        if s == "return true" or s == "return false":
            out.append((i, "ret", line, line.replace("true", "TMP").replace("false", "true").replace("TMP", "false")))
        mt = re.match(r"^(\s*return \()(true|false)(,.*)$", line)   # `return (false, ..)`: a prover that answers with a certificate too
        if mt:
            out.append((i, "ret", line, mt.group(1) + ("false" if mt.group(2) == "true" else "true") + mt.group(3)))
        if not (is_cond or is_ret):
            continue
        for mm in CMP.finditer(m):
            out.append((i, "cmp", line, line[:mm.start()] + FLIP[mm.group(1)] + line[mm.end():]))
        for mm in WORD.finditer(m):
            out.append((i, "andor", line, line[:mm.start()] + ("or" if mm.group(1) == "and" else "and") + line[mm.end():]))
        for mm in NUM.finditer(m):
            n = int(mm.group(0))
            for d in (1, -1):
                if n + d >= 0 and n < 1000:
                    out.append((i, "const", line, line[:mm.start()] + str(n + d) + line[mm.end():]))
        c = COND.match(line)
        if c and " let " not in c.group(2) and not c.group(2).lstrip().startswith("let "):
            for v in ("false", "true"):
                if c.group(2).strip() != v:
                    out.append((i, "cond", line, c.group(1) + v + "{"))
    return out


def key_of(module, file, op, old, new, prev=""):
    """The identity of a mutant for the list of equivalent ones: the module, the operator, the line and what it became, and the line
    before it (a deleted `continue` is the same text in many places)."""
    return f"{module}/{file}|{op}|{old.strip()}|{new.strip()}|{prev.strip()[:70]}"


_LINES = {}


def key_for(e):
    name, module, file, i, op, old, new = e
    if file not in _LINES:
        _LINES[file] = open(os.path.join(ROOT, "selfhost", "src", file), "rb").read().decode("utf-8").split(chr(10))
    return key_of(module, file, op, old, new, _LINES[file][i - 1] if i else "")


def load_equiv():
    keys = {}
    if os.path.exists(EQUIV):
        for l in open(EQUIV, encoding="utf-8").read().split("\n"):
            if l.strip() and not l.startswith("#"):
                k, _, why = l.partition("  # ")
                keys[k.strip()] = why.strip()
    return keys


def sample(module, per_module, rng_seed):
    """The mutants of a module: a seeded sample of the candidates, the same on every run while the sources do not change."""
    file = module + ".sq"
    path = os.path.join(ROOT, "selfhost", "src", file)
    cands = candidates(path)
    rnd = random.Random(f"{rng_seed}:{module}")
    # take the operators in turn so that the rare ones (push, cont, ret) are not drowned by the comparisons
    by_op = {}
    for c in cands:
        by_op.setdefault(c[1], []).append(c)
    for v in by_op.values():
        rnd.shuffle(v)
    order, out = sorted(by_op), []
    while len(out) < per_module * 3 and any(by_op.values()):
        for op in order:
            if by_op[op]:
                out.append(by_op[op].pop())
    return [(f"{module}-{n + 1:02d}", module, file) + c for n, c in enumerate(out)]


# ---- the corpus ------------------------------------------------------------------------------------------------------

class Corpus:
    def __init__(self, base, work):
        self.base, self.work = base, work
        self.tiers = []   # (name, [job]) where a job is (label, argv, cwd)
        self.ref = {}
        self.cargo_ok = set()   # the test binaries that pass with the unmutated compiler
        os.makedirs(work, exist_ok=True)

    def collect(self):
        diag = os.path.join(TESTS, "diag")
        self.tiers.append(("A diag", [(f"diag/{f}", ["check", f], diag) for f in sorted(os.listdir(diag)) if f.endswith(".sq")]))
        ann = os.path.join(self.work, "annot")
        os.makedirs(ann, exist_ok=True)
        jobs = []
        for first in (1, 21):
            p = os.path.join(ann, f"c{first}.sq")
            if not os.path.exists(p):
                code, out, err = run([sys.executable, "-I", os.path.join(FUZZ, "contracts.py"), "--siq", self.base, "--work", os.path.join(ann, f"w{first}"), str(first), "20"],
                                     timeout=1200, env=dict(os.environ, PYTHONUTF8="1"))
                if code != 0:
                    raise SystemExit("contracts.py failed: " + err[-300:])
                open(p, "w", encoding="utf-8", newline="\n").write(out)
                shutil.rmtree(os.path.join(ann, f"w{first}"), ignore_errors=True)
            jobs.append((f"annot/c{first}", ["check", "--contracts", f"c{first}.sq"], ann))
        self.tiers.append(("E contracts", jobs))
        pj = [("selfcheck-proofs", ["selfcheck-proofs"], ROOT),
              ("verify refutations", ["check", "--verify-proofs", "compiler/tests/proofs/refutations.sq"], ROOT),
              ("gives up", ["check", "compiler/tests/proofs/gives_up.sq"], ROOT)]
        for first in (1, 21):
            pj.append((f"verify annot/c{first}", ["check", "--verify-proofs", "--contracts", f"c{first}.sq"], ann))
        self.tiers.append(("P proofs", pj))
        bj = []
        for d in ("bounds", "lib"):
            dd = os.path.join(TESTS, d)
            bj += [(f"{d}/{f}", ["check", f], dd) for f in sorted(os.listdir(dd)) if f.endswith(".sq")]
        self.tiers.append(("B accepted", bj))
        self.tiers.append(("C selfhost", [("selfhost", ["check", "selfhost"], ROOT)]))
        plain = os.path.join(ann, "p1.sq")
        if not os.path.exists(plain):
            code, out, err = run([sys.executable, "-I", os.path.join(FUZZ, "gen.py"), "1", "20"], env=dict(os.environ, PYTHONUTF8="1"))
            open(plain, "w", encoding="utf-8", newline="\n").write(out)
        self.build_jobs = [("build p1", plain, 1, 20), ("build c21", os.path.join(ann, "c21.sq"), 21, 20)]

    def cargo(self, exe, test, scratch):
        env = dict(os.environ, SIQ=exe, SIQOD_TEST_TMP=os.path.join(self.work, "cargo_tmp"), PYTHONUTF8="1")
        os.makedirs(env["SIQOD_TEST_TMP"], exist_ok=True)
        code, out, err = run(["cargo", "test", "--release", "--test", test], cwd=os.path.join(ROOT, "compiler"), timeout=600, env=env)
        return code == 0

    def output(self, exe, job):
        label, argv, cwd = job
        code, out, err = run([exe] + argv, cwd=cwd, timeout=90)
        return f"{code}\n{out}\n{err}"

    def baseline(self):
        for name, jobs in self.tiers:
            with concurrent.futures.ThreadPoolExecutor(4) as ex:
                for job, text in zip(jobs, ex.map(lambda j: self.output(self.base, j), jobs)):
                    self.ref[job[0]] = text
        for label, src, first, n in self.build_jobs:
            self.ref[label] = self.build_run(self.base, src, first, n, os.path.join(self.work, "base_build"))
        if os.environ.get("CHECK_MUTANTS_NO_CARGO"):
            return
        for t in sorted({t for ts in CARGO_TESTS.values() for t in ts}):
            if self.cargo(self.base, t, None):
                self.cargo_ok.add(t)
            else:
                print(f"cargo test {t} does not pass with the unmutated compiler: not used", flush=True)

    def build_run(self, exe, src, first, n, scratch):
        os.makedirs(scratch, exist_ok=True)
        x = os.path.join(scratch, "prog" + (".exe" if os.name == "nt" else ""))
        if os.path.exists(x):
            os.remove(x)
        code, out, err = run([exe, "build", src, "-o", x], cwd=scratch, timeout=300)
        text = f"build {code}\n" + ("" if code == 0 else (out + err)[:2000])
        if code == 0:
            for k in range(first, first + n):
                c2, o2, e2 = run([x, str(k)], cwd=scratch, timeout=60)
                text += f"#run {k} {c2}\n{o2}" + "".join(l + "\n" for l in e2.split("\n") if l.startswith("error: "))
        return text

    def judge(self, exe, module, scratch):
        """The name of the tier that caught the mutant and a line about the first difference, or None."""
        for name, jobs in self.tiers:
            with concurrent.futures.ThreadPoolExecutor(4) as ex:
                res = list(ex.map(lambda j: self.output(exe, j), jobs))
            for job, text in zip(jobs, res):
                if text != self.ref[job[0]]:
                    return name, f"{job[0]}: " + first_diff(self.ref[job[0]], text)
        if module in BUILD_TIER:
            for label, src, first, n in self.build_jobs:
                text = self.build_run(exe, src, first, n, scratch)
                if text != self.ref[label]:
                    return "D build", f"{label}: " + first_diff(self.ref[label], text)
        for t in CARGO_TESTS.get(module, []):
            if t in self.cargo_ok and not self.cargo(exe, t, None):
                return "S cargo", f"`cargo test --test {t}` fails"
        return None


def first_diff(a, b):
    la, lb = a.split("\n"), b.split("\n")
    for i in range(max(len(la), len(lb))):
        x = la[i] if i < len(la) else "<end>"
        y = lb[i] if i < len(lb) else "<end>"
        if x != y:
            return f"line {i + 1}: {x[:70]!r} became {y[:70]!r}"
    return "?"


# ---- the mutants -----------------------------------------------------------------------------------------------------

def apply_edit(work, name, edit):
    _, module, file, i, op, old, new = edit
    dst = os.path.join(work, name)
    shutil.rmtree(dst, ignore_errors=True)
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    path = os.path.join(dst, "src", file)
    lines = open(path, "rb").read().decode("utf-8").split("\n")
    assert lines[i] == old
    if op in ("push", "cont"):
        del lines[i]
    else:
        lines[i] = new
    open(path, "wb").write("\n".join(lines).encode("utf-8"))
    return dst


def one(seed, corpus, work, edit):
    name, module, file, i, op, old, new = edit
    t0 = time.time()
    if edit[3] is None:   # the control
        dst = os.path.join(work, name)
        shutil.rmtree(dst, ignore_errors=True)
        shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    else:
        dst = apply_edit(work, name, edit)
    exe = os.path.join(dst, "m.exe" if os.name == "nt" else "m")
    code, out, err = run([seed, "build", "-o", exe], cwd=dst, timeout=900)
    if code != 0:
        shutil.rmtree(dst, ignore_errors=True)
        return name, "BROKEN", "does not build: " + ((out + err).strip().splitlines() or ["?"])[-1][:100], time.time() - t0
    r = corpus.judge(exe, module, os.path.join(dst, "run"))
    keep = os.environ.get("CHECK_MUTANTS_KEEP")
    if keep and not r:   # a survivor's compiler, for the tests that are not in the corpus (cargo tests, the fuzzer)
        os.makedirs(keep, exist_ok=True)
        shutil.copy(exe, os.path.join(keep, name + (".exe" if os.name == "nt" else "")))
    shutil.rmtree(dst, ignore_errors=True)
    if r:
        return name, "CAUGHT", f"{r[0]}: {r[1]}", time.time() - t0
    return name, "SURVIVED", "", time.time() - t0


def describe(edit):
    name, module, file, i, op, old, new = edit
    shown = "(line deleted)" if op in ("push", "cont") else new.strip()
    if i is None:
        return "(the unmutated tree)"
    return f"{file}:{i + 1} [{op}] {old.strip()}  ==>  {shown}"


def main(argv):
    a = {"jobs": 3, "per-module": 25, "rng": "1", "modules": MODULES}
    flags = {"--list": False, "--control": False}
    i = 0
    while i < len(argv):
        k = argv[i]
        if k in flags:
            flags[k] = True
            i += 1
        elif k in ("--seed", "--base", "--work", "--rng", "--only", "--at"):
            a[k[2:]] = argv[i + 1]
            i += 2
        elif k == "--jobs":
            a["jobs"] = int(argv[i + 1]); i += 2
        elif k == "--per-module":
            a["per-module"] = int(argv[i + 1]); i += 2
        elif k == "--modules":
            a["modules"] = argv[i + 1].split(","); i += 2
        else:
            print(__doc__)
            return 2
    equiv = load_equiv()
    edits = []
    for m in a["modules"]:
        edits += sample(m, a["per-module"], a["rng"])
    if "at" in a:   # every mutant of the source lines `--at typeck.sq:5506,ownership.sq:140`: to check that a new test kills the mutant of a survivor
        edits = []
        for spec in a["at"].split(","):
            file, _, n = spec.partition(":")
            mod = file[:-3]
            edits += [(f"{mod}-at{n}-{k + 1}", mod, file) + c for k, c in enumerate(c for c in candidates(os.path.join(ROOT, "selfhost", "src", file)) if c[0] + 1 == int(n))]
        a["modules"] = sorted({e[1] for e in edits})
        a["per-module"] = 99
    if "only" in a:
        edits = [e for e in edits if e[0] in a["only"].split(",")]
    if flags["--list"]:
        for e in edits:
            if len([x for x in edits if x[1] == e[1] and x[0] <= e[0]]) <= a["per-module"]:
                print(e[0], describe(e))
        return 0
    if "seed" not in a or "base" not in a or "work" not in a:
        print(__doc__)
        return 2
    seed, base, work = os.path.abspath(a["seed"]), os.path.abspath(a["base"]), os.path.abspath(a["work"])
    os.makedirs(work, exist_ok=True)
    corpus = Corpus(base, os.path.join(work, "corpus"))
    corpus.collect()
    corpus.baseline()
    print(f"corpus: {sum(len(j) for _, j in corpus.tiers)} programs checked, {len(corpus.build_jobs)} built and run", flush=True)
    if flags["--control"]:
        edits = [("control", "rc", "rc.sq", None, "none", "", "")]
    else:
        # per module the first `per-module` that build (a candidate that does not build is replaced by the next one)
        pass
    per = {}
    results = []
    todo = list(edits)
    chosen_count = {m: 0 for m in a["modules"]}
    active = []
    t0 = time.time()
    with concurrent.futures.ThreadPoolExecutor(a["jobs"]) as ex:
        pending = {}
        def submit(e):
            f = ex.submit(one, seed, corpus, work, e)
            pending[f] = e
        # first wave: the first per-module candidates of each module; replacements for the broken ones follow
        queue = {m: [e for e in todo if e[1] == m] for m in a["modules"]}
        want = {m: a["per-module"] for m in a["modules"]}
        if flags["--control"]:
            queue = {"rc": todo}
            want = {"rc": 1}
        for m in queue:
            for _ in range(want[m]):
                if queue[m]:
                    submit(queue[m].pop(0))
        while pending:
            done, _ = concurrent.futures.wait(list(pending), return_when=concurrent.futures.FIRST_COMPLETED)
            for f in done:
                e = pending.pop(f)
                name, verdict, detail, secs = f.result()
                m = e[1]
                if verdict == "BROKEN" and queue[m]:
                    submit(queue[m].pop(0))
                key = key_for(e)
                if verdict == "SURVIVED" and key in equiv:
                    verdict, detail = "EQUIVALENT", equiv[key]
                results.append((name, m, verdict, e))
                print(f"{name} {verdict:10} {describe(e)}  {detail}  ({secs:.0f}s)", flush=True)
    print(f"{len(results)} mutants in {time.time() - t0:.0f}s")
    print("module      caught survived equivalent broken  score")
    for m in a["modules"]:
        c = {v: sum(1 for r in results if r[1] == m and r[2] == v) for v in ("CAUGHT", "SURVIVED", "EQUIVALENT", "BROKEN")}
        n = c["CAUGHT"] + c["SURVIVED"]
        print(f"{m:11} {c['CAUGHT']:6} {c['SURVIVED']:8} {c['EQUIVALENT']:10} {c['BROKEN']:6}  " + (f"{100 * c['CAUGHT'] / n:.0f}%" if n else "-"))
    surv = [r for r in results if r[2] == "SURVIVED"]
    if surv:
        print("survivors (key for check_mutants_equiv.txt):")
        for name, m, v, e in sorted(surv):
            print(f"  {name} {describe(e)}")
            print(f"    key: {key_for(e)}")
    return 0 if not surv else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
