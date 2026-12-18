import re
from dataclasses import dataclass

import schema
import table
from schema import Column

TOKEN = re.compile(r"\s*(?:([A-Za-z_][A-Za-z0-9_]*)|(-?\d+)|'([^']*)'|(!=|<=|>=|[<>!(),*=]))")
SYNTAX = ValueError("syntax error")


@dataclass
class Select:
    table: str
    cols: list
    count: bool
    conds: list
    order: tuple


def tokenize(s):
    out = []
    pos = 0
    while s[pos:].strip():
        m = TOKEN.match(s, pos)
        if not m:
            raise SYNTAX
        word, num, text, sym = m.groups()
        if word is not None:
            out.append(("word", word))
        elif num is not None:
            out.append(("num", int(num)))
        elif text is not None:
            out.append(("text", text))
        else:
            out.append(("sym", sym))
        pos = m.end()
    return out


class Parser:
    def __init__(self, toks):
        self.toks = toks
        self.pos = 0

    def peek(self):
        return self.toks[self.pos] if self.pos < len(self.toks) else (None, None)

    def kw(self, w):
        if self.peek() == ("word", w):
            self.pos += 1
            return True
        return False

    def sym(self, s):
        if self.peek() == ("sym", s):
            self.pos += 1
            return True
        return False

    def need_kw(self, w):
        if not self.kw(w):
            raise SYNTAX

    def need_sym(self, s):
        if not self.sym(s):
            raise SYNTAX

    def ident(self):
        kind, x = self.peek()
        if kind != "word" or not (x[0].islower() or x[0] == "_"):
            raise SYNTAX
        self.pos += 1
        return x

    def literal(self):
        kind, x = self.peek()
        self.pos += 1
        if kind not in ("num", "text"):
            raise SYNTAX
        return x

    def conds(self):
        out = []
        if not self.kw("WHERE"):
            return out
        while True:
            col = self.ident()
            kind, op = self.peek()
            if kind != "sym" or op not in table.OPS:
                raise SYNTAX
            self.pos += 1
            out.append(table.Cond(col, op, self.literal()))
            if not self.kw("AND"):
                return out

    def done(self):
        if self.pos != len(self.toks):
            raise SYNTAX

    def list_of(self, item):
        out = [item()]
        while self.sym(","):
            out.append(item())
        return out


def parse(line):
    p = Parser(tokenize(line))
    if p.kw("CREATE"):
        p.need_kw("TABLE")
        name = p.ident()
        p.need_sym("(")

        def column():
            c, ty = p.ident(), p.ident()
            if ty not in ("int", "text"):
                raise SYNTAX
            return Column(c, ty == "int")

        cols = p.list_of(column)
        p.need_sym(")")
        p.done()
        return ("create", name, cols)
    if p.kw("INSERT"):
        p.need_kw("INTO")
        name = p.ident()
        p.need_kw("VALUES")
        p.need_sym("(")
        vals = p.list_of(p.literal)
        p.need_sym(")")
        p.done()
        return ("insert", name, vals)
    if p.kw("SELECT"):
        cols, count = [], False
        if p.kw("COUNT"):
            p.need_sym("(")
            p.need_sym("*")
            p.need_sym(")")
            count = True
        elif not p.sym("*"):
            cols = p.list_of(p.ident)
        p.need_kw("FROM")
        name = p.ident()
        conds = p.conds()
        order = None
        if p.kw("ORDER"):
            p.need_kw("BY")
            order = (p.ident(), p.kw("DESC"))
        p.done()
        return ("select", Select(name, cols, count, conds, order))
    if p.kw("DELETE"):
        p.need_kw("FROM")
        name = p.ident()
        conds = p.conds()
        p.done()
        return ("delete", name, conds)
    if p.kw("UPDATE"):
        name = p.ident()
        p.need_kw("SET")
        col = p.ident()
        p.need_sym("=")
        val = p.literal()
        conds = p.conds()
        p.done()
        return ("update", name, col, val, conds)
    raise SYNTAX


def execute(db, st):
    kind = st[0]
    if kind == "create":
        if st[1] in db:
            raise ValueError("table exists")
        db[st[1]] = table.Table(st[2])
        return []
    if kind == "select":
        s = st[1]
        t = lookup(db, s.table)
        idx = [t.index(c) for c in s.cols] or list(range(len(t.cols)))
        t.check(s.conds)
        rows = t.select(s.conds)
        if s.order:
            rows = table.sort_rows(rows, t.index(s.order[0]), s.order[1])
        if s.count:
            return ["count", str(len(rows)), "(1 rows)"]
        return (
            ["|".join(t.cols[i].name for i in idx)]
            + ["|".join(schema.show(r[i]) for i in idx) for r in rows]
            + ["(%d rows)" % len(rows)]
        )
    t = lookup(db, st[1])
    if kind == "insert":
        vals = st[2]
        if len(vals) != len(t.cols):
            raise ValueError("wrong number of values")
        for c, v in zip(t.cols, vals):
            if not schema.fits(c, v):
                raise ValueError("type mismatch in " + c.name)
        t.rows.append(vals)
        return []
    if kind == "delete":
        t.check(st[2])
        return ["deleted %d" % t.delete(st[2])]
    i = t.index(st[2])
    if not schema.fits(t.cols[i], st[3]):
        raise ValueError("type mismatch in " + st[2])
    t.check(st[4])
    return ["updated %d" % t.update(i, st[3], st[4])]


def lookup(db, name):
    if name not in db:
        raise ValueError("no such table")
    return db[name]
