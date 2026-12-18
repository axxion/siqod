#!/usr/bin/env python3
"""The accuracy oracle of the functions of `std.math` added by 7.14: measures them against mpmath (60 digits) or, for `fmod` and `rem`, exact Fractions.

The program `src/main.sq` draws the arguments (a fixed generator, so every target draws the same ones) and prints the bits of each argument and
of the result: `main NAME N`. This script runs it (`--exe PATH`, a program built for the host; or `--siq PATH` to run it on the interpreter) and
compares every result with the correctly rounded value: the error is in units of the last place of the correctly rounded result (`math.ulp`), a
special value (inf, NaN, a signed zero) must be exactly the one of IEEE 754 and C99.

    python measure_math.py --exe m.exe --n 1000000            all functions, 10^6 arguments each
    python measure_math.py --exe m.exe --n 2000 --limit 2     the test: fails when a function is over 2 ulp
"""
import argparse
import math
import multiprocessing
import struct
import subprocess
import sys
from fractions import Fraction

import mpmath
from mpmath import mp, mpf

mp.dps = 60

ONE = ["tanh", "sinh", "cosh", "asinh", "acosh", "atanh", "erf", "erfc", "log2", "log10", "log1p", "exp2", "expm1"]
TWO = ["hypot", "fmod", "opmod", "rem"]
MAXD = sys.float_info.max


def f64(bits):
    return struct.unpack("<d", struct.pack("<q", bits))[0]


def reference(name, x):
    """The exact value as an mpf (or an infinity/NaN as a float) for a finite or infinite double x."""
    if name == "tanh":
        return mpmath.tanh(x)
    if name == "sinh":
        return mpmath.sinh(x)
    if name == "cosh":
        return mpmath.cosh(x)
    if name == "asinh":
        return mpmath.asinh(x)
    if name == "acosh":
        return mpmath.acosh(x)
    if name == "atanh":
        return mpmath.atanh(x)
    if name == "erf":
        return mpmath.erf(x)
    if name == "erfc":
        return mpmath.erfc(x)
    if name == "log2":
        return mpmath.log(x) / mpmath.log(2)
    if name == "log10":
        return mpmath.log(x) / mpmath.log(10)
    if name == "log1p":
        return mpmath.log1p(x)
    if name == "exp2":
        return mpmath.power(2, x)
    if name == "expm1":
        return mpmath.expm1(x)
    raise KeyError(name)


def exact_fmod(x, y):
    fx, fy = Fraction(x), Fraction(y)
    q = fx / fy
    n = int(q)  # toward zero
    return float(fx - n * fy)


def exact_rem(x, y):
    fx, fy = Fraction(x), Fraction(y)
    q = fx / fy
    n = round(q)  # Fractions round half to even
    return float(fx - n * fy)


def ulp_error(ours, ref):
    """The error of the double `ours` against the exact `ref` in units of the last place of the correctly rounded `ref`."""
    if math.isnan(ours):
        return math.inf
    r = float(ref)  # correctly rounded (mpmath rounds to nearest); may be inf for an overflowing value
    if math.isinf(r):
        return 0.0 if ours == r else math.inf
    if math.isinf(ours):
        return math.inf
    u = math.ulp(r) if r != 0.0 else 5e-324
    if r != 0.0 and abs(ref) < MAXD:
        # the spacing of the doubles around the exact value: the unit of the last place of the correctly rounded value
        u = math.ulp(r)
    return float(abs(mpf(ours) - ref) / mpf(u))


def check_one(args):
    name, line = args
    parts = line.split()
    if name in TWO:
        x, y, r = f64(int(parts[0])), f64(int(parts[1])), f64(int(parts[2]))
        if name == "hypot":
            if math.isinf(x) or math.isinf(y):
                return (0.0 if math.isinf(r) and r > 0 else math.inf, x, y)
            ref = mpmath.sqrt(mpf(x) ** 2 + mpf(y) ** 2)
            return (ulp_error(r, ref), x, y)
        ref = exact_fmod(x, y) if name in ("fmod", "opmod") else exact_rem(x, y)
        # exact: the value and the sign of a zero
        if r != ref or (r == 0.0 and math.copysign(1.0, r) != math.copysign(1.0, x)):
            return (math.inf, x, y)
        return (0.0, x, y)
    x, r = f64(int(parts[0])), f64(int(parts[1]))
    if math.isnan(x):
        return (0.0 if math.isnan(r) else math.inf, x, 0.0)
    if math.isinf(x):
        return (check_special_inf(name, x, r), x, 0.0)
    domain_nan = (
        (name in ("log2", "log10") and x < 0.0)
        or (name == "log1p" and x < -1.0)
        or (name == "acosh" and x < 1.0)
        or (name == "atanh" and abs(x) > 1.0)
    )
    if domain_nan:
        return (0.0 if math.isnan(r) else math.inf, x, 0.0)
    if name in ("log2", "log10") and x == 0.0:
        return (0.0 if r == -math.inf else math.inf, x, 0.0)
    if name == "log1p" and x == -1.0:
        return (0.0 if r == -math.inf else math.inf, x, 0.0)
    if name == "atanh" and abs(x) == 1.0:
        return (0.0 if r == math.copysign(math.inf, x) else math.inf, x, 0.0)
    if x == 0.0 and name in ("tanh", "sinh", "asinh", "atanh", "erf", "expm1", "log1p"):
        return (0.0 if r == 0.0 and math.copysign(1.0, r) == math.copysign(1.0, x) else math.inf, x, 0.0)
    ref = reference(name, mpf(x))
    return (ulp_error(r, ref), x, 0.0)


def check_special_inf(name, x, r):
    pos = x > 0
    table = {
        "tanh": 1.0 if pos else -1.0,
        "sinh": x,
        "cosh": math.inf,
        "asinh": x,
        "erf": 1.0 if pos else -1.0,
        "erfc": 0.0 if pos else 2.0,
        "log2": math.inf if pos else None,
        "log10": math.inf if pos else None,
        "log1p": math.inf if pos else None,
        "exp2": math.inf if pos else 0.0,
        "expm1": math.inf if pos else -1.0,
        "acosh": math.inf if pos else None,
        "atanh": None,
    }
    want = table[name]
    if want is None:
        return 0.0 if math.isnan(r) else math.inf
    return 0.0 if r == want else math.inf


def run_program(args, name, n):
    cmd = ([args.exe] if args.exe else [args.siq, "run", args.main, "--"]) + [name, str(n)]
    out = subprocess.run(cmd, capture_output=True, text=True, check=True).stdout
    return out.splitlines()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe")
    ap.add_argument("--siq")
    ap.add_argument("--main", default="src/main.sq")
    ap.add_argument("--n", type=int, default=2000)
    ap.add_argument("--limit", type=float, default=None)
    ap.add_argument("--names", nargs="*")
    ap.add_argument("--procs", type=int, default=max(1, multiprocessing.cpu_count() - 1))
    args = ap.parse_args()
    names = args.names or ONE + TWO
    worst_all = 0.0
    with multiprocessing.Pool(args.procs) as pool:
        for name in names:
            lines = run_program(args, name, args.n)
            res = pool.map(check_one, [(name, ln) for ln in lines], chunksize=2000)
            worst = max(res, key=lambda t: t[0])
            over = sum(1 for t in res if t[0] > 1.0)
            print("%-8s n=%-8d max %.3f ulp (at %r %r)  over 1 ulp: %d" % (name, len(res), worst[0], worst[1], worst[2], over), flush=True)
            worst_all = max(worst_all, worst[0])
    if args.limit is not None and worst_all > args.limit:
        print("FAILED: a function is over %s ulp" % args.limit)
        sys.exit(1)
    print("all within", worst_all, "ulp")


if __name__ == "__main__":
    main()
