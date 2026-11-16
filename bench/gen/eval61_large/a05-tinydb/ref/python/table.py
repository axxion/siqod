import operator
from dataclasses import dataclass

import schema

OPS = {
    "=": operator.eq,
    "!=": operator.ne,
    "<": operator.lt,
    "<=": operator.le,
    ">": operator.gt,
    ">=": operator.ge,
}


@dataclass
class Cond:
    col: str
    op: str
    val: object


class Table:
    def __init__(self, cols):
        self.cols = cols
        self.rows = []

    def index(self, name):
        for i, c in enumerate(self.cols):
            if c.name == name:
                return i
        raise ValueError("no such column " + name)

    def check(self, conds):
        for c in conds:
            if not schema.fits(self.cols[self.index(c.col)], c.val):
                raise ValueError("type mismatch in " + c.col)

    def matches(self, row, conds):
        return all(OPS[c.op](row[self.index(c.col)], c.val) for c in conds)

    def select(self, conds):
        return [r for r in self.rows if self.matches(r, conds)]

    def delete(self, conds):
        keep = [r for r in self.rows if not self.matches(r, conds)]
        n = len(self.rows) - len(keep)
        self.rows = keep
        return n

    def update(self, col, val, conds):
        n = 0
        for r in self.rows:
            if self.matches(r, conds):
                r[col] = val
                n += 1
        return n


def sort_rows(rows, col, desc):
    return sorted(rows, key=lambda r: r[col], reverse=desc)
