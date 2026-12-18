import os, random, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

sys.set_int_max_str_digits(0)


def go(text):
    with Workdir() as w:
        p = w.file("in.txt", text)
        return run_ok([p])


@test("small arithmetic and negatives")
def t1():
    check_eq(
        go("1 2 +\n5 7 -\n-3 4 *\n0 0 -\n-5 -5 *\n999999 1 +\n1000000 1 -\n0 neg\n-12 abs\n3 9 max\n-3 -9 max\n"),
        "3\n-2\n-12\n0\n25\n1000000\n999999\n0\n12\n9\n-3",
    )


@test("carries across limbs")
def t2():
    check_eq(
        go("999999999999 1 +\n1000000000000 1 -\n123456789012345678901234567890 987654321098765432109876543210 +\n"
           "100000000000000000000 99999999999999999999 -\n99999999999999999999 99999999999999999999 -\n"),
        "1000000000000\n999999999999\n1111111110111111111011111111100\n1\n0",
    )


@test("multiplication")
def t3():
    a, b = 123456789012345678901234567890, 987654321987654321
    check_eq(
        go("%d %d *\n-%d %d *\n%d 0 *\n1000000 1000000 *\n" % (a, b, a, b, a)),
        "%d\n%d\n0\n1000000000000" % (a * b, -a * b),
    )


@test("pow and fact against exact values")
def t4():
    import math
    check_eq(
        go("2 100 pow\n-3 5 pow\n7 0 pow\n0 0 pow\n10 30 pow\n25 fact\n0 fact\n1 fact\n300 fact\n-2 3 pow abs\n"),
        "\n".join(str(v) for v in [2**100, (-3)**5, 1, 1, 10**30, math.factorial(25), 1, 1, math.factorial(300), 8]),
    )


@test("mixed rpn expressions")
def t5():
    check_eq(
        go("2 3 + 4 * 5 -\n10 fact 2 10 pow -\n1 2 3 4 + + +\n3 4 max 5 6 max *\n"),
        "15\n%d\n10\n24" % (3628800 - 1024),
    )


@test("random expressions against exact integers")
def t6():
    rnd = random.Random(61)
    lines = []
    outs = []
    for _ in range(40):
        vals = [rnd.randint(-10**rnd.randint(1, 40), 10**rnd.randint(1, 40)) for _ in range(3)]
        ops = [rnd.choice("+-*") for _ in range(2)]
        lines.append("%d %d %s %d %s" % (vals[0], vals[1], ops[0], vals[2], ops[1]))
        x = {"+": lambda a, b: a + b, "-": lambda a, b: a - b, "*": lambda a, b: a * b}
        outs.append(str(x[ops[1]](x[ops[0]](vals[0], vals[1]), vals[2])))
    check_eq(go("\n".join(lines) + "\n"), "\n".join(outs))


@test("errors, comments and blank lines")
def t7():
    check_eq(
        go("# start\n\n1 +\n+\n1 2\nfoo\n1 2 3 + \n12abc 1 +\n+5 1 +\n\n7\n   \n1.5\nfact\n-1 fact\n3000 fact\n2 -1 pow\n2 10001 pow\n5 neg neg\n"),
        "error: stack underflow\nerror: stack underflow\nerror: leftover values\nerror: unknown token foo\n"
        "error: leftover values\nerror: unknown token 12abc\nerror: unknown token +5\n7\nerror: unknown token 1.5\n"
        "error: stack underflow\nerror: bad factorial\nerror: bad factorial\nerror: bad exponent\nerror: bad exponent\n5",
    )


@test("a long factorial is exact and fast")
def t8():
    import math
    check_eq(go("1000 fact\n3 700 pow 3 699 pow -\n"), "%d\n%d" % (math.factorial(1000), 3**700 - 3**699))


@test("missing file")
def t9():
    out = run_ok(["/no/such/file"])
    check(out.startswith("cannot read"), "want 'cannot read ...', got %r" % out[:80])


main("a03-bigint")
