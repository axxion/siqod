"""Runs the soft F32 helpers (assembled from `f32src.py`, the words the emitter of `rv32.sq` writes) on a small RV32IM interpreter against the exact reference of
`f32ref.py`: edge classes and seeded random pairs of several kinds, for every operation.

    python -I check_helpers.py [PAIRS [OPERATION ...]]        (operations: add sub mul div cmp sqrt i2f f2i; 200000 pairs take a few minutes)
"""
import sys, time
sys.path.insert(0, '.')
import f32ref as R, rvasm, rvsim, f32src, vectors

N = int(sys.argv[1]) if len(sys.argv) > 1 else 20000
only = sys.argv[2:] or None
ORDER = ['add', 'mul', 'div', 'sqrt', 'cmp', 'f2i', 'i2f', 'pack']     # the order the emitter writes them in
by_name = {h[0]: h for h in f32src.HELPERS}
items = []
for n in ORDER:
    items += rvasm.parse(by_name[n][1])
words, labels = rvasm.assemble(items)
print('helper words:', len(words))
M = 0xFFFFFFFF


def call(entry, **regs):
    return rvsim.run(words, labels[entry], {rvasm.REGS[k]: v for k, v in regs.items()})


def report(name, cnt, bad, tot, mx, t0):
    print('%-5s %7d vectors  bad %d  instructions: average %.1f, most %d  (%.1fs)' % (name, cnt, bad, tot / max(1, cnt), mx, time.time() - t0))


P = vectors.pairs(1, N)
total_bad = 0


def binary(name, entry, ref, extra=None):
    global total_bad
    t0 = time.time()
    bad = tot = mx = 0
    for a, b in P:
        r, n = call(entry, a0=a, a1=b, **(extra or {}))
        tot += n
        mx = max(mx, n)
        if r[10] != ref(a, b):
            bad += 1
            if bad <= 6:
                print('MISMATCH', name, hex(a), hex(b), 'got', hex(r[10]), 'expected', hex(ref(a, b)))
    report(name, len(P), bad, tot, mx, t0)
    total_bad += bad


for name, entry, ref, extra in (('add', 'fadd', R.add, None), ('sub', 'fsub', R.sub, None), ('mul', 'fmul', R.mul, None), ('div', 'fdiv', R.div, None),
                                ('eq', 'fcmp', R.eq, {'a2': 0}), ('lt', 'fcmp', R.lt, {'a2': 1}), ('le', 'fcmp', R.le, {'a2': 2})):
    if not only or name in only or (name in ('eq', 'lt', 'le') and 'cmp' in only):
        binary(name, entry, ref, extra)
if not only or 'sqrt' in only:
    t0 = time.time()
    vals = [a for a, b in P] + [b for a, b in P[:N // 2]]
    bad = tot = mx = 0
    for a in vals:
        r, n = call('fsqrt', a0=a)
        tot += n
        mx = max(mx, n)
        if r[10] != R.sqrt(a):
            bad += 1
            if bad <= 6:
                print('MISMATCH sqrt', hex(a), hex(r[10]), hex(R.sqrt(a)))
    report('sqrt', len(vals), bad, tot, mx, t0)
    total_bad += bad
if not only or 'i2f' in only:
    t0 = time.time()
    ints = vectors.ints(3, N)
    bad = tot = mx = 0
    for x in ints:
        r, n = call('i2f', a0=x & M, a1=(x >> 32) & M)
        tot += n
        mx = max(mx, n)
        if r[10] != R.from_int(x):
            bad += 1
            if bad <= 6:
                print('MISMATCH i2f', x, hex(r[10]), hex(R.from_int(x)))
    report('i2f', len(ints), bad, tot, mx, t0)
    total_bad += bad
if not only or 'f2i' in only:
    t0 = time.time()
    vals = [a for a, b in P] + [R.from_int(x) for x in vectors.ints(4, N)]
    bad = tot = mx = 0
    for a in vals:
        r, n = call('f2i', a0=a)
        tot += n
        mx = max(mx, n)
        v, ok = R.to_int(a)
        got = r[10] | (r[11] << 32)
        if got >= 1 << 63:
            got -= 1 << 64
        if (r[12] == 0) != ok or (ok and got != v):
            bad += 1
            if bad <= 6:
                print('MISMATCH f2i', hex(a), r[12] == 0, got, ok, v)
    report('f2i', len(vals), bad, tot, mx, t0)
    total_bad += bad
print('TOTAL BAD', total_bad)
sys.exit(1 if total_bad else 0)
