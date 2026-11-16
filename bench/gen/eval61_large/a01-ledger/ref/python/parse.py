from dataclasses import dataclass


@dataclass
class Cmd:
    op: str
    names: list
    amount: int = 0


ARITY = {"open": 3, "deposit": 3, "withdraw": 3, "transfer": 4, "close": 2}


def parse_line(line):
    t = line.split()
    if t[0] not in ARITY:
        raise ValueError("unknown command")
    if len(t) != ARITY[t[0]]:
        raise ValueError("bad syntax")
    names = t[1:2] if t[0] != "transfer" else t[1:3]
    if not all(n.isascii() and n.isalpha() and n.islower() for n in names):
        raise ValueError("bad name")
    if t[0] == "close":
        return Cmd("close", names)
    a = t[-1]
    if not (a.isascii() and a.isdigit()):
        raise ValueError("bad amount")
    return Cmd(t[0], names, int(a))
