import os, re, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

CORPUS = [
    "the quick brown fox jumps over the lazy dog",
    "Hello, World!",
    "2024-03-15 ERROR disk full on /dev/sda1",
    "2024-03-16 INFO backup finished in 42s",
    "foo.bar@example.com",
    "aaaaaaaaaaaaaaaaaaab",
    "abcabcabc",
    "a1b22c333d4444",
    "  indented line with trailing spaces   ",
    "",
    "x",
    "naïve café 日本語 text",
    "ab",
    "abab",
    "aabb",
    "banana",
    "mississippi",
    "[brackets] and (parens) {braces}",
    "a+b=c*d?",
    "tab\there",
    "UPPER lower MiXeD",
    "192.168.0.1 10.0.0.255 3.14",
    "end.",
    "racecar level noon",
    "zzzz",
]

NORMAL = [
    "fox", "^the", "dog$", "^$", "^.$", "a.c", "ab*c", "ab+c", "ab?c", "x*", "[0-9]+", "\\d+-\\d+-\\d+",
    "\\w+@\\w+\\.com", "[^a-z ]", "^[A-Z]", "\\s+$", "^\\s+", "(ab)+", "(ab|ba)+c?", "cat|dog|fox",
    "a|ab|abc", "(a|aa)+$", "(a*)*b", "^(a+)+$", "\\.", "[.]", "\\(", "[\\]\\[]", "[]]", "[a-c-]",
    "\\w\\w\\w\\w\\w\\w\\w\\w+", "^.*o", "a.*c", "a.*?c", "^.*?o", ".+?z", "é", "日.語", "n.ïve",
    "[^x]+z", "\\S+\\s\\S+$", "\\D\\d\\D", "[\\d.]+", "(s|ss)i", "a+?b", "(|a)b", "^(a|b|ab)*$", "[a-z]+\\s[A-Z]+",
    "", "|x", "()", "e(nd|x)?\\.",
]

ONLY = [
    "[0-9]+", "\\w+", "a*", "b+?", "(an)+", "i.", "[A-Z][a-z]+", "\\d+\\.\\d+", "ss?", "(a|ab)(c|bcd)?", ".", "\\s+", "t.?", "s*?i", "[^ ]+@[^ ]+", "(ab|a)(bc|c)?",
]

ERRORS = [
    ("(a", "unmatched '('"), ("a)", "unmatched ')'"), ("*a", "nothing to repeat"), ("a**", "nothing to repeat"),
    ("a|*", "nothing to repeat"), ("[a", "unterminated class"), ("[z-a]", "bad range"), ("a\\", "trailing backslash"),
    ("(*a)", "nothing to repeat"), ("^*", "nothing to repeat"), ("a+*", "nothing to repeat"), ("(?:a)", "nothing to repeat"),
    ("a+??", "nothing to repeat"), ("[]", "unterminated class"), ("ab(cd", "unmatched '('"), ("x)y(", "unmatched ')'"),
]


def expected(lines, patterns, only):
    out = []
    for p in patterns:
        out.append("== " + p)
        rx = re.compile(p, re.ASCII)
        for no, line in enumerate(lines, 1):
            if not only:
                if rx.search(line):
                    out.append("%d:%s" % (no, line))
                continue
            pos = 0
            while pos <= len(line):
                m = rx.search(line, pos)
                if m is None:
                    break
                if m.end() == m.start():
                    pos = m.start() + 1
                else:
                    out.append("%d:%s" % (no, m.group()))
                    pos = m.end()
    return "\n".join(out)


def grep(text, patterns, only=False):
    with Workdir() as w:
        p = w.p("in.txt")
        open(p, "w", encoding="utf-8", newline="").write(text)
        return run_ok((["-o"] if only else []) + [p] + patterns)


TEXT = "\n".join(CORPUS) + "\n"


@test("matching lines for many patterns")
def t1():
    check_eq(grep(TEXT, NORMAL), expected(CORPUS, NORMAL, False))


@test("-o prints the non-empty matches, scanning on after each")
def t2():
    check_eq(grep(TEXT, ONLY, True), expected(CORPUS, ONLY, True))


@test("pattern errors")
def t3():
    want = "\n".join("== %s\nerror: invalid pattern: %s" % (p, m) for p, m in ERRORS)
    check_eq(grep(TEXT, [p for p, _ in ERRORS]), want)


@test("CRLF input and a last line without a newline")
def t4():
    lines = ["one 1", "two 22", "three 333"]
    text = "\r\n".join(lines)
    check_eq(grep(text, ["\\d+$", "^t"]), expected(lines, ["\\d+$", "^t"], False))
    check_eq(grep(text + "\r\n", ["\\d+"], True), expected(lines, ["\\d+"], True))


@test("long lines and patterns that make a naive engine explode")
def t5():
    lines = ["a" * 2000 + "b", ("ab" * 500) + "c", "x" * 300 + "y" * 300, "a" * 30 + "b", "x" * 28 + "z"]
    answers = {
        ".*b$": [1, 4],
        "(a|b)*c": [2],
        "(a*)*c": [2],
        "^(a+)+$": [],
        "(a|aa)+c": [],
        "x*y*z": [5],
        "(x+x+)+y": [3],
        "^(.*)*z": [5],
        "(x+x+)+z": [5],
        "^(a|aa)+$": [],
    }
    pats = list(answers)
    want = []
    for p in pats:
        want.append("== " + p)
        want.extend("%d:%s" % (no, lines[no - 1]) for no in answers[p])
    check_eq(grep("\n".join(lines) + "\n", pats), "\n".join(want))


main("c05-regex-engine")
