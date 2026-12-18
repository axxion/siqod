import sys

LIMIT = 100000
MAX_CALLS = 1000
SLOTS = 16
NO_ARG = {"pop", "dup", "swap", "over", "add", "sub", "mul", "div", "mod", "neg", "eq", "lt", "gt", "not", "ret", "print", "printc", "halt"}
INT_ARG = {"push", "load", "store"}
LABEL_ARG = {"jmp", "jz", "jnz", "call"}
LO, HI = -(1 << 63), (1 << 63) - 1


class AsmError(Exception):
    pass


class RunError(Exception):
    pass


def wrap(x):
    return (x + (1 << 63)) % (1 << 64) - (1 << 63)


def is_int(tok):
    body = tok[1:] if tok[:1] == "-" else tok
    return body.isascii() and body.isdigit() and LO <= int(tok) <= HI


def is_name(tok):
    return tok[:1].isalpha() or tok[:1] == "_"


def assemble(text):
    prog, labels = [], {}
    for ln, raw in enumerate(text.split("\n"), 1):
        toks = raw.split("#")[0].split()
        if not toks:
            continue
        if len(toks) == 1 and toks[0].endswith(":") and len(toks[0]) > 1:
            name = toks[0][:-1]
            if name in labels:
                raise AsmError("line %d: duplicate label '%s'" % (ln, name))
            labels[name] = len(prog)
            continue
        op, args = toks[0], toks[1:]
        if op in NO_ARG:
            if args:
                raise AsmError("line %d: too many operands" % ln)
            prog.append((op, None, ln))
            continue
        if op not in INT_ARG and op not in LABEL_ARG:
            raise AsmError("line %d: unknown instruction '%s'" % (ln, op))
        if not args:
            raise AsmError("line %d: missing operand" % ln)
        if len(args) > 1:
            raise AsmError("line %d: too many operands" % ln)
        if op in INT_ARG:
            if not is_int(args[0]):
                raise AsmError("line %d: bad operand '%s'" % (ln, args[0]))
            prog.append((op, int(args[0]), ln))
        else:
            if not is_name(args[0]):
                raise AsmError("line %d: bad operand '%s'" % (ln, args[0]))
            prog.append((op, args[0], ln))
    for i, (op, arg, ln) in enumerate(prog):
        if op in LABEL_ARG:
            if arg not in labels:
                raise AsmError("line %d: undefined label '%s'" % (ln, arg))
            prog[i] = (op, labels[arg], ln)
    return prog


def trunc_div(a, b):
    q = abs(a) // abs(b)
    return -q if (a < 0) != (b < 0) else q


def run(prog, out):
    stack, calls, mem = [], [], [0] * SLOTS
    pc = steps = 0

    def need(n):
        if len(stack) < n:
            raise RunError("stack underflow")

    while pc < len(prog):
        op, arg, ln = prog[pc]
        try:
            if steps == LIMIT:
                raise RunError("step limit exceeded")
            steps += 1
            nxt = pc + 1
            if op == "push":
                stack.append(arg)
            elif op == "pop":
                need(1)
                stack.pop()
            elif op == "dup":
                need(1)
                stack.append(stack[-1])
            elif op == "swap":
                need(2)
                stack[-1], stack[-2] = stack[-2], stack[-1]
            elif op == "over":
                need(2)
                stack.append(stack[-2])
            elif op in ("add", "sub", "mul", "div", "mod", "eq", "lt", "gt"):
                need(2)
                b, a = stack.pop(), stack.pop()
                if op == "add":
                    r = wrap(a + b)
                elif op == "sub":
                    r = wrap(a - b)
                elif op == "mul":
                    r = wrap(a * b)
                elif op == "eq":
                    r = int(a == b)
                elif op == "lt":
                    r = int(a < b)
                elif op == "gt":
                    r = int(a > b)
                else:
                    if b == 0:
                        raise RunError("division by zero")
                    q = wrap(trunc_div(a, b))
                    r = q if op == "div" else wrap(a - b * q)
                stack.append(r)
            elif op == "neg":
                need(1)
                stack.append(wrap(-stack.pop()))
            elif op == "not":
                need(1)
                stack.append(int(stack.pop() == 0))
            elif op == "jmp":
                nxt = arg
            elif op in ("jz", "jnz"):
                need(1)
                if (stack.pop() == 0) == (op == "jz"):
                    nxt = arg
            elif op == "call":
                if len(calls) >= MAX_CALLS:
                    raise RunError("call stack overflow")
                calls.append(pc + 1)
                nxt = arg
            elif op == "ret":
                if not calls:
                    raise RunError("return stack empty")
                nxt = calls.pop()
            elif op == "load":
                if not 0 <= arg < SLOTS:
                    raise RunError("bad slot")
                stack.append(mem[arg])
            elif op == "store":
                need(1)
                if not 0 <= arg < SLOTS:
                    raise RunError("bad slot")
                mem[arg] = stack.pop()
            elif op == "print":
                need(1)
                out.append("%d\n" % stack.pop())
            elif op == "printc":
                need(1)
                c = stack.pop()
                if not (0 <= c <= 0x10FFFF) or 0xD800 <= c < 0xE000:
                    raise RunError("bad character")
                out.append(chr(c))
            elif op == "halt":
                return
            pc = nxt
        except RunError as e:
            raise RunError("pc %d (line %d): %s" % (pc, ln, e))


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    with open(sys.argv[1], encoding="utf-8") as f:
        text = f.read()
    try:
        prog = assemble(text)
    except AsmError as e:
        print("error: %s" % e)
        return
    out = []
    try:
        run(prog, out)
    except RunError as e:
        text = "".join(out)
        sys.stdout.write(text + ("\n" if text and not text.endswith("\n") else ""))
        print("error: %s" % e)
        return
    sys.stdout.write("".join(out))


main()
