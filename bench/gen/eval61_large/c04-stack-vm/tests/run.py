import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
from concurrent.futures import ThreadPoolExecutor


def parallel(fn, items):
    with ThreadPoolExecutor(6) as ex:
        return list(ex.map(fn, items))


def vm(text):
    with Workdir() as w:
        p = w.file("prog.asm", text)
        return run_ok([p]).replace("\r\n", "\n")


def lines(*xs):
    return "".join(str(x) + "\n" for x in xs)


def wrap(x):
    return (x + (1 << 63)) % (1 << 64) - (1 << 63)


@test("arithmetic and print")
def t1():
    prog = """push 6
push 7
mul
print
push 10
push 3
sub
print
push -7
push 2
div
print
push -7
push 2
mod
print
push 7
push -2
div
print
push 7
push -2
mod
print
push 5
neg
print
push 0
neg
print
"""
    check_eq(vm(prog), lines(42, 7, -3, -1, -3, 1, -5, 0))


@test("stack words and comparisons")
def t2():
    prog = """push 1
push 2
swap
print
print
push 3
push 4
over
print
print
print
push 9
dup
add
print
push 5
push 5
eq
print
push 5
push 6
lt
print
push 5
push 6
gt
print
push 0
not
print
push 7
not
print
push 1
push 2
pop
print
"""
    check_eq(vm(prog), lines(1, 2, 3, 4, 3, 18, 1, 1, 0, 1, 0, 1))


@test("loops with labels, comments and blank lines")
def t3():
    prog = """# count down from 5
   push 5      # n
   store 0

loop:
   load 0
   jz end        # stop at zero
   load 0
   print
   load 0
   push 1
   sub
   store 0
   jmp loop
end:
   push 99
   print
"""
    check_eq(vm(prog), lines(5, 4, 3, 2, 1, 99))


@test("iterative factorial in memory slots, wrap-around at 64 bits")
def t4():
    prog = """push 1
store 0
push 1
store 1
again:
load 1
push 21
lt
jz done
load 0
load 1
mul
store 0
load 1
push 1
add
store 1
jmp again
done:
load 0
print
push 9223372036854775807
push 1
add
print
push 3037000500
dup
mul
print
push -9223372036854775808
push -1
div
print
push -9223372036854775808
push -1
mod
print
push -9223372036854775808
neg
print
"""
    f = 1
    for i in range(1, 21):
        f *= i
    check_eq(vm(prog), lines(f, wrap(2**63), wrap(3037000500**2), wrap(2**63), 0, wrap(2**63)))


@test("call and ret: recursive factorial and fibonacci")
def t5():
    prog = """push 10
call fact
print
push 15
call fib
print
halt
fact:
dup
jz base
dup
push 1
sub
call fact
mul
ret
base:
pop
push 1
ret
fib:
dup
push 2
lt
jnz small
dup
push 1
sub
call fib
swap
push 2
sub
call fib
add
ret
small:
ret
"""
    check_eq(vm(prog), lines(3628800, 610))


@test("primes below 60 with trial division")
def t6():
    prog = """push 2
store 0
outer:
load 0
push 60
lt
jz done
push 2
store 1
inner:
load 0
load 1
load 1
mul
lt
jnz isprime
load 0
load 1
mod
jz next
load 1
push 1
add
store 1
jmp inner
isprime:
load 0
print
next:
load 0
push 1
add
store 0
jmp outer
done:
halt
"""
    primes = [n for n in range(2, 60) if all(n % d for d in range(2, n))]
    check_eq(vm(prog), lines(*primes))


@test("printc, halt, falling off the end, label at the end")
def t7():
    prog = "push 72\nprintc\npush 105\nprintc\npush 10\nprintc\npush 233\nprintc\npush 10\nprintc\njmp end\npush 1\nprint\nend:\n"
    check_eq(vm(prog), "Hi\n\u00e9\n")
    check_eq(vm("push 1\nprint\nhalt\npush 2\nprint\n"), "1")
    check_eq(vm("# nothing\n\n"), "")


@test("runtime errors come after the output so far")
def t8():
    cases = [
        ("push 1\nprint\npush 5\npush 0\ndiv\n", "1\nerror: pc 4 (line 5): division by zero"),
        ("push 1\n\n# c\nadd\n", "error: pc 1 (line 4): stack underflow"),
        ("push 5\nprint\nswap\n", "5\nerror: pc 2 (line 3): stack underflow"),
        ("pop\n", "error: pc 0 (line 1): stack underflow"),
        ("push 1\nstore 16\n", "error: pc 1 (line 2): bad slot"),
        ("load -1\n", "error: pc 0 (line 1): bad slot"),
        ("store 3\n", "error: pc 0 (line 1): stack underflow"),
        ("push 1\nprint\nret\n", "1\nerror: pc 2 (line 3): return stack empty"),
        ("push 65\nprintc\nnot\n", "A\nerror: pc 2 (line 3): stack underflow"),
        ("push -5\nprintc\n", "error: pc 1 (line 2): bad character"),
        ("top:\njmp top\n", "error: pc 0 (line 2): step limit exceeded"),
        ("f:\ncall f\n", "error: pc 0 (line 2): call stack overflow"),
        ("push 1\ntop:\npush 1\nadd\njmp top\n", "error: pc 1 (line 3): step limit exceeded"),
    ]
    parallel(lambda c: check_eq(vm(c[0]), c[1], "program %r" % c[0]), cases)


@test("assembly errors: nothing runs")
def t9():
    cases = [
        ("push 1\nprint\nfoo\n", "error: line 3: unknown instruction 'foo'"),
        ("push 1\nprint\npush\n", "error: line 3: missing operand"),
        ("jmp\n", "error: line 1: missing operand"),
        ("push abc\n", "error: line 1: bad operand 'abc'"),
        ("push 1.5\n", "error: line 1: bad operand '1.5'"),
        ("push 9223372036854775808\n", "error: line 1: bad operand '9223372036854775808'"),
        ("push 1 2\n", "error: line 1: too many operands"),
        ("add 1\n", "error: line 1: too many operands"),
        ("push 1\njmp nowhere\n", "error: line 2: undefined label 'nowhere'"),
        ("a:\npush 1\na:\n", "error: line 3: duplicate label 'a'"),
        ("jmp zzz\nbogus\n", "error: line 2: unknown instruction 'bogus'"),
        ("PUSH 1\n", "error: line 1: unknown instruction 'PUSH'"),
        ("x: push 1\n", "error: line 1: unknown instruction 'x:'"),
    ]
    parallel(lambda c: check_eq(vm(c[0]), c[1], "program %r" % c[0]), cases)


@test("a step limit of exactly 100000 instructions")
def t10():
    body = "push 33332\nstore 0\nloop:\nload 0\njz end\nload 0\npush 1\nsub\nstore 0\njmp loop\nend:\nhalt\n"
    check_eq(vm(body), "error: pc 5 (line 7): step limit exceeded")
    ok_body = "push 1000\nstore 0\nloop:\nload 0\njz end\nload 0\npush 1\nsub\nstore 0\njmp loop\nend:\npush 7\nprint\n"
    check_eq(vm(ok_body), "7")


main("c04-stack-vm")
