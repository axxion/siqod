#!/usr/bin/env python3
"""Writes the constants of `compiler/std/mldsa.sq` that are tables or derived numbers (item 9.481), from the definitions of FIPS 204 and nothing else:

    python gen_mldsa_zetas.py            prints the `const ZETAS` line and the other derived constants
    python gen_mldsa_zetas.py --check    exits 1 when `compiler/std/mldsa.sq` does not hold exactly the printed `const ZETAS` line

zetas[k] = 1753^BitRev8(k) mod q (FIPS 204, 7.5, Appendix B), q = 8380417 = 2^23 - 2^13 + 1, 1753 a primitive 512th root of unity. The other numbers are the
ones the module derives with a multiplication and a shift instead of a division: floor(x / (2 gamma2)) as x * M >> 48 (M = ceil(2^48 / (2 gamma2)), exact for
every x below 2^23 because x * (M * 2 gamma2 - 2^48) < 2^48), and the fold 2^23 = 2^13 - 1 mod q.
"""
import sys, os

Q = 8380417


def bitrev8(m):
    return int(format(m, "08b")[::-1], 2)


def zetas():
    z = [pow(1753, bitrev8(k), Q) for k in range(256)]
    assert pow(1753, 256, Q) == Q - 1 and pow(1753, 512, Q) == 1
    return z


def main():
    z = zetas()
    line = "const ZETAS:List[Int]=[" + ",".join(str(x) for x in z) + "]"
    if "--check" in sys.argv:
        path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "std", "mldsa.sq")
        have = open(path, encoding="utf-8").read().replace("\r\n", "\n").split("\n")
        sys.exit(0 if line in have else 1)
    print(line)
    for g2 in ((Q - 1) // 88, (Q - 1) // 32):
        a = 2 * g2
        m = -(-(1 << 48) // a)
        e = m * a - (1 << 48)
        assert (Q - 1) % a == 0 and (Q - 1) * e < (1 << 48)
        print("gamma2", g2, "alpha", a, "M", m, "(Q-1)/alpha", (Q - 1) // a)
    assert (1 << 23) % Q == 8191 and pow(256, -1, Q) == 8347681
    print("256^-1 mod q =", pow(256, -1, Q))


main()
