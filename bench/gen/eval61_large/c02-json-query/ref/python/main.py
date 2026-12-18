import sys

WS = b" \t\n\r"
ESC = {ord('"'): '"', ord("\\"): "\\", ord("/"): "/", ord("b"): "\b", ord("f"): "\f", ord("n"): "\n", ord("r"): "\r", ord("t"): "\t"}
SHOW = {"\b": "\\b", "\f": "\\f", "\n": "\\n", "\r": "\\r", "\t": "\\t", '"': '\\"', "\\": "\\\\"}


class ParseError(Exception):
    def __init__(self, pos, msg):
        super().__init__(msg)
        self.pos, self.msg = pos, msg


class Parser:
    def __init__(self, data):
        self.d, self.i = data, 0

    def skip(self):
        while self.i < len(self.d) and self.d[self.i] in WS:
            self.i += 1

    def unexpected(self):
        if self.i >= len(self.d):
            return ParseError(self.i, "unexpected end of input")
        return ParseError(self.i, "unexpected '%s'" % chr(self.d[self.i]))

    def value(self):
        self.skip()
        if self.i >= len(self.d):
            raise self.unexpected()
        c = chr(self.d[self.i])
        if c == "{":
            return self.obj()
        if c == "[":
            return self.arr()
        if c == '"':
            return ("str", self.string())
        if c == "-" or c.isdigit():
            return ("num", self.number())
        for word, kind in (("true", "true"), ("false", "false"), ("null", "null")):
            if c == word[0]:
                if self.d[self.i : self.i + len(word)] != word.encode():
                    raise ParseError(self.i, "invalid literal")
                self.i += len(word)
                return (kind,)
        raise self.unexpected()

    def digits(self):
        start = self.i
        while self.i < len(self.d) and 48 <= self.d[self.i] <= 57:
            self.i += 1
        return self.i - start

    def number(self):
        start = self.i
        if self.d[self.i] == 45:
            self.i += 1
        if self.i < len(self.d) and self.d[self.i] == 48:
            self.i += 1
        elif self.digits() == 0:
            raise ParseError(start, "invalid number")
        if self.i < len(self.d) and self.d[self.i] == 46:
            self.i += 1
            if self.digits() == 0:
                raise ParseError(start, "invalid number")
        if self.i < len(self.d) and self.d[self.i] in b"eE":
            self.i += 1
            if self.i < len(self.d) and self.d[self.i] in b"+-":
                self.i += 1
            if self.digits() == 0:
                raise ParseError(start, "invalid number")
        return self.d[start : self.i].decode()

    def hex4(self, at):
        h = self.d[at : at + 4]
        if len(h) != 4 or any(b not in b"0123456789abcdefABCDEF" for b in h):
            return None
        return int(h, 16)

    def string(self):
        start = self.i
        self.i += 1
        out = bytearray()
        while True:
            if self.i >= len(self.d):
                raise ParseError(start, "unterminated string")
            b = self.d[self.i]
            if b == 34:
                self.i += 1
                return out.decode("utf-8")
            if b < 32:
                raise ParseError(self.i, "control character in string")
            if b != 92:
                out.append(b)
                self.i += 1
                continue
            esc = self.d[self.i + 1] if self.i + 1 < len(self.d) else -1
            if esc in ESC:
                out += ESC[esc].encode()
                self.i += 2
                continue
            if esc != ord("u"):
                raise ParseError(self.i, "invalid escape")
            cp = self.hex4(self.i + 2)
            if cp is None:
                raise ParseError(self.i, "invalid escape")
            used = 6
            if 0xD800 <= cp < 0xDC00:
                lo = self.hex4(self.i + 8) if self.d[self.i + 6 : self.i + 8] == b"\\u" else None
                if lo is None or not 0xDC00 <= lo < 0xE000:
                    raise ParseError(self.i, "invalid escape")
                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00)
                used = 12
            elif 0xDC00 <= cp < 0xE000:
                raise ParseError(self.i, "invalid escape")
            out += chr(cp).encode()
            self.i += used

    def arr(self):
        self.i += 1
        items = []
        self.skip()
        if self.i < len(self.d) and self.d[self.i] == 93:
            self.i += 1
            return ("arr", items)
        while True:
            items.append(self.value())
            self.skip()
            if self.i < len(self.d) and self.d[self.i] == 44:
                self.i += 1
            elif self.i < len(self.d) and self.d[self.i] == 93:
                self.i += 1
                return ("arr", items)
            else:
                raise self.unexpected()

    def obj(self):
        self.i += 1
        items = []
        self.skip()
        if self.i < len(self.d) and self.d[self.i] == 125:
            self.i += 1
            return ("obj", items)
        while True:
            self.skip()
            if self.i >= len(self.d) or self.d[self.i] != 34:
                raise self.unexpected()
            key = self.string()
            self.skip()
            if self.i >= len(self.d) or self.d[self.i] != 58:
                raise self.unexpected()
            self.i += 1
            items.append((key, self.value()))
            self.skip()
            if self.i < len(self.d) and self.d[self.i] == 44:
                self.i += 1
            elif self.i < len(self.d) and self.d[self.i] == 125:
                self.i += 1
                return ("obj", items)
            else:
                raise self.unexpected()


def quote(s):
    out = ['"']
    for ch in s:
        if ch in SHOW:
            out.append(SHOW[ch])
        elif ord(ch) < 32:
            out.append("\\u%04x" % ord(ch))
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def render(v, pretty, depth=0):
    k = v[0]
    if k in ("true", "false", "null"):
        return k
    if k == "num":
        return v[1]
    if k == "str":
        return quote(v[1])
    items = v[1]
    if not items:
        return "[]" if k == "arr" else "{}"
    if k == "arr":
        parts = [render(x, pretty, depth + 1) for x in items]
        o, c = "[", "]"
    else:
        sep = ": " if pretty else ":"
        parts = [quote(key) + sep + render(x, pretty, depth + 1) for key, x in items]
        o, c = "{", "}"
    if not pretty:
        return o + ",".join(parts) + c
    pad = "  " * (depth + 1)
    return o + "\n" + ",\n".join(pad + p for p in parts) + "\n" + "  " * depth + c


def parse_query(q):
    steps = []
    if q == ".":
        return steps
    i = 0
    while i < len(q):
        if q[i] == ".":
            j = i + 1
            while j < len(q) and (q[j].isascii() and (q[j].isalnum() or q[j] in "_-")):
                j += 1
            if j == i + 1:
                if q[i + 1 : i + 2] == "#" and i + 2 == len(q):
                    steps.append(("len", None, q))
                    return steps
                return None
            steps.append(("key", q[i + 1 : j], q[:j]))
            i = j
        elif q[i] == "[":
            j = q.find("]", i)
            if j < 0 or not q[i + 1 : j].isascii() or not q[i + 1 : j].isdigit():
                return None
            steps.append(("idx", int(q[i + 1 : j]), q[: j + 1]))
            i = j + 1
        else:
            return None
    return steps


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    args = sys.argv[1:]
    pretty = "--pretty" in args
    args = [a for a in args if a != "--pretty"]
    with open(args[0], "rb") as f:
        data = f.read()
    p = Parser(data)
    try:
        v = p.value()
        p.skip()
        if p.i < len(data):
            raise ParseError(p.i, "trailing data")
    except ParseError as e:
        print("error: byte %d: %s" % (e.pos, e.msg))
        return
    for q in args[1:]:
        print(answer(v, q, pretty))


def answer(v, q, pretty):
    steps = parse_query(q)
    if steps is None:
        return "error: bad query"
    for kind, arg, text in steps:
        if kind == "key" and v[0] == "obj":
            found = [x for k, x in v[1] if k == arg]
            if found:
                v = found[0]
                continue
        elif kind == "idx" and v[0] == "arr" and arg < len(v[1]):
            v = v[1][arg]
            continue
        elif kind == "len" and v[0] in ("arr", "obj"):
            v = ("num", str(len(v[1])))
            continue
        return "error: no value at " + text
    return render(v, pretty)


main()
