#!/usr/bin/env python3
"""Random operation sequences on `Array[T, N]` at variable indexes (one bounds test and an indexed load or store): the interpreter
without the optimizer is the oracle, native code with the optimizer, without it, with debug information and with flat lists must print the same.

    python arrayops.py --siq PATH --work DIR [--seeds FIRST COUNT] [--jobs 4] [--oracle PATH]

A program has arrays of one to three element types (U8, I8, U16, I16, U32, I32, Int, Float, F32, Bool, Char) and a length of 1,
2, 3, 5, 8, 17, 255, 256 or 300; of each type three arrays that start equal (`let b = a` copies), a structure with one of them as a
field, and a running index. A random sequence of: a store at a variable index, a store of an element read at another index, a
compound store, a copy of one array to another, a copy changed through a function (by value, by `own`, by `mut`), a loop of stores
and one of reads, a field of a struct changed and the struct copied, an array of arrays changed in a row, a read at the index from the
bottom or the top of the range, and now and then an index that fails (the message of the trap must be the same everywhere). After
every few steps every array is printed.
"""
import argparse
import concurrent.futures
import os
import random
import shutil
import subprocess
import sys

IS_WIN = os.name == 'nt'

TYPES = [
    ('U8', lambda r: str(r.randint(0, 255)), True),
    ('I8', lambda r: str(r.randint(-128, 127)), True),
    ('U16', lambda r: str(r.randint(0, 65535)), True),
    ('I16', lambda r: str(r.randint(-32768, 32767)), True),
    ('U32', lambda r: str(r.randint(0, 4294967295)), True),
    ('I32', lambda r: str(r.randint(-2147483648, 2147483647)), True),
    ('Int', lambda r: str(r.choice([r.randint(-1000, 1000), 9223372036854775807, -9223372036854775807 - 1, 0])), True),
    ('Float', lambda r: r.choice(['0.5', '-1.25', '3.0', '-0.0', '100.5', '1e300']), False),
    ('F32', lambda r: r.choice(['0.5', '-1.5', '2.0', '0.25', '8.0']), False),
    ('Bool', lambda r: r.choice(['true', 'false']), False),
    ('Char', lambda r: "'" + r.choice('abcxyz#') + "'", False),
]
LENGTHS = [1, 2, 3, 5, 8, 17, 255, 256, 300]


def lit(r, ty):
    text = ty[1](r)
    return f"({text})" if text.startswith('-') else text


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)

    def program(self):
        r = self.r
        kinds = [(r.choice(TYPES), r.choice(LENGTHS)) for _ in range(r.randint(1, 3))]
        out = []
        for k, (ty, n) in enumerate(kinds):
            t = ty[0]
            arr = f"Array[{t}, {n}]"
            out.append(f"struct H{k} {{\n    tag: Int\n    xs: {arr}\n}}\n")
            out.append(f"fn touch{k}(a: {arr}, i: Int, x: {t}) -> {arr} {{\n    var b = a\n    b[i % {n}] = x\n    b\n}}\n")
            out.append(f"fn own{k}(own a: {arr}, i: Int, x: {t}) -> {arr} {{\n    var b = a\n    b[i % {n}] = x\n    b\n}}\n")
            out.append(f"fn mut{k}(mut a: {arr}, i: Int, x: {t}) {{\n    a[i % {n}] = x\n}}\n")
            out.append(f"fn get{k}(a: {arr}, i: Int) -> {t} {{\n    a[i % {n}]\n}}\n")
            out.append(f"fn dump{k}(tag: Str, a: {arr}) {{\n    print(\"{{tag}} {{a}}\")\n}}\n")
        body = ["    var ix = " + str(r.randint(0, 1000)), "    var acc = 0"]
        for k, (ty, n) in enumerate(kinds):
            t = ty[0]
            arr = f"Array[{t}, {n}]"
            body.append(f"    var a{k}: {arr} = Array.fill({lit(r, ty)})")
            body.append(f"    var b{k}: {arr} = a{k}")
            body.append(f"    var c{k}: {arr} = Array.fill({lit(r, ty)})")
            body.append(f"    var h{k} = H{k} {{ tag: {k}, xs: a{k} }}")
        steps = r.randint(15, 40)
        for step in range(steps):
            k = r.randrange(len(kinds))
            ty, n = kinds[k]
            t = ty[0]
            names = [f"a{k}", f"b{k}", f"c{k}"]
            x = r.choice(names)
            y = r.choice(names)
            op = r.randint(0, 19)
            j = r.randint(0, 20)
            if op == 0:
                body.append(f"    {x}[ix % {n}] = {lit(r, ty)}")
            elif op == 1:
                body.append(f"    {x}[(ix + {j}) % {n}] = {y}[(ix + {j + 1}) % {n}]")
            elif op == 2:
                if ty[2]:
                    body.append(f"    {x}[ix % {n}] = {x}[(ix + {j}) % {n}] ^ {y}[ix % {n}]")
                else:
                    body.append(f"    {x}[ix % {n}] = {y}[(ix + {j}) % {n}]")
            elif op == 3:
                body.append(f"    {y} = {x}")
            elif op == 4:
                body.append(f"    {y} = touch{k}({x}, ix + {j}, {lit(r, ty)})")
            elif op == 5:
                body.append(f"    {y} = own{k}(own {x}.clone(), ix + {j}, {lit(r, ty)})")
            elif op == 6:
                body.append(f"    mut{k}(mut {x}, ix + {j}, {y}[{j} % {n}])")
            elif op == 7:
                body.append(f"    for i in 0..{n} {{\n        {x}[(i * {2 * j + 1}) % {n}] = {y}[i]\n    }}")
            elif op == 8:
                if ty[2]:
                    body.append(f"    for i in 0..{n} {{\n        acc = (acc * 31 + {x}[i].to[Int]()) % 1000000007\n    }}\n    print(\"acc {{acc}}\")")
                else:
                    body.append(f"    for i in 0..{n} {{\n        {x}[i] = {y}[({n} - 1 - i) % {n}]\n    }}")
            elif op == 9:
                body.append(f"    h{k}.xs[ix % {n}] = {lit(r, ty)}\n    h{k}.tag += 1")
            elif op == 10:
                body.append(f"    let hs{step} = h{k}\n    h{k}.xs[(ix + {j}) % {n}] = {x}[ix % {n}]\n    print(\"hs {{hs{step}.xs == h{k}.xs}} {{hs{step}.tag}} {{h{k}.tag}}\")")
            elif op == 11:
                body.append(f"    {x} = h{k}.xs")
            elif op == 12:
                body.append(f"    h{k}.xs = {y}")
            elif op == 13:
                body.append(f"    ix = (ix * 31 + {j + 7}) & 65535")
            elif op == 14:
                body.append(f"    print(\"get {{get{k}({x}, ix + {j})}} {{{y}[{n} - 1]}} {{{y}[0]}}\")")
            elif op == 15:
                # a copy taken before a store is not changed
                body.append(f"    let keep{step} = {x}\n    {x}[ix % {n}] = {lit(r, ty)}\n    print(\"keep {{keep{step} == {x}}}\")")
            elif op == 16:
                body.append(f"    var w{step} = {x}\n    w{step}[{n - 1}] = {lit(r, ty)}\n    w{step}[0] = {x}[{n - 1}]\n    print(\"w {{w{step} == {x}}} {{{x}[{n - 1}] == w{step}[{n - 1}]}}\")")
            elif op == 17:
                body.append(f"    var g{step}: Array[{t}, {n}] = Array.fill({x}[ix % {n}])\n    g{step}[(ix + 1) % {n}] = {lit(r, ty)}\n    {y} = g{step}")
            elif op == 18:
                if step > steps - 6 and r.randint(0, 5) == 0:
                    bad = r.choice([f"{n} + (ix & 0)", "(ix & 0) - 1", "(0 - 1 - ix)", "(1 << 62) + (ix & 0)", f"{n} * 1000 + (ix & 0)", f"ix + {n}"])
                    which = r.choice([f"print({x}[{bad}])", f"{x}[{bad}] = {lit(r, ty)}", f"print(h{k}.xs[{bad}])"])
                    body.append(f"    {which}")
            else:
                body.append(f"    ix += {j}")
            if step % 8 == 7 or step == steps - 1:
                for kk in range(len(kinds)):
                    for z in 'abc':
                        body.append(f"    dump{kk}(\"{z}{kk}\", {z}{kk})")
                    body.append(f"    dump{kk}(\"h{kk} {{h{kk}.tag}}\", h{kk}.xs)")
        return "\n".join(out) + "\nfn main() {\n" + "\n".join(body) + "\n}\n"


def sh(cmd, cwd, timeout=120):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout)
        return p.returncode, p.stdout.decode('utf-8', 'replace').replace('\r\n', '\n'), p.stderr.decode('utf-8', 'replace').replace('\r\n', '\n')
    except subprocess.TimeoutExpired:
        return 'timeout', '', ''


def trap(err):
    ls = [l for l in err.split('\n') if l.startswith('error: ')]
    return ls[-1] if ls else ''


def one(siq, work, seed, oracle_siq=None):
    wd = os.path.join(work, f's{seed}')
    os.makedirs(wd, exist_ok=True)
    src = os.path.join(wd, 'p.sq')
    with open(src, 'w', newline='\n') as f:
        f.write(Gen(seed).program())
    st, out, err = sh([oracle_siq or siq, 'run', src, '--no-opt'], wd)
    oracle = (st if st != 0 else 0, out, trap(err))
    if st == 'timeout' or 'error[' in err:
        return seed, 'bad-program', (out + err)[:500], src
    problems = []
    for name, flags in [('native', ['--check-leaks']), ('noopt', ['--no-opt', '--check-leaks']), ('debug', ['-g']), ('flat', ['--flat-lists', '--check-leaks'])]:
        exe = os.path.join(wd, name + ('.exe' if IS_WIN else ''))
        b = sh([siq, 'build', src, '-o', exe] + flags, wd, 300)
        if b[0] != 0:
            problems.append((name, 'build failed: ' + (b[1] + b[2])[:300]))
            continue
        s2, o2, e2 = sh([exe], wd)
        got = (s2 if s2 != 0 else 0, o2, trap(e2))
        if got[1] != oracle[1] or (got[0] == 0) != (oracle[0] == 0) or got[2] != oracle[2]:
            problems.append((name, f'status {got[0]} vs {oracle[0]}; trap {got[2]!r} vs {oracle[2]!r}; stdout differs: {got[1] != oracle[1]}'))
    if problems:
        keep = os.path.join(work, f'finding-{seed}.sq')
        shutil.copy(src, keep)
        return seed, 'MISMATCH', problems, keep
    shutil.rmtree(wd, ignore_errors=True)
    return seed, 'ok', None, None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--seeds', nargs=2, type=int, default=[1, 100])
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--oracle', help='another compiler whose interpreter is the oracle (the one before a change)')
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    first, count = a.seeds
    bad = 0
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        for seed, kind, info, path in ex.map(lambda s: one(a.siq, a.work, s, a.oracle), range(first, first + count)):
            if kind != 'ok':
                bad += 1
                print(seed, kind, info, path)
    print(f'{count} programs from seed {first}: {bad} not ok')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
