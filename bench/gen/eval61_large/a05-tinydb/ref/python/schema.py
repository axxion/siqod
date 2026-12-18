from dataclasses import dataclass


@dataclass
class Column:
    name: str
    is_int: bool


def show(v):
    return str(v)


def compare(a, b):
    return (a > b) - (a < b)


def fits(col, v):
    return isinstance(v, int) == col.is_int
