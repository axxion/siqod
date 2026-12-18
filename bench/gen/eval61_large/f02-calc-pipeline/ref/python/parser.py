from lexer import CalcError


def unexpected(ts, i):
    if i >= len(ts):
        return CalcError("unexpected end of input")
    return CalcError("unexpected '%s' at %d" % (ts[i].text, ts[i].pos))


class Parser:
    def __init__(self, ts):
        self.ts = ts
        self.i = 0

    def is_op(self, ops):
        return self.i < len(self.ts) and self.ts[self.i].kind == "op" and self.ts[self.i].text in ops

    def parse(self):
        n = self.expr()
        if self.i < len(self.ts):
            raise unexpected(self.ts, self.i)
        return n

    def expr(self):
        left = self.term()
        while self.is_op("+-"):
            op = self.ts[self.i].text
            self.i += 1
            left = (op, left, self.term())
        return left

    def term(self):
        left = self.unary()
        while self.is_op("*/%"):
            op = self.ts[self.i].text
            self.i += 1
            left = (op, left, self.unary())
        return left

    def unary(self):
        if self.is_op("-"):
            self.i += 1
            return ("neg", self.unary())
        return self.power()

    def power(self):
        base = self.atom()
        if self.is_op("^"):
            self.i += 1
            return ("^", base, self.unary())
        return base

    def atom(self):
        if self.i >= len(self.ts):
            raise unexpected(self.ts, self.i)
        t = self.ts[self.i]
        if t.kind == "num":
            self.i += 1
            return ("num", int(t.text))
        if t.kind == "open":
            self.i += 1
            inner = self.expr()
            if self.i < len(self.ts) and self.ts[self.i].kind == "close":
                self.i += 1
                return inner
        raise unexpected(self.ts, self.i)


def parse(ts):
    return Parser(ts).parse()
