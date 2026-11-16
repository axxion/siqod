import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def script(text, expected, nl="\n"):
    with Workdir() as w:
        path = w.file("prog.calc", text)
        if nl != "\n":
            open(path, "w", newline="").write(text.replace("\n", nl))
        check_eq(run_ok([path]), expected)


@test("precedence and associativity")
def t1():
    script("1 + 2 * 3\n(1 + 2) * 3\n10 - 4 - 3\n2 ** 3 ** 2\n-2 ** 2\n2 ** -2\n7 / 2\n-7 / 2\n7 % 3\n-7 % 3\n7.0 / 2\n1 / 3.0\n",
           "7\n9\n3\n512\n-4\n0.25\n3\n-3\n1\n-1\n3.5\n0.333333\n")


@test("float printing rule")
def t2():
    script("0.1 + 0.2\n3.0\n2.5 * 2\n0.0000001\n-0.0000001\n100.125 * 1\n1.23456789\n-1.5 * 2\n10 / 4.0\n",
           "0.3\n3.0\n5.0\n0.0\n0.0\n100.125\n1.234568\n-3.0\n2.5\n")


@test("variables and functions")
def t3():
    script("let x = 4\nlet y = x * 2.5\ny\ndef sq(a) = a * a\ndef hyp(a, b) = sqrt(sq(a) + sq(b))\nhyp(3, 4)\nsq(x) + 1\nlet x = 10\nx + y\n",
           "10.0\n5.0\n17\n20.0\n")


@test("builtins")
def t4():
    script("min(3, 2.5)\nmax(1, 2)\nabs(-3)\nabs(-2.5)\nsqrt(2)\nmax(min(5, 9), 4 - 1)\n",
           "2.5\n2\n3\n2.5\n1.414214\n5\n")


@test("comments blank lines and spacing")
def t5():
    script("# header\n\nlet a = 1   # trailing\n   a + 1\n\t(a)+(a)  # two\n#last\n", "2\n2\n")


@test("unary minus and parentheses")
def t6():
    script("-(3 + 4) * 2\n- -3\n--3\n2 * -3\n-x1\nlet x1 = 5\n-x1 ** 2\n",
           "-14\n3\n3\n-6\nerror: 5:2 undefined name 'x1'\n-25\n")


@test("syntax errors report line and column, the run goes on")
def t7():
    script("1 +\n2 $ 3\n(1 + 2\n1 2\n  )\nlet = 3\n3 3.5\n4\n",
           "error: 1:4 unexpected end of line\n"
           "error: 2:3 unexpected character '$'\n"
           "error: 3:7 unexpected end of line\n"
           "error: 4:3 unexpected '2'\n"
           "error: 5:3 unexpected ')'\n"
           "error: 6:5 unexpected '='\n"
           "error: 7:3 unexpected '3.5'\n"
           "4\n")


@test("name and arity errors")
def t8():
    script("foo + 1\nbar(1)\ndef g(a, b) = a - b\ng(1)\ng(1, 2, 3)\nabs(1, 2)\nlet z = 1 / 0\nz\ndef min(a) = a\n",
           "error: 1:1 undefined name 'foo'\n"
           "error: 2:1 undefined function 'bar'\n"
           "error: 4:1 function 'g' expects 2 arguments, got 1\n"
           "error: 5:1 function 'g' expects 2 arguments, got 3\n"
           "error: 6:1 function 'abs' expects 1 arguments, got 2\n"
           "error: 7:11 division by zero\n"
           "error: 8:1 undefined name 'z'\n"
           "error: 9:5 'min' is a builtin\n")


@test("arithmetic errors")
def t9():
    script("5 % 0\n5 / 0.0\n5.5 % 2\n2 ** 0.5\n0 ** -1\nsqrt(0 - 4)\n1 + 1\n",
           "error: 1:3 division by zero\n"
           "error: 2:3 division by zero\n"
           "error: 3:5 '%' needs integers\n"
           "error: 4:3 exponent must be an integer\n"
           "error: 5:3 division by zero\n"
           "error: 6:1 sqrt of a negative number\n"
           "2\n")


@test("an error inside a function body points at the definition")
def t10():
    script("def f(a) = a + b\nf(1)\nlet b = 2\nf(1)\ndef h(n) = 10 / n\nh(0)\nh(4)\n",
           "error: 1:16 undefined name 'b'\n3\nerror: 5:15 division by zero\n2\n")


@test("larger script")
def t11():
    script("def area(r) = 3.14159 * r ** 2\ndef tri(n) = n * (n + 1) / 2\narea(2)\ntri(100)\nlet big = 2 ** 40\nbig * 3\nbig / 1000\n"
           "def poly(x) = 3 * x ** 3 - 2 * x ** 2 + x - 7\npoly(-2)\npoly(1.5)\nlet t = tri(10) % 7\nt\n",
           "12.56636\n5050\n3298534883328\n1099511627\n-41\n0.125\n6\n")


@test("windows line endings")
def t12():
    script("let a = 3\r\na * 2\r\n1 +\r\n", "6\nerror: 3:4 unexpected end of line\n")


main("c01-expr-lang")
