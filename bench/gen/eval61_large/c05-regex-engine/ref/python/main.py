import sys

CHAR, ANY, CLASS, SPLIT, JMP, BOL, EOL, MATCH = range(8)

WORD = [(48, 57), (65, 90), (95, 95), (97, 122)]
DIGIT = [(48, 57)]
SPACE = [(9, 13), (32, 32)]
ESCAPE_CLASS = {"d": (DIGIT, False), "w": (WORD, False), "s": (SPACE, False), "D": (DIGIT, True), "W": (WORD, True), "S": (SPACE, True)}


class PatternError(Exception):
    pass


class Compiler:
    def __init__(self, pattern):
        self.p = pattern
        self.i = 0
        self.prog = []
        self.classes = []

    def compile(self):
        tree = self.alternation()
        if self.i < len(self.p):
            raise PatternError("unmatched ')'")
        self.emit(tree)
        self.prog.append([MATCH, 0, 0])
        return self.prog, self.classes

    def alternation(self):
        alts = [self.sequence()]
        while self.i < len(self.p) and self.p[self.i] == "|":
            self.i += 1
            alts.append(self.sequence())
        return ("alt", alts)

    def sequence(self):
        items = []
        while self.i < len(self.p) and self.p[self.i] not in "|)":
            items.append(self.piece())
        return ("seq", items)

    def peek_quantifier(self):
        return self.i < len(self.p) and self.p[self.i] in "*+?"

    def piece(self):
        c = self.p[self.i]
        if c in "*+?":
            raise PatternError("nothing to repeat")
        self.i += 1
        if c == "(":
            node = self.alternation()
            if self.i >= len(self.p) or self.p[self.i] != ")":
                raise PatternError("unmatched '('")
            self.i += 1
        elif c == ".":
            node = ("any",)
        elif c in "^$":
            if self.peek_quantifier():
                raise PatternError("nothing to repeat")
            return ("bol",) if c == "^" else ("eol",)
        elif c == "[":
            node = self.char_class()
        elif c == "\\":
            if self.i >= len(self.p):
                raise PatternError("trailing backslash")
            e = self.p[self.i]
            self.i += 1
            if e in ESCAPE_CLASS:
                ranges, neg = ESCAPE_CLASS[e]
                self.classes.append((neg, ranges))
                node = ("class", len(self.classes) - 1)
            else:
                node = ("char", ord(e))
        else:
            node = ("char", ord(c))
        if self.peek_quantifier():
            q = self.p[self.i]
            self.i += 1
            lazy = self.i < len(self.p) and self.p[self.i] == "?"
            if lazy:
                self.i += 1
            if self.peek_quantifier():
                raise PatternError("nothing to repeat")
            node = ("rep", node, q, lazy)
        return node

    def put(self, op, a=0, b=0):
        self.prog.append([op, a, b])
        return len(self.prog) - 1

    def emit(self, node):
        kind = node[0]
        if kind == "seq":
            for item in node[1]:
                self.emit(item)
        elif kind == "alt":
            alts = node[1]
            jumps = []
            for k, alt in enumerate(alts):
                if k < len(alts) - 1:
                    split = self.put(SPLIT)
                    self.prog[split][1] = split + 1
                    self.emit(alt)
                    jumps.append(self.put(JMP))
                    self.prog[split][2] = len(self.prog)
                else:
                    self.emit(alt)
            for j in jumps:
                self.prog[j][1] = len(self.prog)
        elif kind == "rep":
            _, body, q, lazy = node
            if q == "*":
                split = self.put(SPLIT)
                self.emit(body)
                self.put(JMP, split)
                self.order(split, split + 1, len(self.prog), lazy)
            elif q == "+":
                start = len(self.prog)
                self.emit(body)
                split = self.put(SPLIT)
                self.order(split, start, split + 1, lazy)
            else:
                split = self.put(SPLIT)
                self.emit(body)
                self.order(split, split + 1, len(self.prog), lazy)
        elif kind == "char":
            self.put(CHAR, node[1])
        elif kind == "any":
            self.put(ANY)
        elif kind == "class":
            self.put(CLASS, node[1])
        elif kind == "bol":
            self.put(BOL)
        else:
            self.put(EOL)

    def order(self, split, more, less, lazy):
        self.prog[split][1], self.prog[split][2] = (less, more) if lazy else (more, less)

    def char_class(self):
        neg = False
        if self.i < len(self.p) and self.p[self.i] == "^":
            neg = True
            self.i += 1
        ranges = []
        first = True
        while True:
            if self.i >= len(self.p):
                raise PatternError("unterminated class")
            c = self.p[self.i]
            if c == "]" and not first:
                self.i += 1
                break
            first = False
            self.i += 1
            if c == "\\":
                if self.i >= len(self.p):
                    raise PatternError("unterminated class")
                e = self.p[self.i]
                self.i += 1
                if e in "dws":
                    ranges.extend(ESCAPE_CLASS[e][0])
                    continue
                c = e
            lo = ord(c)
            if self.i + 1 < len(self.p) and self.p[self.i] == "-" and self.p[self.i + 1] != "]":
                hi_c = self.p[self.i + 1]
                self.i += 2
                if hi_c == "\\":
                    if self.i >= len(self.p):
                        raise PatternError("unterminated class")
                    hi_c = self.p[self.i]
                    self.i += 1
                if ord(hi_c) < lo:
                    raise PatternError("bad range")
                ranges.append((lo, ord(hi_c)))
            else:
                ranges.append((lo, lo))
        self.classes.append((neg, ranges))
        return ("class", len(self.classes) - 1)


def in_class(cls, c):
    neg, ranges = cls
    hit = any(lo <= c <= hi for lo, hi in ranges)
    return hit != neg


def match_at(prog, classes, s, start, seen):
    n = len(s)
    stack = [(0, start)]
    while stack:
        pc, i = stack.pop()
        while True:
            key = pc * (n + 1) + i
            if seen[key]:
                break
            seen[key] = True
            op, a, b = prog[pc]
            if op == MATCH:
                return i
            if op == CHAR:
                if i < n and s[i] == a:
                    pc, i = pc + 1, i + 1
                    continue
                break
            if op == ANY:
                if i < n:
                    pc, i = pc + 1, i + 1
                    continue
                break
            if op == CLASS:
                if i < n and in_class(classes[a], s[i]):
                    pc, i = pc + 1, i + 1
                    continue
                break
            if op == SPLIT:
                stack.append((b, i))
                pc = a
                continue
            if op == JMP:
                pc = a
                continue
            if op == BOL:
                if i == 0:
                    pc += 1
                    continue
                break
            if op == EOL:
                if i == n:
                    pc += 1
                    continue
                break
    return -1


def search(prog, classes, s, pos, seen):
    for start in range(pos, len(s) + 1):
        end = match_at(prog, classes, s, start, seen)
        if end >= 0:
            seen[:] = [False] * len(seen)
            return start, end
    return None


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    args = sys.argv[1:]
    only = False
    if args and args[0] == "-o":
        only = True
        args = args[1:]
    with open(args[0], encoding="utf-8", newline="") as f:
        lines = f.read().replace("\r\n", "\n").split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    for pattern in args[1:]:
        print("== " + pattern)
        try:
            prog, classes = Compiler(pattern).compile()
        except PatternError as e:
            print("error: invalid pattern: %s" % e)
            continue
        for no, line in enumerate(lines, 1):
            s = [ord(c) for c in line]
            seen = [False] * (len(prog) * (len(s) + 1))
            if not only:
                if search(prog, classes, s, 0, seen):
                    print("%d:%s" % (no, line))
                continue
            pos = 0
            while pos <= len(s):
                m = search(prog, classes, s, pos, seen)
                if m is None:
                    break
                a, b = m
                if b == a:
                    pos = a + 1
                else:
                    print("%d:%s" % (no, line[a:b]))
                    pos = b


main()
