import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def calc(lines):
    with Workdir() as w:
        p = w.file("in.txt", "\n".join(lines) + "\n")
        return run_ok([p]).strip().split("\n")


def case(name, pairs):
    def t():
        got = calc([p[0] for p in pairs])
        check_eq("\n".join(got), "\n".join(p[1] for p in pairs))

    test(name)(t)


case("plain numbers and precedence", [("42", "42"), ("1+2*3", "7"), ("(1+2)*3", "9"), ("2*3+4*5", "26"), ("  7  ", "7")])
case("subtraction is left associative", [("10-3-2", "5"), ("100-10-20-30", "40"), ("8-(3-2)", "7")])
case("division and modulo are left associative", [("100/10/5", "2"), ("100/(10/5)", "50"), ("17%5%2", "0"), ("2*3%4", "2")])
case("integer division truncates toward zero", [("7/2", "3"), ("-7/2", "-3"), ("7/-2", "-3"), ("-7%3", "-1"), ("7%-3", "1")])
case("power is right associative", [("2^3^2", "512"), ("2^10", "1024"), ("(2^3)^2", "64"), ("3^0", "1")])
case("unary minus", [("-5", "-5"), ("--5", "5"), ("-(2+3)", "-5"), ("3--2", "5"), ("2*-3", "-6"), ("---1", "-1")])
case("unary minus and power", [("-2^2", "-4"), ("(-2)^2", "4"), ("2^-0", "1"), ("-2^2^2", "-16")])
case("division by zero is an error", [("1/0", "error: division by zero"), ("5%0", "error: division by zero"), ("1+2/(3-3)", "error: division by zero"), ("0/5", "0")])
case(
    "syntax errors",
    [
        ("(1+2", "error: unexpected end of input"),
        ("1+", "error: unexpected end of input"),
        ("1 2", "error: unexpected '2' at 3"),
        ("*3", "error: unexpected '*' at 1"),
        ("(1+2))", "error: unexpected ')' at 6"),
        ("4 $ 4", "error: bad character '$' at 3"),
        ("2^-1", "error: negative exponent"),
        ("()", "error: unexpected ')' at 2"),
    ],
)


@test("comments, blank lines and a mixed file")
def t_mixed():
    got = calc(["# comment", "", "  1 + 1  ", "   ", "12 * (3 + 4) - 5 % 3", "1+2!", "# end"])
    check_eq("\n".join(got), "2\n82\nerror: bad character '!' at 4")


@test("a missing file is reported")
def t_missing():
    with Workdir() as w:
        out = run_ok([w.p("nope.txt")])
        check(out.strip().startswith("error: cannot read"), "want 'error: cannot read ...', got %r" % out)


main("f02-calc-pipeline")
