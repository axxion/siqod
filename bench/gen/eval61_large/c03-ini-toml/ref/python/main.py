import sys

KEYCH = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")
ESCAPES = {'"': '"', "\\": "\\", "n": "\n", "t": "\t", "r": "\r"}


class ConfigError(Exception):
    def __init__(self, line, msg):
        super().__init__(msg)
        self.line, self.msg = line, msg


class Parser:
    def __init__(self, text):
        self.t = text.replace("\r\n", "\n")
        self.i = 0
        self.values = {}
        self.tables = set()
        self.declared = set()

    def line(self, pos=None):
        return self.t.count("\n", 0, self.i if pos is None else pos) + 1

    def fail(self, msg, pos=None):
        raise ConfigError(self.line(pos), msg)

    def cur(self):
        return self.t[self.i] if self.i < len(self.t) else ""

    def skip_blank(self):
        while self.cur() in (" ", "\t"):
            self.i += 1

    def skip_comment(self):
        if self.cur() == "#":
            while self.cur() not in ("\n", ""):
                self.i += 1

    def skip_all(self):
        while self.cur() in (" ", "\t", "\n", "#"):
            if self.cur() == "#":
                self.skip_comment()
            else:
                self.i += 1

    def end_of_line(self):
        self.skip_blank()
        self.skip_comment()
        if self.cur() not in ("\n", ""):
            self.fail("trailing characters after value")

    def parse(self):
        table = ""
        while True:
            self.skip_all()
            if self.cur() == "":
                return
            if self.cur() == "[":
                table = self.header()
            else:
                self.assignment(table)

    def valid_path(self, parts):
        return all(p and all(c in KEYCH for c in p) for p in parts)

    def header(self):
        end = self.t.find("]", self.i)
        nl = self.t.find("\n", self.i)
        if end < 0 or (0 <= nl < end):
            self.fail("invalid table header")
        name = self.t[self.i + 1 : end].strip(" \t")
        parts = name.split(".")
        if not self.valid_path(parts):
            self.fail("invalid table header")
        self.i = end + 1
        rest_ok = True
        self.skip_blank()
        self.skip_comment()
        if self.cur() not in ("\n", ""):
            rest_ok = False
        if not rest_ok:
            self.fail("invalid table header")
        self.claim_prefixes(parts[:-1])
        if name in self.values:
            self.fail("'%s' is not a table" % name)
        if name in self.declared:
            self.fail("duplicate table '%s'" % name)
        self.declared.add(name)
        self.tables.add(name)
        return name

    def claim_prefixes(self, parts):
        for n in range(1, len(parts) + 1):
            p = ".".join(parts[:n])
            if p in self.values:
                self.fail("'%s' is not a table" % p)
            self.tables.add(p)

    def assignment(self, table):
        start = self.i
        while self.cur() not in (" ", "\t", "=", "\n", ""):
            self.i += 1
        key = self.t[start : self.i]
        parts = key.split(".")
        if not self.valid_path(parts):
            self.fail("invalid key", start)
        self.skip_blank()
        if self.cur() != "=":
            self.fail("expected '='")
        self.i += 1
        self.skip_blank()
        full = (table + "." if table else "") + key
        fparts = full.split(".")
        value = self.value()
        self.end_of_line()
        self.claim_prefixes(fparts[:-1])
        if full in self.values or full in self.tables:
            self.fail("duplicate key '%s'" % full, start)
        self.values[full] = value

    def value(self):
        c = self.cur()
        if c == '"' or c == "'":
            return self.string(c)
        if c == "[":
            return self.array()
        start = self.i
        while self.cur() not in (" ", "\t", ",", "]", "#", "\n", ""):
            self.i += 1
        tok = self.t[start : self.i]
        if tok in ("true", "false"):
            return ("bool", tok)
        num = number(tok)
        if num is None:
            self.fail("invalid value", start)
        return num

    def string(self, q):
        start = self.i
        self.i += 1
        out = []
        while True:
            c = self.cur()
            if c in ("\n", ""):
                self.fail("unterminated string", start)
            if c == q:
                self.i += 1
                return ("str", "".join(out))
            if c == "\\" and q == '"':
                e = self.t[self.i + 1 : self.i + 2]
                if e not in ESCAPES or e == "":
                    self.fail("invalid escape")
                out.append(ESCAPES[e])
                self.i += 2
            else:
                out.append(c)
                self.i += 1

    def array(self):
        start = self.i
        self.i += 1
        items = []
        while True:
            self.skip_all()
            if self.cur() == "":
                self.fail("unterminated array", start)
            if self.cur() == "]":
                self.i += 1
                return ("array", items)
            items.append(self.value())
            self.skip_all()
            if self.cur() == ",":
                self.i += 1
            elif self.cur() == "]":
                self.i += 1
                return ("array", items)
            elif self.cur() == "":
                self.fail("unterminated array", start)
            else:
                self.fail("expected ',' or ']'")


def digit_run(s, i, underscores):
    j = i
    while j < len(s) and ("0" <= s[j] <= "9" or (underscores and s[j] == "_" and j > i)):
        j += 1
    run = s[i:j]
    if run.endswith("_") or "__" in run or not run or run[0] == "_":
        return None
    return j


def number(tok):
    s = tok
    i = 1 if s[:1] in ("+", "-") else 0
    j = digit_run(s, i, True)
    if j is None:
        return None
    digits = s[i:j].replace("_", "")
    if len(digits) > 1 and digits[0] == "0":
        return None
    kind = "int"
    if j < len(s) and s[j] == ".":
        k = digit_run(s, j + 1, False)
        if k is None:
            return None
        j, kind = k, "float"
    if j < len(s) and s[j] in "eE":
        k = j + 1
        if k < len(s) and s[k] in "+-":
            k += 1
        k = digit_run(s, k, False)
        if k is None:
            return None
        j, kind = k, "float"
    if j != len(s):
        return None
    text = s.replace("_", "")
    if text[:1] == "+":
        text = text[1:]
    return (kind, text)


def show(v):
    k = v[0]
    if k == "str":
        out = v[1].replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t").replace("\r", "\\r")
        return '"' + out + '"'
    if k == "array":
        return "[" + ", ".join(show(x) for x in v[1]) + "]"
    return v[1]


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    with open(sys.argv[1], encoding="utf-8", newline="") as f:
        text = f.read()
    p = Parser(text)
    try:
        p.parse()
    except ConfigError as e:
        print("error: line %d: %s" % (e.line, e.msg))
        return
    if len(sys.argv) >= 4 and sys.argv[2] == "GET":
        for key in sys.argv[3:]:
            if key in p.values:
                print(show(p.values[key]))
            elif key in p.tables:
                for k in sorted(p.values):
                    if k.startswith(key + "."):
                        print("%s = %s %s" % (k, p.values[k][0], show(p.values[k])))
            else:
                print("error: no such key '%s'" % key)
        return
    for k in sorted(p.values):
        print("%s = %s %s" % (k, p.values[k][0], show(p.values[k])))


main()
