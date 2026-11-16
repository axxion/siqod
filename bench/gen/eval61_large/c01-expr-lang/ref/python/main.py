import math
import sys

BUILTINS = {"min": 2, "max": 2, "abs": 1, "sqrt": 1}


class Err(Exception):
    def __init__(self, line, col, msg):
        super().__init__(msg)
        self.line, self.col, self.msg = line, col, msg


def tokenize(src, ln):
    toks = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c in " \t":
            i += 1
        elif c == "#":
            break
        elif "0" <= c <= "9":
            j = i
            while j < n and "0" <= src[j] <= "9":
                j += 1
            if j + 1 < n and src[j] == "." and "0" <= src[j + 1] <= "9":
                j += 1
                while j < n and "0" <= src[j] <= "9":
                    j += 1
            toks.append(("num", src[i:j], i + 1))
            i = j
        elif c.isalpha() or c == "_":
            j = i
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            toks.append(("id", src[i:j], i + 1))
            i = j
        elif src.startswith("**", i):
            toks.append(("op", "**", i + 1))
            i += 2
        elif c in "+-*/%()=,":
            toks.append(("op", c, i + 1))
            i += 1
        else:
            raise Err(ln, i + 1, "unexpected character '%s'" % c)
    toks.append(("end", "", n + 1))
    return toks


class Parser:
    def __init__(self, toks, ln):
        self.toks, self.i, self.ln = toks, 0, ln

    def peek(self):
        return self.toks[self.i]

    def fail(self, tok):
        if tok[0] == "end":
            return Err(self.ln, tok[2], "unexpected end of line")
        return Err(self.ln, tok[2], "unexpected '%s'" % tok[1])

    def is_op(self, text):
        t = self.peek()
        return t[0] == "op" and t[1] == text

    def expect(self, text):
        if not self.is_op(text):
            raise self.fail(self.peek())
        self.i += 1

    def name(self):
        t = self.peek()
        if t[0] != "id":
            raise self.fail(t)
        self.i += 1
        return t

    def finish(self):
        if self.peek()[0] != "end":
            raise self.fail(self.peek())

    def add(self):
        left = self.mul()
        while self.is_op("+") or self.is_op("-"):
            t = self.peek()
            self.i += 1
            left = ("bin", t[1], left, self.mul(), self.ln, t[2])
        return left

    def mul(self):
        left = self.unary()
        while self.is_op("*") or self.is_op("/") or self.is_op("%"):
            t = self.peek()
            self.i += 1
            left = ("bin", t[1], left, self.unary(), self.ln, t[2])
        return left

    def unary(self):
        if self.is_op("-"):
            t = self.peek()
            self.i += 1
            return ("neg", self.unary(), self.ln, t[2])
        return self.power()

    def power(self):
        base = self.atom()
        if self.is_op("**"):
            t = self.peek()
            self.i += 1
            return ("bin", "**", base, self.unary(), self.ln, t[2])
        return base

    def atom(self):
        t = self.peek()
        if t[0] == "num":
            self.i += 1
            v = float(t[1]) if "." in t[1] else int(t[1])
            return ("lit", v, self.ln, t[2])
        if t[0] == "id":
            self.i += 1
            if not self.is_op("("):
                return ("var", t[1], self.ln, t[2])
            self.i += 1
            args = []
            if not self.is_op(")"):
                args.append(self.add())
                while self.is_op(","):
                    self.i += 1
                    args.append(self.add())
            self.expect(")")
            return ("call", t[1], args, self.ln, t[2])
        if self.is_op("("):
            self.i += 1
            e = self.add()
            self.expect(")")
            return e
        raise self.fail(t)


def trunc_div(a, b):
    q = abs(a) // abs(b)
    return -q if (a < 0) != (b < 0) else q


def evaluate(e, loc, glob, funcs):
    kind = e[0]
    if kind == "lit":
        return e[1]
    if kind == "var":
        if e[1] in loc:
            return loc[e[1]]
        if e[1] in glob:
            return glob[e[1]]
        raise Err(e[2], e[3], "undefined name '%s'" % e[1])
    if kind == "neg":
        return -evaluate(e[1], loc, glob, funcs)
    if kind == "call":
        _, name, args, ln, col = e
        vals = [evaluate(a, loc, glob, funcs) for a in args]
        if name in BUILTINS:
            want = BUILTINS[name]
        elif name in funcs:
            want = len(funcs[name][0])
        else:
            raise Err(ln, col, "undefined function '%s'" % name)
        if len(vals) != want:
            raise Err(ln, col, "function '%s' expects %d arguments, got %d" % (name, want, len(vals)))
        if name == "min":
            return vals[1] if vals[1] < vals[0] else vals[0]
        if name == "max":
            return vals[1] if vals[1] > vals[0] else vals[0]
        if name == "abs":
            return abs(vals[0])
        if name == "sqrt":
            if vals[0] < 0:
                raise Err(ln, col, "sqrt of a negative number")
            return math.sqrt(vals[0])
        params, body = funcs[name]
        return evaluate(body, dict(zip(params, vals)), glob, funcs)
    _, op, l, r, ln, col = e
    a = evaluate(l, loc, glob, funcs)
    b = evaluate(r, loc, glob, funcs)
    both_int = isinstance(a, int) and isinstance(b, int)
    if op == "+":
        return a + b
    if op == "-":
        return a - b
    if op == "*":
        return a * b
    if op == "**":
        if not isinstance(b, int):
            raise Err(ln, col, "exponent must be an integer")
        if b >= 0:
            return a ** b
        if a == 0:
            raise Err(ln, col, "division by zero")
        return 1.0 / (float(a) ** (-b))
    if b == 0:
        raise Err(ln, col, "division by zero")
    if op == "/":
        return trunc_div(a, b) if both_int else a / b
    if not both_int:
        raise Err(ln, col, "'%' needs integers")
    return a - b * trunc_div(a, b)


def fmt(v):
    if isinstance(v, int):
        return str(v)
    ax = abs(v)
    n = int(ax * 1000000.0 + 0.5)
    ip, fp = divmod(n, 1000000)
    frac = ("%06d" % fp).rstrip("0") or "0"
    return "%s%d.%s" % ("-" if v < 0 and n != 0 else "", ip, frac)


def run_line(src, ln, glob, funcs):
    toks = tokenize(src, ln)
    if len(toks) == 1:
        return None
    p = Parser(toks, ln)
    first = toks[0]
    if first[0] == "id" and first[1] == "let":
        p.i = 1
        name = p.name()
        p.expect("=")
        e = p.add()
        p.finish()
        glob[name[1]] = evaluate(e, {}, glob, funcs)
        return None
    if first[0] == "id" and first[1] == "def":
        p.i = 1
        name = p.name()
        if name[1] in BUILTINS:
            raise Err(ln, name[2], "'%s' is a builtin" % name[1])
        p.expect("(")
        params = []
        if not p.is_op(")"):
            params.append(p.name()[1])
            while p.is_op(","):
                p.i += 1
                params.append(p.name()[1])
        p.expect(")")
        p.expect("=")
        body = p.add()
        p.finish()
        funcs[name[1]] = (params, body)
        return None
    e = p.add()
    p.finish()
    return fmt(evaluate(e, {}, glob, funcs))


def main():
    try:
        with open(sys.argv[1], encoding="utf-8", newline="") as f:
            text = f.read()
    except OSError:
        print("error: cannot read " + sys.argv[1])
        return
    glob, funcs = {}, {}
    for ln, raw in enumerate(text.split("\n"), 1):
        try:
            out = run_line(raw.replace("\r", ""), ln, glob, funcs)
        except Err as e:
            print("error: %d:%d %s" % (e.line, e.col, e.msg))
            continue
        if out is not None:
            print(out)


main()
