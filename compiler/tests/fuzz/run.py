#!/usr/bin/env python3
"""Differential driver: generated programs on every backend, compared with the interpreter (see docs/fuzzing.md).

    python run.py --siq PATH --work DIR --seeds FIRST COUNT [--batch 20] [--jobs 8]
                  [--backends interp-noopt,interp-copy,interp-copy-noopt,native,native-noopt,native-flat,native-flat-noopt,native-boxed,native-threads,wasm,arm64,rv64,mac] [--emi | --contracts]

Programs are generated in batches (one file, one `main` that runs them in turn and prints `#seed` before each), built
once per backend and run once. A trap or a crash ends a run: the driver reads the segment of every program it saw, then
runs again from the seed after the one that ended the run. Per program the outcome is (stdout, exit status, the first
`error:` line of standard error); the interpreter's is the oracle and every other backend must equal it.
`native-threads` runs the native executable with SIQ_THREADS=1 and 8 (only for batches that use tasks). `arm64` and `rv64`
run cross-built executables under qemu in WSL (`wsl_run.sh`), `mac` runs a macOS build over ssh (`mac_run.sh`); both in
waves of batches (one remote call per wave). `--emi` compares each program with an equivalent variant (dead code, identity
wrappers, reordered independent statements; see emi.py) on the same backend.
`--contracts` runs the second pass of `contracts.py` first (clauses and effect lists that hold for each program's run: 9.64); the
programs are then the annotated ones, they must print what the plain ones print, and `interp-keep` and `native-keep` (no proved test
removed) must agree with the oracle.
`--pairwise` runs each of the backends interp, native, wasm, arm64, rv64 and mac once per pass subset of `--opt=` in `PAIRWISE` (9.30),
as `native@K`: the six subsets hold every pair of passes in all four states.
Findings go to DIR/findings: `seed-N.sq` (that program alone) and `findings.jsonl` (one line per mismatch).
"""
import argparse
import concurrent.futures
import itertools
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

IS_WIN = os.name == 'nt'
LOCK = threading.Lock()
STATS = {}
REMOTE = ('arm64', 'rv64', 'mac')
# the findings of the second pass (contracts.py) that need the variant with one thing wrong to be read
NEG_VARIANT = {'checker-accepts-undeclared-effect': ('negE',), 'checker-accepts-nopanic-that-panicked': ('negE',),
               'prover-proves-false-clause': ('negC',), 'false-clause-not-checked': ('negC', 'negA')}


CAP = None   # the reducer sets a short limit for every command


def sh(cmd, cwd, timeout=300, env=None, shell=False):
    if CAP:
        timeout = min(timeout, CAP)
    e = dict(os.environ)
    if env:
        e.update(env)
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout, env=e, shell=shell)
        return p.returncode, p.stdout.decode('utf-8', 'replace').replace('\r\n', '\n'), p.stderr.decode('utf-8', 'replace').replace('\r\n', '\n')
    except subprocess.TimeoutExpired:
        return 'timeout', '', ''


def trap_line(err):
    ls = [l for l in err.split('\n') if l.startswith('error: ')]
    return ls[-1][7:] if ls else ''


def parse_segments(out):
    """[(seed, text)] from the `#seed` markers."""
    segs = []
    cur = None
    buf = []
    for line in out.split('\n'):
        m = re.fullmatch(r'#(\d+)', line)
        if m:
            if cur is not None:
                segs.append((cur, '\n'.join(buf)))
            cur, buf = int(m.group(1)), []
        else:
            buf.append(line)
    if cur is not None:
        segs.append((cur, '\n'.join(buf)))
    return segs


def run_segments(run_from, first, last):
    """Outcomes {seed: (stdout, status, trap)} of seeds first..last, running again after each one that ends the run."""
    res = {}
    start = first
    while start <= last:
        st, out, err = run_from(start)
        segs = parse_segments(out)
        for k, text in segs:
            res[k] = (text, 0, '')
        if st == 0 and segs and segs[-1][0] == last:
            break
        k = segs[-1][0] if segs and segs[-1][0] >= start else start
        text = res[k][0] if k in res else ''
        res[k] = (text, st if st != 0 else 'noend', trap_line(err) if st != 'timeout' else 'timeout')
        start = k + 1
    return res


def gen_file(path, first, count, emi=False, post=None):
    import blocks
    text = blocks.build_file(first, count, emi, (), post)
    with open(path, 'w', encoding='utf-8', newline='\n') as f:
        f.write(text)


class Interp:
    def __init__(self, name, flags):
        self.name, self.flags = name, flags

    def prepare(self, ctx, src, wd):
        def run_from(start):
            return sh([ctx.siq, 'run', src] + self.flags + ['--', str(start)], wd, 300)
        return None, run_from


class Native:
    def __init__(self, name, flags, env=None, target=None):
        self.name, self.flags, self.env, self.target = name, flags, env or {}, target

    def exe(self, wd):
        return os.path.join(wd, 'prog_' + re.sub(r'\W', '_', self.name) + ('.exe' if IS_WIN and not self.target else ''))

    def build(self, ctx, src, wd):
        exe = self.exe(wd)
        cmd = [ctx.siq, 'build', src, '-o', exe] + self.flags + (['--target', self.target] if self.target else [])
        st, out, err = sh(cmd, wd, 600)
        if st != 0:
            return f"build failed ({st}): {(out + err).strip()[:600]}", None
        return None, exe

    def prepare(self, ctx, src, wd):
        err, exe = self.build(ctx, src, wd)
        if err:
            return err, None

        def run_from(start):
            return sh([exe, str(start)], wd, 120, self.env)
        return None, run_from


class Wasm:
    def __init__(self, name='wasm', flags=()):
        self.name, self.flags = name, list(flags)

    def prepare(self, ctx, src, wd):
        mod = os.path.join(wd, 'prog.wasm')
        st, out, err = sh([ctx.siq, 'build', src, '--target', 'wasm', '-o', mod] + self.flags, wd, 600)
        if st != 0:
            if 'E0218' in err:
                return 'refused', None
            return f"build failed ({st}): {(out + err).strip()[:600]}", None
        node = ['node', '--no-warnings', os.path.join(ctx.tests, 'wasm_node.mjs')]

        def run_from(start):
            return sh(node + [mod, str(start)], wd, 180)
        return None, run_from


LOCAL = {
    'interp-noopt': lambda: Interp('interp-noopt', ['--no-opt']),
    # the always-copy oracle (9.22): the interpreter that updates nothing in place and shares nothing it can copy
    'interp-copy': lambda: Interp('interp-copy', ['--always-copy']),
    'interp-copy-noopt': lambda: Interp('interp-copy-noopt', ['--always-copy', '--no-opt']),
    'native': lambda: Native('native', []),
    'native-noopt': lambda: Native('native-noopt', ['--no-opt']),
    # `--flat-lists` (9.20 S1b, internal): a List of a struct of scalars holds its rows in the list (x86-64 only)
    'native-flat': lambda: Native('native-flat', ['--flat-lists']),
    'native-flat-noopt': lambda: Native('native-flat-noopt', ['--flat-lists', '--no-opt']),
    # `--no-flat-lists` (9.20 S1e: the flat layout is the default on x86-64 Windows and Linux): the boxed elements of before
    'native-boxed': lambda: Native('native-boxed', ['--no-flat-lists']),
    # with `--contracts`: every test of a contract kept, also those the prover proved (9.64): same output as the default build
    'interp-keep': lambda: Interp('interp-keep', ['--opt=all,keep_contracts']),
    'native-keep': lambda: Native('native-keep', ['--opt=all,keep_contracts', '--verify']),
    'wasm': lambda: Wasm(),
}
# 9.30: the passes of `--opt=` (the list `siq help` names) in six subsets that hold every pair of passes in all four states (both on, both off,
# one of each): the first row is no pass, and each pass is on in three of the other five rows, a different three for every pass.
PASSES = ('fold', 'params', 'branch', 'cfg', 'dce', 'sroa', 'inline', 'loop', 'pure', 'memo')
_ON = list(itertools.combinations(range(5), 3))
PAIRWISE = [''] + [','.join(p for p, rows in zip(PASSES, _ON) if r in rows) for r in range(5)]


def backend(name):
    """The local backend `name`; `interp@K`, `native@K` and `wasm@K` are it with the pass subset `PAIRWISE[K]`."""
    if '@' not in name:
        return LOCAL[name]()
    base, k = name.split('@')
    flags = ['--opt=' + (PAIRWISE[int(k)] or 'none')]
    if base == 'interp':
        return Interp(name, flags)
    if base == 'native':
        return Native(name, flags + ['--verify'])
    if base == 'wasm':
        return Wasm(name, flags)
    raise KeyError(name)


TARGET = {'arm64': 'linux-arm64', 'rv64': 'linux-riscv64', 'mac': 'macos'}


class Ctx:
    pass


def bump(key, n=1):
    with LOCK:
        STATS[key] = STATS.get(key, 0) + n


def record(ctx, seed, backend, kind, detail, emi=False):
    with LOCK:
        os.makedirs(ctx.findings, exist_ok=True)
        with open(os.path.join(ctx.findings, 'findings.jsonl'), 'a', encoding='utf-8') as f:
            f.write(json.dumps({'seed': seed, 'backend': backend, 'kind': kind, 'detail': detail}, ensure_ascii=False) + '\n')
    p = os.path.join(ctx.findings, f'seed-{seed}.sq')
    if not os.path.exists(p):
        gen_file(p, seed, 1, False, ctx.posts.get(seed))
    if kind in NEG_VARIANT and seed in ctx.posts:
        for v in NEG_VARIANT[kind]:
            gen_file(os.path.join(ctx.findings, f'seed-{seed}.{v}.sq'), seed, 1, False, ctx.p2s[seed].post(v))
    if emi:
        gen_file(os.path.join(ctx.findings, f'seed-{seed}.emi.sq'), seed, 1, True)


def diff_text(a, b):
    la, lb = a.split('\n'), b.split('\n')
    for i in range(max(len(la), len(lb))):
        x = la[i] if i < len(la) else '<end>'
        y = lb[i] if i < len(lb) else '<end>'
        if x != y:
            return f"line {i + 1}: {x!r} vs oracle {y!r}"
    return 'equal'


def unnumbered(run):
    """A run whose failed assertion, quoted from the source, names the variables without the counter of the generator (a variant counts on)."""
    if run and str(run[2]).startswith('assertion failed'):
        return run[0], run[1], re.sub(r'\b([a-z]+)\d+\b', r'\1', run[2])
    return run


def compare(ctx, name, first, last, got, oracle, emi=False):
    for s in range(first, last + 1):
        bump(f'compared:{name}')
        if got.get(s) != oracle.get(s) and not (emi and unnumbered(got.get(s)) == unnumbered(oracle.get(s))):
            g, o = got.get(s, ('', 'missing', '')), oracle.get(s, ('', 'missing', ''))
            detail = f"status {g[1]} vs {o[1]}, trap {g[2]!r} vs {o[2]!r}; " + diff_text(g[0], o[0])
            record(ctx, s, name, 'emi-mismatch' if emi else 'mismatch', detail, emi)
            bump(f'mismatch:{name}')


class Pending:
    pass


def phase1(ctx, first, count):
    """Generate, check, run the oracle and the local backends; build the executables of the remote ones."""
    last = first + count - 1
    wd = os.path.join(ctx.work, f"b{first}")
    shutil.rmtree(wd, ignore_errors=True)
    os.makedirs(wd)
    src = os.path.join(wd, 'prog.sq')
    post, p2 = None, None
    if ctx.contracts:   # the second pass (9.64): the program with the clauses that hold for its run
        import contracts
        import blocks
        p2 = contracts.Pass2(ctx.siq, first, count, wd, blocks.build_file, sh, run_segments).run()
        post = p2.post('pos')
        for s in range(first, last + 1):
            ctx.posts[s], ctx.p2s[s] = post, p2
        for k, v in p2.stats.items():
            bump('c:' + k, v)
        for s, kind, detail in p2.findings:
            record(ctx, s, 'contracts', kind, detail)
            bump('mismatch:contracts')
    gen_file(src, first, count, False, post)
    st, out, err = sh([ctx.siq, 'check', src], wd, 300)
    if st != 0:
        # a program that does not compile: a bug of the generator (or of the checker): find which, run the others
        bad = []
        for s in range(first, last + 1):
            p1 = os.path.join(wd, f's{s}.sq')
            gen_file(p1, s, 1, False, post)
            st1, o1, e1 = sh([ctx.siq, 'check', p1], wd, 120)
            if st1 != 0:
                bad.append(s)
                first_err = next((l for l in e1.split('\n') if 'error' in l), e1[:200])
                record(ctx, s, 'check', 'compile-error', first_err)
                bump('compile-errors')
        shutil.rmtree(wd, ignore_errors=True)
        out = []
        for s in range(first, last + 1):
            if s not in bad:
                p = phase1(ctx, s, 1) if count > 1 else None
                if p:
                    out.append(p)
        return out
    oracle = run_segments(Interp('interp', []).prepare(ctx, src, wd)[1], first, last)
    bump('programs', count)
    if p2:   # the clauses must not change what the program prints
        for s in range(first, last + 1):
            b = p2.base(s)
            if b is not None and s in oracle and oracle[s] != b:
                record(ctx, s, 'interp', 'contracts-changed-output', 'status %s vs plain %s, trap %r vs %r; ' % (oracle[s][1], b[1], oracle[s][2], b[2]) + diff_text(oracle[s][0], b[0]))
                bump('mismatch:contracts')
    for s, (o, stt, trap) in oracle.items():
        for line in o.split('\n'):
            if line.startswith('CHECKFAIL'):   # a law the program checks itself (feat4.py) does not hold
                record(ctx, s, 'interp', 'law-violation', line)
                bump('mismatch:law')
                break
        if stt != 0:
            bump('oracle-traps')
            record(ctx, s, 'interp', 'oracle-trap', str(trap))
            bump('oracle:' + re.sub(r'-?\d+', 'N', str(trap))[:70])
    text = open(src, encoding='utf-8').read()
    uses_tasks = 'task.' in text
    for name in ctx.backends:
        if name.split('@')[0] in REMOTE or name == 'native-threads':
            continue
        be = backend(name)
        bsrc, skipped = src, set()
        if name.split('@')[0] == 'wasm':   # the SIMD types are not on wasm (E0218): those programs are left out of its file
            import blocks
            skipped = {s for s in range(first, last + 1) if blocks.features(s) & {'simd'}}
            if skipped:
                bsrc = os.path.join(wd, 'prog_wasm.sq')
                with open(bsrc, 'w', encoding='utf-8', newline='\n') as f:
                    f.write(blocks.build_file(first, count, False, ('simd',), post))
        err, runner = be.prepare(ctx, bsrc, wd)
        if err == 'refused':
            bump(f'refused:{name}', count)
            continue
        if err:
            for s in range(first, last + 1):
                record(ctx, s, name, 'build-failure', err)
            bump(f'mismatch:{name}', count)
            continue
        got = run_segments(runner, first, last)
        for sk in skipped:
            got[sk] = oracle[sk]
            bump('skipped:wasm')
        compare(ctx, name, first, last, got, oracle)
        if name in ('native', 'native-flat') and 'native-threads' in ctx.backends and uses_tasks:
            exe = be.exe(wd)
            for n in ('1', '8'):
                r = lambda start, n=n: sh([exe, str(start)], wd, 120, {'SIQ_THREADS': n})
                compare(ctx, f"{'native-t' if name == 'native' else 'native-flat-t'}{n}", first, last, run_segments(r, first, last), oracle)
    if ctx.emi:
        emi_check(ctx, first, count, wd)
    p = Pending()
    p.first, p.last, p.wd, p.src, p.oracle, p.exes = first, last, wd, src, oracle, {}
    for name in ctx.backends:
        base, _, row = name.partition('@')
        if base in REMOTE:
            be = Native(name, ['--opt=' + (PAIRWISE[int(row)] or 'none')] if row else [], target=TARGET[base])
            err, exe = be.build(ctx, src, wd)
            if err:
                for s in range(first, last + 1):
                    record(ctx, s, name, 'build-failure', err)
                bump(f'mismatch:{name}', count)
            else:
                d = os.path.join(wd, name)
                os.makedirs(d, exist_ok=True)
                shutil.move(exe, os.path.join(d, 'prog.bin'))
                with open(os.path.join(d, 'range'), 'w', newline='') as f:
                    f.write(f"{first} {last}\n")
                p.exes[name] = d
    if not p.exes:
        shutil.rmtree(wd, ignore_errors=True)
        return [] if True else None
    return [p]


def emi_check(ctx, first, count, wd):
    """The same programs with equivalent mutations (emi.py), on the interpreter and natively: the outputs must not change."""
    src = os.path.join(wd, 'emi.sq')
    gen_file(src, first, count, True)
    st, out, err = sh([ctx.siq, 'check', src], wd, 300)
    if st != 0:
        bump('emi-compile-errors')
        record(ctx, first, 'emi', 'compile-error', next((l for l in err.split('\n') if 'error' in l), err[:200]), True)
        return
    base = os.path.join(wd, 'prog.sq')
    for name in ('interp', 'native'):
        be = Interp('interp', []) if name == 'interp' else Native('native-emi', [])
        e1, r1 = be.prepare(ctx, base, wd)
        e2, r2 = be.prepare(ctx, src, wd)
        if e1 or e2:
            record(ctx, first, 'emi-' + name, 'build-failure', e1 or e2, True)
            continue
        a = run_segments(r1, first, first + count - 1)
        b = run_segments(r2, first, first + count - 1)
        compare(ctx, 'emi-' + name, first, first + count - 1, b, a, True)


def remote_wave(ctx, name, pendings):
    """Run the executables of one remote backend for a wave of batches: one call, results in files."""
    t0 = time.time()
    root = os.path.join(ctx.work, f"wave-{name}")
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root)
    for p in pendings:
        if name in p.exes:
            shutil.copytree(p.exes[name], os.path.join(root, f"b{p.first}"))
    base = name.split('@')[0]
    script = os.path.join(HERE, 'wsl_run.sh' if base != 'mac' else 'mac_run.sh')
    if base in ('arm64', 'rv64'):
        q = '/usr/bin/qemu-aarch64-static' if base == 'arm64' else '/usr/bin/qemu-riscv64-static'

        def wslpath(p):
            p = os.path.abspath(p).replace('\\', '/')
            return f"/mnt/{p[0].lower()}{p[2:]}"
        cmd = ['wsl', '-d', 'Ubuntu', '--', 'bash', '-c',
               f"test -d /root/.siq && flock /root/linux-slot.lock bash {wslpath(script)} {q} {wslpath(root)}"]
        st, out, err = sh(cmd, root, 3600)
        if st != 0:
            print(f"{name}: wsl run failed ({st}): {out[-300:]} {err[-300:]}", file=sys.stderr)
    else:
        host = os.environ.get('SIQ_MAC_HOST', 'mac')
        remote = f"siqod-work/fuzz-{os.getpid()}"
        tgz = os.path.join(ctx.work, f"wave-{name}.tgz")
        with tarfile.open(tgz, 'w:gz') as t:
            t.add(root, arcname='w')
        steps = [(['scp', '-q', tgz, f"{host}:{remote}.tgz"], 600),
                 (['ssh', host, f"mkdir -p {remote} && cd {remote} && tar xzf ../fuzz-{os.getpid()}.tgz && chmod +x w/*/prog.bin && bash -s w"], 3600)]
        st, out, err = sh(steps[0][0], root, steps[0][1])
        if st == 0:
            with open(script, 'rb') as f:
                body = f.read()
            p = subprocess.run(steps[1][0], input=body, capture_output=True, timeout=steps[1][1])
            st = p.returncode
            err = p.stderr.decode('utf-8', 'replace')
        if st == 0:
            st, out, err = sh(['ssh', host, f"cd {remote} && tar czf ../fuzz-{os.getpid()}-out.tgz --exclude=prog.bin w"], root, 600)
        if st == 0:
            st, out, err = sh(['scp', '-q', f"{host}:{remote}-out.tgz", os.path.join(ctx.work, 'out.tgz')], root, 600)
        sh(['ssh', host, f"rm -rf {remote} {remote}.tgz {remote}-out.tgz"], root, 120)
        if st == 0:
            shutil.rmtree(root, ignore_errors=True)
            with tarfile.open(os.path.join(ctx.work, 'out.tgz')) as t:
                t.extractall(ctx.work, filter='data') if sys.version_info >= (3, 12) else t.extractall(ctx.work)
            os.replace(os.path.join(ctx.work, 'w'), root)
        else:
            print(f"mac: remote run failed ({st}): {err[-300:]}", file=sys.stderr)
    for p in pendings:
        if name not in p.exes:
            continue
        d = os.path.join(root, f"b{p.first}")

        def run_from(start, d=d):
            def rd(n):
                try:
                    return open(os.path.join(d, n), 'rb').read().decode('utf-8', 'replace').replace('\r\n', '\n')
                except OSError:
                    return None
            o, e, s = rd(f"out.{start}"), rd(f"err.{start}"), rd(f"st.{start}")
            if o is None or s is None:
                return 'missing', '', ''
            st = int(s.strip() or -1)
            return ('timeout' if st == 124 else st), o, e
        compare(ctx, name, p.first, p.last, run_segments(run_from, p.first, p.last), p.oracle)
    print(f"... {name}: {len(pendings)} batches in {time.time() - t0:.0f}s", file=sys.stderr, flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', default=os.environ.get('SIQ', 'siq'))
    ap.add_argument('--work', default=os.environ.get('SIQOD_TEST_TMP', os.path.join(os.getcwd(), 'fuzz-work')))
    ap.add_argument('--seeds', nargs=2, type=int, default=[1, 100])
    ap.add_argument('--batch', type=int, default=20)
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--wave', type=int, default=40, help='batches per remote call')
    ap.add_argument('--backends', default='interp-noopt,native,native-noopt')
    ap.add_argument('--emi', action='store_true')
    ap.add_argument('--pairwise', action='store_true', help='each of the backends interp, native, wasm, arm64, rv64 and mac given runs once per pass subset of PAIRWISE (9.30)')
    ap.add_argument('--contracts', action='store_true', help='the second pass (contracts.py): clauses that hold for each run; adds the keep_contracts backends')
    a = ap.parse_args()
    ctx = Ctx()
    ctx.siq = os.path.abspath(a.siq) if os.path.exists(a.siq) else a.siq
    ctx.work = os.path.abspath(a.work)
    ctx.findings = os.path.join(ctx.work, 'findings')
    ctx.tests = os.path.dirname(HERE)
    ctx.backends = [b for b in a.backends.split(',') if b]
    if a.pairwise:
        split = ('interp', 'native', 'wasm') + REMOTE
        ctx.backends = [x for b in ctx.backends for x in ([f'{b}@{k}' for k in range(len(PAIRWISE))] if b in split else [b])]
    ctx.emi = a.emi
    ctx.contracts = a.contracts
    ctx.posts, ctx.p2s = {}, {}
    if a.contracts:
        if a.emi:
            ap.error('--emi and --contracts do not combine')
        ctx.backends += [b for b in ('interp-keep', 'native-keep') if b not in ctx.backends]
    os.makedirs(ctx.work, exist_ok=True)
    first, count = a.seeds
    t0 = time.time()
    batches = [(s, min(a.batch, first + count - s)) for s in range(first, first + count, a.batch)]
    remote = [b for b in ctx.backends if b.split('@')[0] in REMOTE]
    step = a.wave
    for w in range(0, len(batches), step):
        chunk = batches[w:w + step]
        pend = []
        with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
            futs = [ex.submit(phase1, ctx, s, c) for s, c in chunk]
            for f in concurrent.futures.as_completed(futs):
                pend.extend(f.result() or [])
        for name in remote:
            if pend:
                remote_wave(ctx, name, pend)
        for p in pend:
            shutil.rmtree(p.wd, ignore_errors=True)
        print(f"... {min(w + step, len(batches))}/{len(batches)} batches, {time.time() - t0:.0f}s", file=sys.stderr, flush=True)
    print(json.dumps(dict(sorted(STATS.items())), indent=1))
    print(f"{count} seeds from {first} in {time.time() - t0:.0f}s; findings in {ctx.findings}")
    mism = sum(v for k, v in STATS.items() if k.startswith('mismatch:')) + STATS.get('compile-errors', 0)
    sys.exit(1 if mism else 0)


if __name__ == '__main__':
    main()
