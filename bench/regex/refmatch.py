"""A reference matcher for the syntax of `std.regex`, and the generator of random patterns that the cross-check uses.

Test-only and small on purpose: a recursive-descent parser of the documented syntax and a backtracking matcher with continuations, the
semantics of Perl and Python (leftmost-first: the first alternative that leads to a match wins, greedy and lazy quantifiers, an
iteration that matched the empty text ends the loop). Text is a Python `str`; the offsets it returns are characters, `to_bytes`
turns them into the UTF-8 byte offsets `std.regex` reports.

The syntax (see the head of `compiler/std/regex.sq`): literals, `.` (any character but a line feed), classes `[a-z_]` `[^0-9]` with
the escapes `\\d \\w \\s` inside, `\\d \\w \\s \\D \\W \\S` outside, anchors `^ $` (start and end of the TEXT, never of a line), `\\b \\B`
(ASCII words), groups `( )` and `(?: )`, `|`, quantifiers `* + ? {n} {n,} {n,m} {,m}` with a lazy `?`. A `{` that does not open a count
is a literal. `\\n \\t \\r \\f \\v \\0 \\xHH`; any other escaped letter or digit is an error, any other escaped character is itself.
"""
import random
import re
import unicodedata


class PatternError(Exception):
    pass


class TooHard(Exception):
    """The backtracker took more steps than its budget (a pattern that is exponential for it): the case is skipped, not judged."""


WORD = [(48, 57), (65, 90), (95, 95), (97, 122)]
SPACE = [(9, 13), (32, 32)]
DIGIT = [(48, 57)]
NAMED = {"d": DIGIT, "w": WORD, "s": SPACE}
POSIX = {
    "alpha": [(65, 90), (97, 122)], "digit": [(48, 57)], "alnum": [(48, 57), (65, 90), (97, 122)], "upper": [(65, 90)], "lower": [(97, 122)],
    "space": [(9, 13), (32, 32)], "blank": [(9, 9), (32, 32)], "punct": [(33, 47), (58, 64), (91, 96), (123, 126)], "word": WORD,
    "xdigit": [(48, 57), (65, 70), (97, 102)], "cntrl": [(0, 31), (127, 127)], "graph": [(33, 126)], "print": [(32, 126)], "ascii": [(0, 127)],
}


class Unsupported(Exception):
    """A node Python's `re` cannot say the same way: the second opinion is skipped for the pattern."""


class SkipScript(Exception):
    """A script property (`\\p{Greek}`): Python has no table of scripts, so the reference cannot judge it."""


_CATS = {}


def category_ranges(name):
    """The code points whose general category is `name` (two letters, or one for the group), as sorted ranges; [] for a name that is none."""
    if name in _CATS:
        return _CATS[name]
    out = []
    start = None
    for c in range(0x110000):
        cat = unicodedata.category(chr(c))
        hit = cat == name if len(name) == 2 else cat[0] == name
        if hit and start is None:
            start = c
        elif not hit and start is not None:
            out.append((start, c - 1))
            start = None
    if start is not None:
        out.append((start, 0x10FFFF))
    _CATS[name] = out
    return out


def merged(negated, ranges):
    out = []
    for lo, hi in sorted(ranges):
        hi = min(hi, 0x10FFFF)
        if lo > hi:
            continue
        if out and lo <= out[-1][1] + 1:
            if hi > out[-1][1]:
                out[-1] = (out[-1][0], hi)
        else:
            out.append((lo, hi))
    if not negated:
        return out
    res = []
    nxt = 0
    for lo, hi in out:
        if lo > nxt:
            res.append((nxt, lo - 1))
        nxt = hi + 1
    if nxt <= 0x10FFFF:
        res.append((nxt, 0x10FFFF))
    return res


def cases(c):
    """The other cases of a character as std.regex lists them: simple upper, lower and folded forms, the Kelvin sign and the long s."""
    out = [c]
    ch = chr(c)

    def one(t):
        return ord(t) if len(t) == 1 else c

    if 65 <= c <= 90:
        out.append(c + 32)
    elif 97 <= c <= 122:
        out.append(c - 32)
    elif c >= 128:
        fo = one(ch.casefold())
        for v in (one(ch.lower()), one(ch.upper()), fo, one(chr(fo).upper()), one(chr(fo).lower())):
            if v not in out:
                out.append(v)
    if c in (75, 107):
        out.append(8490)
    if c in (83, 115):
        out.append(383)
    if c == 8490:
        out += [75, 107]
    if c == 383:
        out += [83, 115]
    return out


def close_case(ranges):
    out = list(ranges)
    for lo, hi in ranges:
        if hi - lo <= 2000:
            for c in range(lo, hi + 1):
                for v in cases(c):
                    if v != c:
                        out.append((v, v))
        else:
            a, b = max(lo, 65), min(hi, 90)
            if a <= b:
                out.append((a + 32, b + 32))
            a, b = max(lo, 97), min(hi, 122)
            if a <= b:
                out.append((a - 32, b - 32))
    return out


def uranges(e):
    """`\\d \\w \\s` in the Unicode sense: decimal digits; letters, marks, decimal digits, letter numbers and connectors; White_Space."""
    if e == "d":
        return category_ranges("Nd")
    if e == "w":
        return merged(False, category_ranges("L") + category_ranges("M") + category_ranges("Nd") + category_ranges("Nl") + category_ranges("Pc"))
    return [(9, 13), (32, 32), (133, 133), (160, 160), (5760, 5760), (8192, 8202), (8232, 8233), (8239, 8239), (8287, 8287), (12288, 12288)]


class Parser:
    def __init__(self, text):
        self.s = [ord(c) for c in text]
        self.pos = 0
        self.groups = 1
        self.fi = self.fm = self.fs = self.fu = False
        self.names = []

    def peek(self):
        return self.s[self.pos] if self.pos < len(self.s) else -1

    def parse(self):
        node = self.alt()
        if self.pos < len(self.s):
            raise PatternError("unmatched )")
        return node

    def alt(self):
        items = [self.seq()]
        while self.peek() == 124:
            self.pos += 1
            items.append(self.seq())
        return items[0] if len(items) == 1 else ("alt", items)

    def seq(self):
        items = []
        while self.peek() >= 0 and self.peek() not in (124, 41):
            items.append(self.repeat())
        return ("seq", items)

    def repeat(self):
        node = self.atom()
        c = self.peek()
        lo, hi = 0, -1
        if c == 42:
            self.pos += 1
        elif c == 43:
            lo = 1
            self.pos += 1
        elif c == 63:
            hi = 1
            self.pos += 1
        elif c == 123:
            counts = self.counts()
            if counts is None:
                return node
            lo, hi = counts
        else:
            return node
        if (hi >= 0 and hi < lo) or lo > 1000 or hi > 1000:
            raise PatternError("bad repetition count")
        greedy = True
        if self.peek() == 63:
            greedy = False
            self.pos += 1
        # a quantifier after a quantifier (`a*+`, `a**`, `a{2}{3}`) is refused
        d = self.peek()
        if d in (42, 43, 63):
            raise PatternError("a quantifier after a quantifier")
        if d == 123:
            at = self.pos
            again = self.counts()
            self.pos = at
            if again is not None:
                raise PatternError("a quantifier after a quantifier")
        return ("rep", node, lo, hi, greedy)

    def number(self):
        n = -1
        while 48 <= self.peek() <= 57:
            n = max(n, 0) * 10 + self.peek() - 48
            self.pos += 1
        return n

    def counts(self):
        start = self.pos
        self.pos += 1
        a = self.number()
        b = a
        if self.peek() == 44:
            self.pos += 1
            b = self.number()
            if a < 0 <= b:
                a = 0
        if a < 0 or self.peek() != 125:
            self.pos = start
            return None
        self.pos += 1
        return a, b

    def atom(self):
        c = self.peek()
        self.pos += 1
        if c == 40:
            idx = None
            saved = (self.fi, self.fm, self.fs, self.fu)
            if self.peek() == 63:
                n1 = self.s[self.pos + 1] if self.pos + 1 < len(self.s) else -1
                n2 = self.s[self.pos + 2] if self.pos + 2 < len(self.s) else -1
                if n1 == 58:
                    self.pos += 2
                elif n1 == 80 and n2 == 60:
                    self.pos += 3
                    idx = self.group_name()
                elif n1 == 60 and n2 not in (61, 33):
                    self.pos += 2
                    idx = self.group_name()
                elif n1 == 60:
                    raise PatternError("look-behind")
                elif n1 in (61, 33):
                    raise PatternError("look-ahead")
                else:
                    self.pos += 1
                    on = True
                    seen = False
                    while True:
                        f = self.peek()
                        self.pos += 1
                        if f == 45 and on:
                            on = False
                        elif f == 105:
                            self.fi, seen = on, True
                        elif f == 109:
                            self.fm, seen = on, True
                        elif f == 115:
                            self.fs, seen = on, True
                        elif f == 117:
                            self.fu, seen = on, True
                        elif f == 41 and seen:
                            return ("seq", [])
                        elif f == 58 and seen:
                            break
                        else:
                            raise PatternError("unsupported group syntax")
            else:
                idx = self.groups
                self.groups += 1
            inner = self.alt()
            if self.peek() != 41:
                raise PatternError("missing )")
            self.pos += 1
            self.fi, self.fm, self.fs, self.fu = saved
            return ("grp", idx, inner)
        if c == 91:
            return self.cls()
        if c == 46:
            return ("cls", True, []) if self.fs else ("any",)
        if c == 94:
            return ("lbol",) if self.fm else ("bol",)
        if c == 36:
            return ("leol",) if self.fm else ("eol",)
        if c in (42, 43, 63):
            raise PatternError("nothing to repeat")
        if c == 92:
            e = self.peek()
            self.pos += 1
            if e in (98, 66):
                return ("uwb" if self.fu else "wb", e == 98)
            if e == 65:
                return ("bol",)
            if e == 122:
                return ("eol",)
            if e in (112, 80):
                # under (?i) the set is closed over case first, then negated by \P (as inside brackets)
                found = self.prop()
                return ("cls", e == 80, close_case(found) if self.fi else found)
            if e >= 0 and chr(e) in "dws":
                return ("cls", False, self.named_ranges(chr(e)))
            if e >= 0 and chr(e) in "DWS":
                return ("cls", True, self.named_ranges(chr(e).lower()))
            return self.lit(self.escaped(e))
        return self.lit(c)

    def named_ranges(self, e):
        return uranges(e) if self.fu else NAMED[e]

    def lit(self, c):
        if self.fi:
            vs = cases(c)
            if len(vs) > 1:
                return ("cls", False, [(v, v) for v in vs])
        return ("lit", c)

    def group_name(self):
        name = ""
        while True:
            c = self.peek()
            self.pos += 1
            if c == 62 and len(name) > 0:
                break
            word = 97 <= c <= 122 or 65 <= c <= 90 or c == 95 or (48 <= c <= 57 and len(name) > 0)
            if not word:
                raise PatternError("a group name is letters, digits and _")
            name += chr(c)
        if name in [n for n, _ in self.names]:
            raise PatternError("group name used twice")
        k = self.groups
        self.groups += 1
        self.names.append((name, k))
        return k

    def prop(self):
        name = ""
        if self.peek() == 123:
            self.pos += 1
            while True:
                c = self.peek()
                self.pos += 1
                if c < 0:
                    raise PatternError("\\p{ is not closed")
                if c == 125:
                    break
                name += chr(c)
        else:
            c = self.peek()
            self.pos += 1
            if c < 0:
                raise PatternError("\\p needs a property")
            name = chr(c)
        key = name
        script = False
        for pre in ("Script=", "script=", "sc=", "Script_Extensions=", "scx="):
            if name.startswith(pre):
                key, script = name[len(pre):], True
        for pre in ("General_Category=", "gc="):
            if name.startswith(pre):
                key = name[len(pre):]
        if len(key) > 2 or script:
            raise SkipScript(name)
        found = category_ranges(key)
        if not found:
            raise PatternError("unknown Unicode property")
        return found

    def escaped(self, e):
        if e < 0:
            raise PatternError("backslash at the end")
        table = {110: 10, 116: 9, 114: 13, 102: 12, 118: 11, 48: 0}
        if e in table:
            return table[e]
        if e == 120:
            v = 0
            for _ in range(2):
                h = self.peek()
                d = -1
                if 48 <= h <= 57:
                    d = h - 48
                elif 97 <= h <= 102:
                    d = h - 87
                elif 65 <= h <= 70:
                    d = h - 55
                if d < 0:
                    raise PatternError("two hex digits after \\x")
                v = v * 16 + d
                self.pos += 1
            return v
        if 48 <= e <= 57 or 65 <= e <= 90 or 97 <= e <= 122:
            raise PatternError("unknown escape")
        return e

    def cls(self):
        negated = False
        if self.peek() == 94:
            negated = True
            self.pos += 1
        ranges = []
        post = []  # properties: closed over case (when (?i)) and complemented by \P before they join, and not closed again
        first = True
        while True:
            c = self.peek()
            if c < 0:
                raise PatternError("missing ]")
            self.pos += 1
            if c == 93 and not first:
                break
            first = False
            if c == 91 and self.peek() == 58:
                j = self.pos + 1
                while j < len(self.s) and (97 <= self.s[j] <= 122 or self.s[j] == 94):
                    j += 1
                if j + 1 < len(self.s) and self.s[j] == 58 and self.s[j + 1] == 93 and j > self.pos + 1:
                    name = "".join(chr(x) for x in self.s[self.pos + 1:j])
                    if name not in POSIX:
                        raise PatternError("unknown POSIX class")
                    ranges.extend(POSIX[name])
                    self.pos = j + 2
                    continue
            lo = c
            if c == 92:
                e = self.peek()
                self.pos += 1
                if e in (112, 80):
                    found = self.prop()
                    if self.fi:
                        found = close_case(found)
                    post.extend(merged(True, found) if e == 80 else found)
                    continue
                if e >= 0 and chr(e) in "dws":
                    ranges.extend(self.named_ranges(chr(e)))
                    continue
                if e >= 0 and chr(e) in "DWS":
                    raise PatternError("\\D \\W \\S inside []")
                lo = self.escaped(e)
            hi = lo
            if self.peek() == 45 and self.pos + 1 < len(self.s) and self.s[self.pos + 1] != 93:
                self.pos += 1
                hi = self.peek()
                self.pos += 1
                if hi == 92:
                    e2 = self.peek()
                    self.pos += 1
                    hi = self.escaped(e2)
                if hi < lo:
                    raise PatternError("range out of order")
            ranges.append((lo, hi))
        if self.fi:
            ranges = close_case(ranges)
        return ("cls", negated, ranges + post)


def is_uword(ch):
    cat = unicodedata.category(ch)
    return ch == "_" or cat[0] in "LM" or cat in ("Nd", "Nl", "Pc")


def is_word(ch):
    return ch is not None and (ch.isascii() and (ch.isalnum() or ch == "_"))


class Matcher:
    """`find(text, start)`: the leftmost-first match that begins at `start` or later, as (begin, end, caps) in characters, or None."""

    def __init__(self, pattern):
        p = Parser(pattern)
        self.tree = p.parse()
        self.ngroups = p.groups
        self.steps = 0
        self.budget = 300000

    def find(self, text, start):
        n = len(text)
        for s in range(start, n + 1):
            caps0 = (-1,) * (2 * self.ngroups)
            r = self.m(self.tree, text, s, caps0, lambda pos, caps: (pos, caps))
            if r is not None:
                return (s, r[0], r[1])
        return None

    def m(self, node, t, pos, caps, k):
        self.steps += 1
        if self.steps > self.budget:
            raise TooHard()
        kind = node[0]
        if kind == "lit":
            return k(pos + 1, caps) if pos < len(t) and ord(t[pos]) == node[1] else None
        if kind == "any":
            return k(pos + 1, caps) if pos < len(t) and t[pos] != "\n" else None
        if kind == "cls":
            if pos >= len(t):
                return None
            c = ord(t[pos])
            hit = any(lo <= c <= hi for lo, hi in node[2])
            return k(pos + 1, caps) if hit != node[1] else None
        if kind == "seq":
            return self.seq(node[1], 0, t, pos, caps, k)
        if kind == "alt":
            for b in node[1]:
                r = self.m(b, t, pos, caps, k)
                if r is not None:
                    return r
            return None
        if kind == "grp":
            idx = node[1]
            if idx is None:
                return self.m(node[2], t, pos, caps, k)

            def close(p2, c2):
                c3 = list(c2)
                c3[2 * idx] = pos
                c3[2 * idx + 1] = p2
                return k(p2, tuple(c3))

            return self.m(node[2], t, pos, caps, close)
        if kind == "bol":
            return k(pos, caps) if pos == 0 else None
        if kind == "eol":
            return k(pos, caps) if pos == len(t) else None
        if kind == "lbol":
            return k(pos, caps) if pos == 0 or t[pos - 1] == "\n" else None
        if kind == "leol":
            return k(pos, caps) if pos == len(t) or t[pos] == "\n" else None
        if kind == "uwb":
            before = is_uword(t[pos - 1]) if pos > 0 else False
            after = is_uword(t[pos]) if pos < len(t) else False
            return k(pos, caps) if (before != after) == node[1] else None
        if kind == "wb":
            before = is_word(t[pos - 1]) if pos > 0 else False
            after = is_word(t[pos]) if pos < len(t) else False
            return k(pos, caps) if (before != after) == node[1] else None
        if kind == "rep":
            return self.rep(node, t, pos, caps, k, 0)
        raise AssertionError(kind)

    def seq(self, items, i, t, pos, caps, k):
        if i == len(items):
            return k(pos, caps)
        return self.m(items[i], t, pos, caps, lambda p2, c2: self.seq(items, i + 1, t, p2, c2, k))

    def rep(self, node, t, pos, caps, k, count):
        _, body, lo, hi, greedy = node

        def more():
            if hi >= 0 and count >= hi:
                return None

            def after(p2, c2):
                # An iteration that matched the empty text ends the loop (once the minimum is reached) and the rest of the pattern goes on.
                if p2 == pos and count + 1 >= lo:
                    return k(p2, c2)
                return self.rep(node, t, p2, c2, k, count + 1)

            return self.m(body, t, pos, caps, after)

        if count < lo:
            return more()
        if greedy:
            r = more()
            return r if r is not None else k(pos, caps)
        r = k(pos, caps)
        return r if r is not None else more()


def nullable(node):
    """Whether the tree can match the empty text (assertions count as empty)."""
    kind = node[0]
    if kind in ("lit", "any", "cls"):
        return False
    if kind in ("bol", "eol", "wb", "lbol", "leol", "uwb"):
        return True
    if kind == "seq":
        return all(nullable(x) for x in node[1])
    if kind == "alt":
        return any(nullable(x) for x in node[1])
    if kind == "grp":
        return nullable(node[2])
    if kind == "rep":
        return node[2] == 0 or nullable(node[1])
    raise AssertionError(kind)


def has_nullable_loop(node):
    """A quantifier (other than `?`, `{0}`, `{n}` with n < 2 and `{0,1}`) whose body can match the empty text: what engines disagree on among themselves."""
    kind = node[0]
    if kind in ("seq", "alt"):
        return any(has_nullable_loop(x) for x in node[1])
    if kind == "grp":
        return has_nullable_loop(node[2])
    if kind == "rep":
        if nullable(node[1]) and node[3] != 1 and node[3] != 0:
            return True
        return has_nullable_loop(node[1])
    return False


def to_bytes(text):
    """Character index -> UTF-8 byte offset, for every index 0..len."""
    out = [0]
    for ch in text:
        out.append(out[-1] + len(ch.encode("utf-8")))
    return out


def find_all(matcher, text):
    """Every match as std.regex reports them: a tuple (byte start, byte end, [group texts]); after an empty match the search goes on one character later."""
    matcher.steps = 0
    offs = to_bytes(text)
    out = []
    pos = 0
    while pos <= len(text):
        r = matcher.find(text, pos)
        if r is None:
            break
        b, e, caps = r
        groups = []
        for g in range(1, matcher.ngroups):
            s, t = caps[2 * g], caps[2 * g + 1]
            groups.append("" if s < 0 else text[s:t])
        out.append((offs[b], offs[e], groups))
        pos = e if e > b else e + 1
    return out


def python_regex(node):
    """The same tree as a Python `re` pattern (compiled with re.ASCII), the independent second opinion on the reference itself."""
    kind = node[0]
    if kind == "lit":
        return re.escape(chr(node[1]))
    if kind == "any":
        return "[^\\n]"
    if kind == "cls":
        body = "".join(re.escape(chr(lo)) if lo == hi else re.escape(chr(lo)) + "-" + re.escape(chr(hi)) for lo, hi in node[2])
        if not body:
            return "[^\\x00-\\U0010ffff]" if not node[1] else "[\\x00-\\U0010ffff]"
        return "[" + ("^" if node[1] else "") + body + "]"
    if kind == "seq":
        return "".join(python_regex(x) for x in node[1])
    if kind == "alt":
        return "(?:" + "|".join(python_regex(x) for x in node[1]) + ")"
    if kind == "grp":
        return ("(" if node[1] is not None else "(?:") + python_regex(node[2]) + ")"
    if kind == "bol":
        return "\\A"
    if kind == "eol":
        return "\\Z"
    if kind == "wb":
        return "\\b" if node[1] else "\\B"
    if kind == "lbol":
        return "(?m:^)"
    if kind == "leol":
        return "(?m:$)"
    if kind == "uwb":
        raise Unsupported("a Unicode word edge: Python's definition of a word differs")
    if kind == "rep":
        _, body, lo, hi, greedy = node
        q = "{%d,%s}" % (lo, "" if hi < 0 else hi)
        return "(?:" + python_regex(body) + ")" + q + ("" if greedy else "?")
    raise AssertionError(kind)


def python_find_all(tree, ngroups, text):
    """find_all by Python's `re` with the iteration policy of std.regex (an empty match moves on one character)."""
    rx = re.compile(python_regex(tree), re.ASCII)
    offs = to_bytes(text)
    out = []
    pos = 0
    while pos <= len(text):
        m = rx.search(text, pos)
        if m is None:
            break
        b, e = m.span()
        out.append((offs[b], offs[e], [m.group(g) or "" for g in range(1, ngroups)]))
        pos = e if e > b else e + 1
    return out


# ---- the generator ----

ATOMS = list("aaabbbc 1_AB") + ["é", "世", "\n", "É"]
HAY = list("aaabbbc 1_AB\n") + ["é", "世", "\n", "é", "É", "٣"]
CLASSES = ["[ab]", "[^a]", "[a-c]", "[^a-c]", "[\\d_]", "[é世]", "[a-é]", "[^\\s]", "[\\w ]", "[b-]", "[]a]", "[^]a]", "[\\n ]", "[a-cA]", "[\\p{L}]", "[^\\p{Lu}]", "[\\pN_]", "[[:alpha:]1]", "[A-C]"]
ESCAPES = ["\\d", "\\w", "\\s", "\\D", "\\W", "\\S", "\\.", "\\n", "\\x61", "\\*", "\\(", "\\[", "\\\\", "\\p{L}", "\\p{Lu}", "\\P{L}", "\\pN", "\\p{Nd}"]


# property escapes, bare and in brackets, for the case flag to meet (`(?i)\p{Lu}` closes the set over case, `\P` complements the closed set)
PROPS = ["\\p{Lu}", "\\p{Ll}", "\\P{Lu}", "\\P{Ll}", "\\p{L}", "\\P{L}", "\\pN", "\\PN", "\\p{Nd}", "[\\p{Lu}]", "[\\p{Ll}x]", "[\\P{Lu}]", "[\\P{Ll}b]", "[^\\p{Lu}]", "[^\\P{Ll}]", "[\\p{Lu}\\d]", "[\\P{Lu}\\d_]", "[\\p{Ll}\\P{Lu}]"]


def gen_atom(rng, depth):
    if rng.random() < 0.10:
        return rng.choice(PROPS)
    r = rng.random()
    if r < 0.34:
        c = rng.choice(ATOMS)
        return c if c != "\n" else "\\n"
    if r < 0.46:
        return "."
    if r < 0.58:
        return rng.choice(CLASSES)
    if r < 0.68:
        return rng.choice(ESCAPES)
    if r < 0.74:
        return rng.choice(["^", "$", "\\b", "\\B", "\\A", "\\z"])
    if depth > 0:
        inner = gen_alt(rng, depth - 1)
        r2 = rng.random()
        if r2 < 0.55:
            return "(" + inner + ")"
        if r2 < 0.65:
            NAMES[0] += 1
            return "(?P<g%d>" % NAMES[0] + inner + ")"
        if r2 < 0.8:
            return rng.choice(["(?i:", "(?s:", "(?m:", "(?u:", "(?-i:", "(?-s:"]) + inner + ")"
        return "(?:" + inner + ")"
    return rng.choice(ATOMS) if ATOMS else "a"


def gen_quant(rng):
    r = rng.random()
    q = ["*", "+", "?", "{2}", "{1,2}", "{2,}", "{,2}", "{0,1}", "{3,4}", "{0}"][int(r * 10) % 10] if r < 0.9 else rng.choice(["*", "+", "?"])
    if rng.random() < 0.3:
        q += "?"
    return q


def gen_seq(rng, depth):
    parts = []
    for _ in range(rng.choice([0, 1, 1, 2, 2, 3, 3, 4])):
        a = gen_atom(rng, depth)
        if a in ("^", "$", "\\b", "\\B", "\\A", "\\z"):
            parts.append(a)
            continue
        if rng.random() < 0.45:
            if len(a) > 1 and a[0] != "\\" and a[0] != "[" and a[0] != "(":
                a = "(?:" + a + ")"
            a += gen_quant(rng)
        parts.append(a)
    return "".join(parts)


def gen_alt(rng, depth):
    n = rng.choice([1, 1, 1, 2, 2, 3])
    return "|".join(gen_seq(rng, depth) for _ in range(n))


NAMES = [0]


def gen_pattern(rng, depth=3):
    NAMES[0] = 0
    flags = ""
    if rng.random() < 0.3:
        flags = rng.choice(["(?i)", "(?i)", "(?i)", "(?m)", "(?s)", "(?u)", "(?im)", "(?is)", "(?iu)", "(?mu)"])
    return flags + gen_alt(rng, depth)


def gen_haystack(rng):
    return "".join(rng.choice(HAY) for _ in range(rng.choice([0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 16])))


def gen_case(rng):
    return gen_pattern(rng), gen_haystack(rng)
