from dataclasses import dataclass


class CalcError(Exception):
    pass


@dataclass
class Token:
    kind: str
    text: str
    pos: int


def lex(s):
    out = []
    i = 0
    while i < len(s):
        c = s[i]
        if c in " \t":
            i += 1
        elif c.isdigit():
            j = i
            while j < len(s) and s[j].isdigit():
                j += 1
            out.append(Token("num", s[i:j], i + 1))
            i = j
        elif c in "+-*/%^":
            out.append(Token("op", c, i + 1))
            i += 1
        elif c == "(":
            out.append(Token("open", c, i + 1))
            i += 1
        elif c == ")":
            out.append(Token("close", c, i + 1))
            i += 1
        else:
            raise CalcError("bad character '%s' at %d" % (c, i + 1))
    return out
