#!/usr/bin/env python3
"""Checks the seeded lines of `expected.txt` against SplitMix64 written here: the generator `rand.seeded(n)` is SplitMix64 with the seed as its first state, eight bytes
(little-endian) to a step, and a call of `rand.bytes(n)` takes whole steps (the bytes of the last one it does not use are dropped)."""
import os
import sys

M = (1 << 64) - 1


def splitmix(seed, steps):
    st = seed & M
    out = []
    for _ in range(steps):
        st = (st + 0x9E3779B97F4A7C15) & M
        z = st
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M
        out.append((z ^ (z >> 31)).to_bytes(8, "little"))
    return b"".join(out)


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    lines = open(os.path.join(here, "..", "expected.txt"), encoding="utf-8").read().split("\n")
    want = {
        "seeded 42 ": splitmix(42, 3).hex(),
        "again ": splitmix(42, 3).hex(),
        "nested ": splitmix(1, 1)[:4].hex(),
        "outer goes on ": splitmix(42, 4)[24:28].hex(),
        "seed 0 ": splitmix(0, 1).hex(),
    }
    for prefix, hexa in want.items():
        got = [l for l in lines if l.startswith(prefix)]
        assert got and got[0] == prefix + hexa, (prefix, got, hexa)
    print("seeded lines agree with SplitMix64")


main()
sys.exit(0)
