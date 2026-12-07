#!/usr/bin/env python3
"""The Python reference of `src/mac.sq`: a 4-bit signed multiply feeding a 24-bit accumulator, with plain integers and explicit
masks (no shared code with the Siqod library). `python mac_model.py [COUNT] [--digest]` prints the lines of `golden_mac.txt` (COUNT is 10^6 by default), or their digest."""
import sys

M64 = (1 << 64) - 1
SHOWN = 4000
EVERY = 10000


def signed(p, n):
    p &= (1 << n) - 1
    return p - (1 << n) if p >> (n - 1) else p


def main():
    nums = [a for a in sys.argv[1:] if a.isdigit()]
    count = int(nums[0]) if nums else 1000000
    s = 12345
    acc = 0  # the value of the wrapping accumulator, -2^23 .. 2^23 - 1
    sat = 0
    over = 0
    lo, hi = -(1 << 23), (1 << 23) - 1
    out = []
    for i in range(count):
        s = (s * 6364136223846793005 + 1442695040888963407) & M64
        r = (s >> 33) & 0x7FFFFFFF
        a = signed(r & 15, 4)
        b = signed((r >> 4) & 15, 4)
        p = a * b  # exact, fits 8 bits
        acc = signed(acc + p, 24)
        scaled = signed(p * 7919, 24)
        total = sat + scaled
        sat = max(lo, min(hi, total))
        if not (lo <= sat + scaled <= hi):
            over += 1
        if i < SHOWN:
            out.append("%d %d %d %d %d %d %d" % (i, a, b, p, acc, sat, over))
        if (i + 1) % EVERY == 0:
            out.append("at %d %d %d %d" % (i + 1, acc, sat, over))
    if "--digest" in sys.argv:
        # the FNV-1a (64 bits) of all lines, each followed by a line feed: what the `test` block of mac.sq compares
        h = 14695981039346656037
        for line in out:
            for c in (line + "\n").encode("ascii"):
                h = ((h ^ c) * 1099511628211) & M64
        print("%016x" % h)
        return
    sys.stdout.buffer.write(("\n".join(out) + "\n").encode("ascii"))


main()
