#!/usr/bin/env python3
"""Independent reference of the K-quant dequantisation of `std.gguf` (9.783): Q2_K, Q3_K, Q4_K, Q5_K, Q6_K and Q8_K, written from the arithmetic of ggml's
`dequantize_row_*` (the loops of the C code translated one for one: the pointer steps, `get_scale_min_k4`, the `aux[]` and `kmask` unpacking of Q3_K) and sharing no code
with the library. Python 3 standard library only, no download:

    python3 -I compiler/tests/tools/gen_kquant.py small > compiler/tests/models/expected_kquant_small.txt
    python3 -I compiler/tests/tools/gen_kquant.py full > compiler/tests/models/expected_kquant_full.txt
    python3 -I compiler/tests/tools/gen_kquant.py hand compiler/tests/models/data/kquant_hand.txt

`src/kquant_cases.sq` of compiler/tests/models prints the same lines. A Python float is an IEEE double with no fused multiply-add; an `F32` operation is the double operation rounded
once to single (`f32`; for `+ - *` the double has more than twice the bits, so the double rounding is innocuous). The C code of ggml computes in `float`, one rounding per operation, in
the order of the source (`d * sc * q` is `(d * sc) * q`; `d1 * q - m1` is a product rounded, then the difference: the data file and the library do not fuse them).
A NaN result is written as the one pattern 0x7FC00000: which NaN a machine makes of `inf * 0` (the sign) or of a NaN operand (the payload) is the hardware's, not the format's.
The bytes of the random blocks come from a 64-bit LCG shared with the Siqod program (`block_bytes`).
"""
import math
import os
import struct
import sys

M64 = (1 << 64) - 1
INF = math.inf
QK_K = 256
FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 1099511628211

# (name, ggml code, bytes of a block, [(offset, 'h' | 'f') of the scale fields])
TYPES = [
    ('Q2_K', 10, 84, [(80, 'h'), (82, 'h')]),
    ('Q3_K', 11, 110, [(108, 'h')]),
    ('Q4_K', 12, 144, [(0, 'h'), (2, 'h')]),
    ('Q5_K', 13, 176, [(0, 'h'), (2, 'h')]),
    ('Q6_K', 14, 210, [(208, 'h')]),
    ('Q8_K', 15, 292, [(0, 'f')]),
]
EDGES16 = [0x0000, 0x0001, 0x03FF, 0x0400, 0x7BFF, 0x8000, 0xBC00, 0xFBFF, 0x7C00, 0xFC00, 0x7E00, 0xFE01]
EDGES32 = [0x00000000, 0x00000001, 0x007FFFFF, 0x00800000, 0x7F7FFFFF, 0x80000000, 0xBF800000, 0x7F800000, 0xFF800000, 0x7FC00000, 0xFFC00001, 0x3F800000]


def f32(x):
    try:
        return struct.unpack('<f', struct.pack('<f', x))[0]
    except OverflowError:
        return math.copysign(INF, x)


def bits32(x):
    if x != x:
        return 0x7FC00000
    return struct.unpack('<I', struct.pack('<f', x))[0]


def half(b, at):
    return struct.unpack_from('<e', b, at)[0]


def single(b, at):
    return struct.unpack_from('<f', b, at)[0]


def s8(v):
    return v - 256 if v >= 128 else v


def get_scale_min_k4(j, q):
    if j < 4:
        return q[j] & 63, q[j + 4] & 63
    return (q[j + 4] & 0xF) | ((q[j - 4] >> 6) << 4), (q[j + 4] >> 4) | ((q[j - 0] >> 6) << 4)


def deq_q2_k(b):
    d = half(b, 80)
    mn = half(b, 82)
    scales = b[0:16]
    qs = b[16:80]
    y = []
    q = 0
    is_ = 0
    for n in range(0, QK_K, 128):
        shift = 0
        for j in range(4):
            sc = scales[is_]
            is_ += 1
            dl = f32(d * (sc & 0xF))
            ml = f32(mn * (sc >> 4))
            for l in range(16):
                y.append(f32(f32(dl * ((qs[q + l] >> shift) & 3)) - ml))
            sc = scales[is_]
            is_ += 1
            dl = f32(d * (sc & 0xF))
            ml = f32(mn * (sc >> 4))
            for l in range(16):
                y.append(f32(f32(dl * ((qs[q + l + 16] >> shift) & 3)) - ml))
            shift += 2
        q += 32
    return y


def deq_q3_k(b):
    kmask1 = 0x03030303
    kmask2 = 0x0F0F0F0F
    hmask = b[0:32]
    qs = b[32:96]
    d_all = half(b, 108)
    aux = list(struct.unpack('<4I', bytes(b[96:108]) + bytes(4)))
    tmp = aux[2]
    aux[2] = ((aux[0] >> 4) & kmask2) | (((tmp >> 4) & kmask1) << 4)
    aux[3] = ((aux[1] >> 4) & kmask2) | (((tmp >> 6) & kmask1) << 4)
    aux[0] = (aux[0] & kmask2) | (((tmp >> 0) & kmask1) << 4)
    aux[1] = (aux[1] & kmask2) | (((tmp >> 2) & kmask1) << 4)
    scales = [s8(v) for v in struct.pack('<4I', *aux)]
    y = []
    q = 0
    m = 1
    is_ = 0
    for n in range(0, QK_K, 128):
        shift = 0
        for j in range(4):
            dl = f32(d_all * (scales[is_] - 32))
            is_ += 1
            for l in range(16):
                y.append(f32(dl * (((qs[q + l] >> shift) & 3) - (0 if hmask[l] & m else 4))))
            dl = f32(d_all * (scales[is_] - 32))
            is_ += 1
            for l in range(16):
                y.append(f32(dl * (((qs[q + l + 16] >> shift) & 3) - (0 if hmask[l + 16] & m else 4))))
            shift += 2
            m <<= 1
        q += 32
    return y


def deq_q4_k(b):
    d = half(b, 0)
    mn = half(b, 2)
    scales = b[4:16]
    qs = b[16:144]
    y = []
    q = 0
    is_ = 0
    for j in range(0, QK_K, 64):
        sc, m = get_scale_min_k4(is_ + 0, scales)
        d1 = f32(d * sc)
        m1 = f32(mn * m)
        sc, m = get_scale_min_k4(is_ + 1, scales)
        d2 = f32(d * sc)
        m2 = f32(mn * m)
        for l in range(32):
            y.append(f32(f32(d1 * (qs[q + l] & 0xF)) - m1))
        for l in range(32):
            y.append(f32(f32(d2 * (qs[q + l] >> 4)) - m2))
        q += 32
        is_ += 2
    return y


def deq_q5_k(b):
    d = half(b, 0)
    mn = half(b, 2)
    scales = b[4:16]
    qh = b[16:48]
    qs = b[48:176]
    y = []
    ql = 0
    is_ = 0
    u1, u2 = 1, 2
    for j in range(0, QK_K, 64):
        sc, m = get_scale_min_k4(is_ + 0, scales)
        d1 = f32(d * sc)
        m1 = f32(mn * m)
        sc, m = get_scale_min_k4(is_ + 1, scales)
        d2 = f32(d * sc)
        m2 = f32(mn * m)
        for l in range(32):
            y.append(f32(f32(d1 * ((qs[ql + l] & 0xF) + (16 if qh[l] & u1 else 0))) - m1))
        for l in range(32):
            y.append(f32(f32(d2 * ((qs[ql + l] >> 4) + (16 if qh[l] & u2 else 0))) - m2))
        ql += 32
        is_ += 2
        u1 <<= 2
        u2 <<= 2
    return y


def deq_q6_k(b):
    ql = b[0:128]
    qh = b[128:192]
    sc = [s8(v) for v in b[192:208]]
    d = half(b, 208)
    y = [0.0] * QK_K
    yo = qlo = qho = sco = 0
    for n in range(0, QK_K, 128):
        for l in range(32):
            is_ = l // 16
            q1 = ((ql[qlo + l + 0] & 0xF) | (((qh[qho + l] >> 0) & 3) << 4)) - 32
            q2 = ((ql[qlo + l + 32] & 0xF) | (((qh[qho + l] >> 2) & 3) << 4)) - 32
            q3 = ((ql[qlo + l + 0] >> 4) | (((qh[qho + l] >> 4) & 3) << 4)) - 32
            q4 = ((ql[qlo + l + 32] >> 4) | (((qh[qho + l] >> 6) & 3) << 4)) - 32
            y[yo + l + 0] = f32(f32(d * sc[sco + is_ + 0]) * q1)
            y[yo + l + 32] = f32(f32(d * sc[sco + is_ + 2]) * q2)
            y[yo + l + 64] = f32(f32(d * sc[sco + is_ + 4]) * q3)
            y[yo + l + 96] = f32(f32(d * sc[sco + is_ + 6]) * q4)
        yo += 128
        qlo += 64
        qho += 32
        sco += 8
    return y


def deq_q8_k(b):
    d = single(b, 0)
    return [f32(d * s8(b[4 + j])) for j in range(QK_K)]


DEQ = {'Q2_K': deq_q2_k, 'Q3_K': deq_q3_k, 'Q4_K': deq_q4_k, 'Q5_K': deq_q5_k, 'Q6_K': deq_q6_k, 'Q8_K': deq_q8_k}


def fnv_words(words, h=FNV_OFFSET):
    for w in words:
        for k in range(4):
            h ^= (w >> (8 * k)) & 255
            h = (h * FNV_PRIME) & M64
    return h


class Lcg:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return self.s >> 32


def pick(r, kind):
    if r & 15 == 0:
        e = EDGES16 if kind == 'h' else EDGES32
        return e[(r >> 4) % len(e)]
    if kind == 'h':
        return (((r >> 8) & 1) << 15) | ((5 + ((r >> 4) % 20)) << 10) | ((r >> 9) & 1023)
    return (((r >> 8) & 1) << 31) | ((100 + ((r >> 4) % 50)) << 23) | ((r >> 9) & 0x7FFFFF)


def put(bs, off, kind, code):
    n = 2 if kind == 'h' else 4
    for k in range(n):
        bs[off + k] = (code >> (8 * k)) & 255


def block_bytes(t, g):
    """A random block of the type `t` (a row of TYPES) from the generator `g`: the bytes, then the scale fields, one draw each."""
    bs = [g.next() & 255 for _ in range(t[2])]
    for off, kind in t[3]:
        put(bs, off, kind, pick(g.next(), kind))
    return bytes(bs)


def stats(words):
    nan = inf = 0
    for w in words:
        e = (w >> 23) & 255
        if e == 255:
            if w & 0x7FFFFF:
                nan += 1
            else:
                inf += 1
    return nan, inf


def digest_line(label, t, blocks):
    h = FNV_OFFSET
    nan = inf = 0
    first = None
    for b in blocks:
        words = [bits32(v) for v in DEQ[t[0]](b)]
        if first is None:
            first = words[:4]
        h = fnv_words(words, h)
        a, c = stats(words)
        nan += a
        inf += c
    return '%s %s blocks=%d fnv=%016x nan=%d inf=%d first=%s' % (label, t[0], len(blocks), h, nan, inf, ' '.join('%08x' % w for w in first))


def random_lines(count):
    lines = []
    for t in TYPES:
        g = Lcg(0x4B000000 + t[1])
        lines.append(digest_line('random', t, [block_bytes(t, g) for _ in range(count)]))
    return lines


def edge_lines():
    """Every pair of edge scales (the scale fields of a block, in turn) over random bodies."""
    lines = []
    for t in TYPES:
        g = Lcg(0x4E000000 + t[1])
        blocks = []
        pool = EDGES32 if t[3][0][1] == 'f' else EDGES16
        n = len(pool)
        for i in range(n * n):
            bs = [g.next() & 255 for _ in range(t[2])]
            for k, (off, kind) in enumerate(t[3]):
                put(bs, off, kind, pool[(i // n) if k == 0 else (i % n)])
            blocks.append(bytes(bs))
        lines.append(digest_line('edges', t, blocks))
    return lines


# ---- hand-built blocks ----

def encode_k4(sc, mn):
    """The 12 bytes of scales of Q4_K and Q5_K for eight 6-bit scales and minimums: the inverse of `get_scale_min_k4` (as ggml's quantiser packs them)."""
    s = [0] * 12
    for j in range(8):
        if j < 4:
            s[j] = sc[j]
            s[j + 4] = mn[j]
        else:
            s[j + 4] = (sc[j] & 15) | ((mn[j] & 15) << 4)
            s[j - 4] |= (sc[j] >> 4) << 6
            s[j - 0] |= (mn[j] >> 4) << 6
    for j in range(8):
        assert get_scale_min_k4(j, s) == (sc[j], mn[j])
    return s


def encode_q3(sc):
    """The 12 bytes of scales of Q3_K for sixteen 6-bit values (stored with 32 added), checked against the `aux` unpacking of the reference."""
    s = [0] * 12
    for g in range(16):
        lo = sc[g] & 15
        hi = sc[g] >> 4
        if g < 8:
            s[g] |= lo
        else:
            s[g - 8] |= lo << 4
        s[8 + (g % 4)] |= hi << (2 * (g // 4))
    return s


def hand_blocks():
    out = []
    h = lambda x: struct.unpack('<H', struct.pack('<e', x))[0]

    def block(t, d=None, dmin=None, body=None, tail=None):
        name, code, size, fields = t
        bs = [0] * size
        if body:
            for off, vals in body.items():
                for k, v in enumerate(vals):
                    bs[off + k] = v
        if name != 'Q8_K':
            if d is not None:
                put(bs, fields[0][0], 'h', h(d))
            if dmin is not None and len(fields) > 1:
                put(bs, fields[1][0], 'h', h(dmin))
        elif d is not None:
            put(bs, 0, 'f', struct.unpack('<I', struct.pack('<f', d))[0])
        return bytes(bs)

    T = {t[0]: t for t in TYPES}
    g = Lcg(0x48414E44)
    rnd = lambda n: [g.next() & 255 for _ in range(n)]
    sc8 = [1, 17, 33, 63, 2, 18, 34, 62]
    mn8 = [60, 44, 28, 4, 59, 43, 27, 5]
    # Q4_K and Q5_K: the 6-bit scales and minimums of the eight sub-blocks, with the high bits in the bytes 0 to 7 (the `j >= 4` path)
    for nm in ('Q4_K', 'Q5_K'):
        t = T[nm]
        qs_off = 16 if nm == 'Q4_K' else 48
        out.append((nm, 'scales_pack', block(t, 1.0, 0.5, {4: encode_k4(sc8, mn8), qs_off: [0x21] * 128})))
        out.append((nm, 'scales_all63', block(t, 1.0, 1.0, {4: [255] * 12, qs_off: [0xFF] * 128})))
        out.append((nm, 'scales_rand', block(t, 0.75, 0.25, {4: rnd(12), qs_off: rnd(128)})))
        out.append((nm, 'qs_nibbles', block(t, 1.0, 0.0, {4: encode_k4([1] * 8, [0] * 8), qs_off: [(i & 15) | ((15 - (i & 15)) << 4) for i in range(128)]})))
    # Q5_K: the high bit plane qh: every bit alone, all set, none set
    t = T['Q5_K']
    for bit in range(8):
        qh = [(1 << bit) if (l % 3 != 1) else 0 for l in range(32)]
        out.append(('Q5_K', 'qh_bit%d' % bit, block(t, 1.0, 0.0, {4: encode_k4([1] * 8, [0] * 8), 16: qh, 48: rnd(128)})))
    out.append(('Q5_K', 'qh_all', block(t, 1.0, 0.0, {4: encode_k4([1] * 8, [0] * 8), 16: [255] * 32, 48: [0] * 128})))
    out.append(('Q5_K', 'qh_none', block(t, 1.0, 0.0, {4: encode_k4([1] * 8, [0] * 8), 16: [0] * 32, 48: [255] * 128})))
    # Q3_K: the sixteen 6-bit scales, the 2-bit planes of qs and the high mask hmask (every bit alone)
    t = T['Q3_K']
    sc16 = [(i * 5 + 1) % 64 for i in range(16)]
    out.append(('Q3_K', 'scales_pack', block(t, 1.0, None, {96: encode_q3(sc16), 32: rnd(64), 0: rnd(32)})))
    out.append(('Q3_K', 'scales_32', block(t, 1.0, None, {96: encode_q3([32] * 16), 32: rnd(64), 0: rnd(32)})))
    out.append(('Q3_K', 'scales_0', block(t, 1.0, None, {96: encode_q3([0] * 16), 32: rnd(64), 0: rnd(32)})))
    out.append(('Q3_K', 'scales_63', block(t, 1.0, None, {96: encode_q3([63] * 16), 32: rnd(64), 0: rnd(32)})))
    out.append(('Q3_K', 'scales_rand', block(t, 0.5, None, {96: rnd(12), 32: rnd(64), 0: rnd(32)})))
    for bit in range(8):
        hm = [(1 << bit) if (l % 5 != 2) else 0 for l in range(32)]
        out.append(('Q3_K', 'hmask_bit%d' % bit, block(t, 1.0, None, {96: encode_q3([33] * 16), 32: [0] * 64, 0: hm})))
    for shift in range(4):
        out.append(('Q3_K', 'qs_plane%d' % shift, block(t, 1.0, None, {96: encode_q3([33] * 16), 32: [(3 << (2 * shift)) if i % 2 == 0 else (1 << (2 * shift)) for i in range(64)], 0: [255] * 32})))
    # Q2_K: the sixteen (scale, min) nibble pairs and the four 2-bit planes
    t = T['Q2_K']
    out.append(('Q2_K', 'scales_pack', block(t, 1.0, 0.5, {0: [((i * 3 + 1) & 15) | (((15 - i) & 15) << 4) for i in range(16)], 16: rnd(64)})))
    out.append(('Q2_K', 'scales_ff', block(t, 1.0, 1.0, {0: [255] * 16, 16: [255] * 64})))
    out.append(('Q2_K', 'scales_rand', block(t, 0.125, 0.0625, {0: rnd(16), 16: rnd(64)})))
    for shift in range(4):
        out.append(('Q2_K', 'qs_plane%d' % shift, block(t, 1.0, 0.25, {0: [0x11] * 16, 16: [(3 << (2 * shift)) if i % 2 == 0 else (1 << (2 * shift)) for i in range(64)]})))
    for i in range(16):
        sc = [0] * 16
        sc[i] = 0xA7
        out.append(('Q2_K', 'only_group%d' % i, block(t, 1.0, 1.0, {0: sc, 16: [0xE4] * 64})))
    # Q6_K: low nibbles, the 2-bit high parts, the sixteen signed scales
    t = T['Q6_K']
    out.append(('Q6_K', 'ql_all', block(t, 1.0, None, {0: [0xFF] * 128, 128: [0] * 64, 192: [1] * 16})))
    out.append(('Q6_K', 'qh_all', block(t, 1.0, None, {0: [0] * 128, 128: [0xFF] * 64, 192: [1] * 16})))
    out.append(('Q6_K', 'scales_signed', block(t, 0.5, None, {0: rnd(128), 128: rnd(64), 192: [(i * 17 + 120) & 255 for i in range(16)]})))
    out.append(('Q6_K', 'scales_ext', block(t, 1.0, None, {0: rnd(128), 128: rnd(64), 192: [127, 128] * 8})))
    for part in range(4):
        qh = [(3 << (2 * part)) for _ in range(64)]
        out.append(('Q6_K', 'qh_part%d' % part, block(t, 1.0, None, {0: [0x00] * 128, 128: qh, 192: [(i + 1) for i in range(16)]})))
    for i in range(16):
        sc = [0] * 16
        sc[i] = 0xFE
        out.append(('Q6_K', 'only_scale%d' % i, block(t, 1.0, None, {0: rnd(128), 128: rnd(64), 192: sc})))
    out.append(('Q6_K', 'rand', block(t, 0.0123, None, {0: rnd(128), 128: rnd(64), 192: rnd(16)})))
    # Q8_K: every value, a scale with a fraction, the bsums (ignored) set
    t = T['Q8_K']
    out.append(('Q8_K', 'all_values', block(t, 0.03125, None, {4: [i & 255 for i in range(256)]})))
    out.append(('Q8_K', 'bsums_ignored', block(t, 1.5, None, {4: rnd(256), 260: [255] * 32})))
    out.append(('Q8_K', 'scale_neg', block(t, -0.7, None, {4: rnd(256)})))
    return out


def hand_lines(with_hex):
    """The data file has `TYPE name hex` (the program decodes it); the expected lines `hand TYPE name fnv first-3 last-3`."""
    lines = []
    for nm, label, b in hand_blocks():
        words = [bits32(v) for v in DEQ[nm](b)]
        if with_hex:
            lines.append('%s %s %s' % (nm, label, b.hex()))
        else:
            lines.append('hand %s %s %016x %s' % (nm, label, fnv_words(words), ' '.join('%08x' % w for w in words[:3] + words[-3:])))
    return lines


def main():
    sys.stdout.reconfigure(newline='\n')
    mode = sys.argv[1] if len(sys.argv) > 1 else 'small'
    if mode == 'hand':
        # the data file: `TYPE name block-hex`; the program decodes the blocks and prints the `hand ...` lines of the expected files
        with open(sys.argv[2], 'w', newline='\n') as f:
            f.write('\n'.join(hand_lines(True)) + '\n')
        return
    count = {'small': 300, 'full': 20000}[mode]
    lines = random_lines(count) + edge_lines()
    lines += hand_lines(False)
    sys.stdout.write('\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()
