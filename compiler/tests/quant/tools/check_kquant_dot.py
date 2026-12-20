#!/usr/bin/env python3
"""Independent reference for fused K-quant dot products (`quant.dot_q4_k`, `quant.dot_q6_k`, `quant.matvec_q4_k`, `quant.matvec_q6_k`).
Reuses `deq_q4_k`, `deq_q6_k`, `f32`, `bits32`, `Lcg`, `block_bytes`, `EDGES16`, `fnv_words` from `compiler/tests/tools/gen_kquant.py`
(Python 3 standard library only, safe under `python -I`).

    python -I compiler/tests/quant/tools/check_kquant_dot.py > compiler/tests/quant/expected_kquant_dot.txt
"""
import importlib.util
import os
import sys


def load_gen_kquant():
    here = os.path.dirname(os.path.abspath(__file__))
    ref_path = os.path.normpath(os.path.join(here, '..', '..', 'tools', 'gen_kquant.py'))
    spec = importlib.util.spec_from_file_location('gen_kquant', ref_path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def make_x(n, seed, Lcg, f32):
    g = Lcg(seed)
    out = []
    for _ in range(n):
        r = g.next()
        out.append(f32(((r % 20001) - 10000) * 0.001))
    return out


def dot_blocks(deq_fn, blocks, x, f32):
    acc = f32(0.0)
    for b_idx, blk in enumerate(blocks):
        ws = deq_fn(blk)
        base = b_idx * 256
        for i in range(256):
            acc = f32(acc + f32(ws[i] * x[base + i]))
    return acc


def main():
    gk = load_gen_kquant()
    t_q4k = [t for t in gk.TYPES if t[0] == 'Q4_K'][0]
    t_q6k = [t for t in gk.TYPES if t[0] == 'Q6_K'][0]

    lines = []
    # 1. Seeded random rows (1, 2, 5 blocks) for Q4_K and Q6_K
    for t, deq_fn in [(t_q4k, gk.deq_q4_k), (t_q6k, gk.deq_q6_k)]:
        g = gk.Lcg(0x51000000 + t[1])
        for blocks_n in (1, 2, 5):
            words = []
            for row in range(16):
                blks = [gk.block_bytes(t, g) for _ in range(blocks_n)]
                x = make_x(blocks_n * 256, 0x61000000 + t[1] * 1000 + blocks_n * 100 + row, gk.Lcg, gk.f32)
                words.append(gk.bits32(dot_blocks(deq_fn, blks, x, gk.f32)))
            h = gk.fnv_words(words)
            lines.append(
                'random %s blocks=%d rows=%d fnv=%016x first=%08x last=%08x'
                % (t[0], blocks_n, len(words), h, words[0], words[-1])
            )

    # 2. Edge F16 scale combinations for Q4_K (all pairs of d, dmin) and Q6_K (all d)
    for t, deq_fn in [(t_q4k, gk.deq_q4_k), (t_q6k, gk.deq_q6_k)]:
        g = gk.Lcg(0x52000000 + t[1])
        x = make_x(256, 0x62000000 + t[1], gk.Lcg, gk.f32)
        words = []
        pool = gk.EDGES16
        if len(t[3]) == 2:
            for c0 in pool:
                for c1 in pool:
                    bs = bytearray(g.next() & 255 for _ in range(t[2]))
                    gk.put(bs, t[3][0][0], 'h', c0)
                    gk.put(bs, t[3][1][0], 'h', c1)
                    words.append(gk.bits32(dot_blocks(deq_fn, [bytes(bs)], x, gk.f32)))
        else:
            for c0 in pool:
                bs = bytearray(g.next() & 255 for _ in range(t[2]))
                gk.put(bs, t[3][0][0], 'h', c0)
                words.append(gk.bits32(dot_blocks(deq_fn, [bytes(bs)], x, gk.f32)))
        h = gk.fnv_words(words)
        lines.append(
            'edges %s count=%d fnv=%016x first=%08x last=%08x'
            % (t[0], len(words), h, words[0], words[-1])
        )

    # 3. Matrix cases (odd and even row counts) for matvec_q4_k and matvec_q6_k
    for t, deq_fn in [(t_q4k, gk.deq_q4_k), (t_q6k, gk.deq_q6_k)]:
        for rows, blocks_n in [(1, 2), (7, 3), (16, 4)]:
            g = gk.Lcg(0x53000000 + t[1] * 1000 + rows * 10 + blocks_n)
            x = make_x(blocks_n * 256, 0x63000000 + t[1] * 1000 + rows * 10 + blocks_n, gk.Lcg, gk.f32)
            words = []
            for _ in range(rows):
                blks = [gk.block_bytes(t, g) for _ in range(blocks_n)]
                words.append(gk.bits32(dot_blocks(deq_fn, blks, x, gk.f32)))
            h = gk.fnv_words(words)
            lines.append(
                'matvec %s rows=%d blocks=%d fnv=%016x first=%08x last=%08x'
                % (t[0], rows, blocks_n, h, words[0], words[-1])
            )

    sys.stdout.write('\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()
