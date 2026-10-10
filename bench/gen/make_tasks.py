"""Writes the generation benchmark tasks: tasks/<id>/task.md and cases.txt.

Expected outputs come from the reference implementations below, so a case
is never typed by hand. Run from this directory: python make_tasks.py
"""

import math
import os
import re
from collections import Counter

TASKS = []


def task(slug, text, cases):
    def wrap(ref):
        TASKS.append((slug, text, cases, ref))
        return ref
    return wrap


@task("sum", "Print the sum of the integer arguments (0 when there are none).",
      [[], ["5"], ["1", "2", "3"], ["-4", "10", "-6"], ["1000000000", "2000000000"]])
def _(a):
    return str(sum(int(x) for x in a))


@task("max", "Print the largest of the integer arguments. There is at least one.",
      [["7"], ["3", "9", "2"], ["-5", "-1", "-9"], ["4", "4"]])
def _(a):
    return str(max(int(x) for x in a))


@task("reverse-words", "Print the arguments in reverse order, separated by single spaces.",
      [["a"], ["one", "two", "three"], ["x", "y"], []])
def _(a):
    return " ".join(reversed(a))


@task("fizzbuzz", "For i from 1 to the argument n, print on one line, separated by spaces: "
      "`FizzBuzz` if i is divisible by 15, `Fizz` if by 3, `Buzz` if by 5, otherwise i.",
      [["1"], ["5"], ["15"], ["0"]])
def _(a):
    out = []
    for i in range(1, int(a[0]) + 1):
        out.append("FizzBuzz" if i % 15 == 0 else "Fizz" if i % 3 == 0 else "Buzz" if i % 5 == 0 else str(i))
    return " ".join(out)


@task("palindrome", "Print `true` if the argument reads the same backwards, else `false`.",
      [["level"], ["abc"], ["a"], ["abba"], ["héh"]])
def _(a):
    return str(a[0] == a[0][::-1]).lower()


@task("count-vowels", "Print how many of the characters of the argument are one of `a e i o u`.",
      [["hello"], ["xyz"], ["aeiouaeiou"], ["Programming"]])
def _(a):
    return str(sum(c in "aeiou" for c in a[0]))


@task("fibonacci", "Print the n-th Fibonacci number for the argument n, with F(0) = 0 and F(1) = 1.",
      [["0"], ["1"], ["2"], ["10"], ["50"], ["90"]])
def _(a):
    x, y = 0, 1
    for _ in range(int(a[0])):
        x, y = y, x + y
    return str(x)


@task("primes", "Print the primes less than or equal to the argument n, separated by spaces.",
      [["1"], ["2"], ["10"], ["30"]])
def _(a):
    n = int(a[0])
    return " ".join(str(p) for p in range(2, n + 1) if all(p % d for d in range(2, int(p ** 0.5) + 1)))


@task("gcd", "Print the greatest common divisor of the two integer arguments (non-negative result).",
      [["12", "18"], ["7", "5"], ["0", "9"], ["-24", "36"]])
def _(a):
    return str(math.gcd(int(a[0]), int(a[1])))


@task("word-frequency", "Count how often each argument occurs. Print `word:count` pairs sorted by word "
      "(byte order), separated by spaces.",
      [["b", "a", "b"], ["x"], ["the", "cat", "the", "hat", "the"]])
def _(a):
    return " ".join(f"{w}:{c}" for w, c in sorted(Counter(a).items()))


@task("caesar", "The first argument is a shift k from 0 to 25. Print the second argument with every "
      "lowercase ASCII letter moved k places forward in the alphabet, wrapping from `z` to `a`; "
      "other characters stay.",
      [["1", "abc"], ["13", "hello"], ["25", "a-z"], ["0", "same"]])
def _(a):
    k = int(a[0])
    return "".join(chr((ord(c) - 97 + k) % 26 + 97) if "a" <= c <= "z" else c for c in a[1])


@task("anagram", "Print `true` if the two arguments contain the same characters with the same counts, "
      "else `false`.",
      [["listen", "silent"], ["abc", "abd"], ["aab", "aba"], ["a", "aa"]])
def _(a):
    return str(sorted(a[0]) == sorted(a[1])).lower()


@task("roman", "Print the argument (1 to 3999) as a Roman numeral.",
      [["1"], ["4"], ["9"], ["14"], ["1994"], ["3999"]])
def _(a):
    n, out = int(a[0]), ""
    for v, s in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"),
                 (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")]:
        while n >= v:
            out += s
            n -= v
    return out


@task("binary", "Print the non-negative integer argument in base 2, without leading zeros (`0` for zero).",
      [["0"], ["1"], ["5"], ["255"], ["1024"]])
def _(a):
    return format(int(a[0]), "b")


@task("median", "Print the median of the integer arguments (at least one). For an even count, print "
      "the lower of the two middle values.",
      [["5"], ["3", "1", "2"], ["4", "1", "3", "2"], ["10", "-10"]])
def _(a):
    xs = sorted(int(x) for x in a)
    return str(xs[(len(xs) - 1) // 2])


@task("run-length", "Print the run-length encoding of the argument: each run of a repeated character "
      "as the character followed by the run length, e.g. `aaab` -> `a3b1`.",
      [["aaab"], ["a"], ["abc"], ["zzzzzzzzzzzz"]])
def _(a):
    return "".join(f"{c}{len(m.group(0))}" for m in re.finditer(r"(.)\1*", a[0]) for c in [m.group(1)])


@task("brackets", "The argument consists of `()[]{}`. Print `true` if every bracket is closed by the "
      "matching bracket in the right order, else `false`.",
      [["()"], ["([]{})"], ["(]"], ["(("], ["{[()]}()"], [")("]])
def _(a):
    stack, pairs = [], {")": "(", "]": "[", "}": "{"}
    for c in a[0]:
        if c in "([{":
            stack.append(c)
        elif not stack or stack.pop() != pairs[c]:
            return "false"
    return str(not stack).lower()


@task("second-largest", "Print the second largest distinct value among the integer arguments, or "
      "`none` if there is no such value.",
      [["1", "2", "3"], ["5", "5"], ["7"], ["4", "9", "9", "-2"]])
def _(a):
    xs = sorted(set(int(x) for x in a))
    return str(xs[-2]) if len(xs) >= 2 else "none"


@task("digital-root", "Repeatedly replace the non-negative integer argument by the sum of its decimal "
      "digits until it has one digit; print it.",
      [["0"], ["7"], ["38"], ["999999999"]])
def _(a):
    n = int(a[0])
    while n >= 10:
        n = sum(int(d) for d in str(n))
    return str(n)


@task("dedupe", "Print the arguments without repetitions, keeping the first occurrence of each, "
      "separated by spaces.",
      [["a", "b", "a", "c", "b"], ["x"], ["1", "1", "1"], []])
def _(a):
    seen, out = set(), []
    for x in a:
        if x not in seen:
            seen.add(x)
            out.append(x)
    return " ".join(out)


@task("is-prime", "Print `true` if the integer argument is a prime number, else `false`.",
      [["1"], ["2"], ["17"], ["21"], ["7919"], ["0"]])
def _(a):
    n = int(a[0])
    return str(n >= 2 and all(n % d for d in range(2, int(n ** 0.5) + 1))).lower()


@task("factorial", "Print n! for the argument n (0 to 20).",
      [["0"], ["1"], ["5"], ["20"]])
def _(a):
    return str(math.factorial(int(a[0])))


@task("power", "Print a raised to the power b for integer arguments a and b (b is not negative).",
      [["2", "10"], ["3", "0"], ["-2", "3"], ["10", "18"]])
def _(a):
    return str(int(a[0]) ** int(a[1]))


@task("digit-sum", "Print the sum of the decimal digits of the non-negative integer argument.",
      [["0"], ["9"], ["12345"], ["1000000"]])
def _(a):
    return str(sum(int(d) for d in a[0]))


@task("reverse-string", "Print the argument with its characters in reverse order.",
      [["abc"], ["a"], ["héllo"], ["racecar"]])
def _(a):
    return a[0][::-1]


@task("capitalize", "Print the arguments separated by spaces, each with its first letter in upper case "
      "and the rest in lower case.",
      [["hello", "world"], ["sIQOD"], ["a", "bB", "CCC"]])
def _(a):
    return " ".join(w[:1].upper() + w[1:].lower() for w in a)


@task("count-words", "Print the number of arguments.",
      [[], ["one"], ["a", "b", "c", "d"]])
def _(a):
    return str(len(a))


@task("longest-word", "Print the longest argument; on a tie, the first of them. There is at least one.",
      [["a", "bbb", "cc"], ["same", "size"], ["x"]])
def _(a):
    best = a[0]
    for w in a:
        if len(w) > len(best):
            best = w
    return best


@task("average", "Print the sum of the integer arguments divided by their count, rounded toward "
      "zero. There is at least one argument.",
      [["1", "2", "3", "4"], ["7"], ["-7", "-2"], ["10", "11"]])
def _(a):
    s, n = sum(int(x) for x in a), len(a)
    return str(abs(s) // n * (1 if s >= 0 else -1))


@task("min-max", "Print the smallest and the largest of the integer arguments, separated by a space. "
      "There is at least one argument.",
      [["3", "1", "2"], ["5"], ["-1", "-9", "4"]])
def _(a):
    xs = [int(x) for x in a]
    return f"{min(xs)} {max(xs)}"


@task("sort-numbers", "Print the integer arguments in ascending order, separated by spaces.",
      [["3", "1", "2"], [], ["5", "-5", "0", "5"]])
def _(a):
    return " ".join(str(x) for x in sorted(int(x) for x in a))


@task("sort-descending", "Print the integer arguments in descending order, separated by spaces.",
      [["3", "1", "2"], ["1"], ["-1", "10", "4", "4"]])
def _(a):
    return " ".join(str(x) for x in sorted((int(x) for x in a), reverse=True))


@task("distinct-count", "Print how many distinct values there are among the arguments.",
      [["a", "b", "a"], [], ["x", "x", "x"], ["1", "2", "3"]])
def _(a):
    return str(len(set(a)))


@task("remove-vowels", "Print the argument without the characters `a e i o u`.",
      [["hello"], ["aeiou"], ["rhythm"], ["Siqod"]])
def _(a):
    return "".join(c for c in a[0] if c not in "aeiou")


@task("collatz", "Starting from the positive integer argument n, repeatedly replace n by n/2 if it is "
      "even or by 3n+1 if it is odd. Print how many steps it takes to reach 1.",
      [["1"], ["2"], ["6"], ["27"]])
def _(a):
    n, steps = int(a[0]), 0
    while n != 1:
        n = n // 2 if n % 2 == 0 else 3 * n + 1
        steps += 1
    return str(steps)


@task("pascal-row", "Print row n of Pascal's triangle for the argument n (row 0 is `1`), separated by "
      "spaces.",
      [["0"], ["1"], ["4"], ["10"]])
def _(a):
    n = int(a[0])
    return " ".join(str(math.comb(n, k)) for k in range(n + 1))


@task("leap-year", "Print `true` if the argument is a leap year in the Gregorian calendar, else "
      "`false`.",
      [["2000"], ["1900"], ["2024"], ["2023"]])
def _(a):
    y = int(a[0])
    return str(y % 4 == 0 and (y % 100 != 0 or y % 400 == 0)).lower()


@task("hamming", "The two arguments have the same length. Print the number of positions at which "
      "their characters differ.",
      [["karolin", "kathrin"], ["abc", "abc"], ["a", "b"]])
def _(a):
    return str(sum(x != y for x, y in zip(a[0], a[1])))


@task("acronym", "Print the first character of every argument, in upper case, with nothing between "
      "them.",
      [["portable", "network", "graphics"], ["as", "soon", "as", "possible"], ["x"]])
def _(a):
    return "".join(w[0].upper() for w in a)


@task("swap-case", "Print the argument with upper-case ASCII letters made lower case and lower-case "
      "ones made upper case; other characters stay.",
      [["Hello"], ["ABC-def"], ["123"]])
def _(a):
    return "".join(c.lower() if "A" <= c <= "Z" else c.upper() if "a" <= c <= "z" else c for c in a[0])


@task("matrix-sum", "The argument is a matrix: rows separated by `;`, integers in a row by `,` "
      "(e.g. `1,2;3,4`). Print the sum of all its entries.",
      [["1,2;3,4"], ["5"], ["-1,1;-2,2;10,0"]])
def _(a):
    return str(sum(int(x) for row in a[0].split(";") for x in row.split(",")))


@task("transpose", "The argument is a matrix: rows separated by `;`, entries by `,` (e.g. `1,2;3,4`). "
      "Print its transpose in the same format.",
      [["1,2;3,4"], ["1,2,3"], ["a,b;c,d;e,f"]])
def _(a):
    rows = [r.split(",") for r in a[0].split(";")]
    return ";".join(",".join(r[i] for r in rows) for i in range(len(rows[0])))


@task("isbn10", "The argument is ten characters: nine digits and a last digit or `X` (meaning 10). "
      "It is valid when the sum of each digit times its position counted from 10 down to 1 is "
      "divisible by 11. Print `true` or `false`.",
      [["0306406152"], ["0306406153"], ["080442957X"], ["1111111111"]])
def _(a):
    s = sum((10 - i) * (10 if c == "X" else int(c)) for i, c in enumerate(a[0]))
    return str(s % 11 == 0).lower()


@task("luhn", "The argument is a string of digits. Print `true` if it passes the Luhn check, else "
      "`false`: from the right, double every second digit, subtract 9 from doubles above 9, and "
      "the sum must be divisible by 10.",
      [["79927398713"], ["79927398710"], ["0"], ["4539148803436467"]])
def _(a):
    total = 0
    for i, c in enumerate(reversed(a[0])):
        d = int(c)
        if i % 2 == 1:
            d *= 2
            if d > 9:
                d -= 9
        total += d
    return str(total % 10 == 0).lower()


@task("binary-to-decimal", "The argument is a non-empty string of `0` and `1`. Print its value in "
      "decimal.",
      [["0"], ["1011"], ["11111111"], ["100000000000"]])
def _(a):
    return str(int(a[0], 2))


@task("hex", "Print the non-negative integer argument in base 16 with lower-case digits.",
      [["0"], ["255"], ["4096"], ["3735928559"]])
def _(a):
    return format(int(a[0]), "x")


@task("count-char", "The first argument is a single character, the second a word. Print how many "
      "times the character occurs in the word.",
      [["l", "hello"], ["z", "hello"], ["a", "banana"]])
def _(a):
    return str(a[1].count(a[0]))


@task("most-frequent", "Print the argument that occurs most often; on a tie, the smallest of them in "
      "byte order. There is at least one argument.",
      [["b", "a", "b"], ["x", "y"], ["c", "a", "c", "a", "b"]])
def _(a):
    c = Counter(a)
    best = max(c.values())
    return min(w for w in c if c[w] == best)


@task("running-sum", "Print the running sums of the integer arguments (the first, the first two, ...), "
      "separated by spaces.",
      [["1", "2", "3"], ["5"], ["-1", "1", "-1"], []])
def _(a):
    out, s = [], 0
    for x in a:
        s += int(x)
        out.append(str(s))
    return " ".join(out)


@task("pair-count", "The first argument is a target t, the rest are integers. Print how many pairs of "
      "positions i < j have values adding up to t.",
      [["5", "1", "4", "2", "3"], ["0", "0", "0", "0"], ["10", "1", "2"]])
def _(a):
    t, xs = int(a[0]), [int(x) for x in a[1:]]
    return str(sum(xs[i] + xs[j] == t for i in range(len(xs)) for j in range(i + 1, len(xs))))


@task("rotate", "The first argument is k (not negative), the rest are words. Print the words rotated "
      "left by k places, separated by spaces.",
      [["1", "a", "b", "c"], ["0", "x", "y"], ["5", "a", "b", "c"], ["2"]])
def _(a):
    k, xs = int(a[0]), a[1:]
    if not xs:
        return ""
    k %= len(xs)
    return " ".join(xs[k:] + xs[:k])


@task("chunk", "The first argument is a size n (at least 1), the rest are words. Split the words into "
      "groups of n (the last may be shorter); print each group with `,` between its words, groups "
      "separated by spaces.",
      [["2", "a", "b", "c", "d", "e"], ["3", "x"], ["1", "p", "q"]])
def _(a):
    n, xs = int(a[0]), a[1:]
    return " ".join(",".join(xs[i:i + n]) for i in range(0, len(xs), n))


@task("zip-lists", "The two arguments are lists separated by `,`. Pair them position by position, up to "
      "the shorter length, and print each pair with nothing between its parts, pairs separated by "
      "spaces (`a,b` and `1,2` give `a1 b2`).",
      [["a,b,c", "1,2,3"], ["x", "1,2"], ["p,q", "z"]])
def _(a):
    return " ".join(x + y for x, y in zip(a[0].split(","), a[1].split(",")))


@task("interleave", "Print the characters of the two arguments alternately, starting with the first; "
      "when one runs out, append the rest of the other.",
      [["abc", "12"], ["a", "1234"], ["xy", "ab"]])
def _(a):
    x, y, out = a[0], a[1], []
    for i in range(max(len(x), len(y))):
        if i < len(x):
            out.append(x[i])
        if i < len(y):
            out.append(y[i])
    return "".join(out)


@task("is-sorted", "Print `true` if the integer arguments never decrease from left to right, else "
      "`false`.",
      [["1", "2", "2", "5"], ["3", "1"], ["7"], []])
def _(a):
    xs = [int(x) for x in a]
    return str(all(xs[i] <= xs[i + 1] for i in range(len(xs) - 1))).lower()


@task("range-sum", "Print the sum of the integers from a to b inclusive, for arguments a <= b.",
      [["1", "10"], ["5", "5"], ["-3", "3"], ["1", "100000"]])
def _(a):
    lo, hi = int(a[0]), int(a[1])
    return str(sum(range(lo, hi + 1)))


@task("count-primes", "Print how many primes are less than or equal to the argument n.",
      [["1"], ["10"], ["100"], ["1000"]])
def _(a):
    n = int(a[0])
    return str(sum(1 for p in range(2, n + 1) if all(p % d for d in range(2, int(p ** 0.5) + 1))))


@task("perfect-number", "Print `true` if the positive integer argument equals the sum of its divisors "
      "smaller than itself, else `false`.",
      [["6"], ["28"], ["12"], ["1"], ["8128"]])
def _(a):
    n = int(a[0])
    return str(n == sum(d for d in range(1, n) if n % d == 0)).lower()


@task("armstrong", "Print `true` if the non-negative integer argument equals the sum of its digits each "
      "raised to the number of digits, else `false`.",
      [["153"], ["154"], ["9"], ["9474"]])
def _(a):
    s = a[0]
    return str(int(s) == sum(int(d) ** len(s) for d in s)).lower()


@task("word-lengths", "Print the length (in characters) of each argument, separated by spaces.",
      [["a", "bb", "ccc"], ["héllo"], []])
def _(a):
    return " ".join(str(len(w)) for w in a)


@task("rpn", "Evaluate the arguments as a Reverse Polish Notation expression over integers with the "
      "operators `+`, `-`, `*` and `/` (division rounds toward zero) and print the result.",
      [["3", "4", "+"], ["3", "4", "+", "2", "*"], ["10", "3", "/"], ["5", "1", "2", "+", "4", "*", "+", "3", "-"], ["-7", "2", "/"]])
def _(a):
    st = []
    for t in a:
        if t in "+-*/" and len(t) == 1:
            y, x = st.pop(), st.pop()
            st.append(x + y if t == "+" else x - y if t == "-" else x * y if t == "*" else int(x / y))
        else:
            st.append(int(t))
    return str(st[-1])


@task("bank-account", "An account starts at 0. Each argument is `d<amount>` (deposit) or `w<amount>` "
      "(withdraw); a withdrawal larger than the balance is skipped. Print the final balance.",
      [["d100", "w30", "w100"], ["w5"], ["d10", "d20", "w30", "d1"]])
def _(a):
    bal = 0
    for op in a:
        n = int(op[1:])
        if op[0] == "d":
            bal += n
        elif n <= bal:
            bal -= n
    return str(bal)


@task("inventory", "Each argument is `item:count`. Add up the counts per item and print `item:total` "
      "pairs sorted by item (byte order), separated by spaces.",
      [["apple:3", "pear:2", "apple:1"], ["x:0"], ["b:1", "a:2", "b:3", "c:0"]])
def _(a):
    c = Counter()
    for x in a:
        k, n = x.split(":")
        c[k] += int(n)
    return " ".join(f"{k}:{c[k]}" for k in sorted(c))


@task("temperature", "The argument is `c<degrees>` (Celsius) or `f<degrees>` (Fahrenheit), an integer. "
      "Print the temperature in the other scale, as an integer rounded toward zero.",
      [["c100"], ["f32"], ["c-40"], ["f100"], ["c37"]])
def _(a):
    n = int(a[0][1:])
    v = n * 9 / 5 + 32 if a[0][0] == "c" else (n - 32) * 5 / 9
    return str(int(v))


@task("shape-areas", "Each argument is `square:<side>` or `rect:<width>:<height>` with integers. Print "
      "the total area.",
      [["rect:2:3", "square:4"], ["square:1"], ["rect:10:10", "rect:1:2", "square:0"]])
def _(a):
    total = 0
    for s in a:
        p = s.split(":")
        total += int(p[1]) ** 2 if p[0] == "square" else int(p[1]) * int(p[2])
    return str(total)


@task("grade", "Print the letter grade for the score argument (0 to 100): `A` from 90, `B` from 80, "
      "`C` from 70, `D` from 60, otherwise `F`.",
      [["95"], ["80"], ["79"], ["60"], ["12"]])
def _(a):
    s = int(a[0])
    return "A" if s >= 90 else "B" if s >= 80 else "C" if s >= 70 else "D" if s >= 60 else "F"


@task("coin-change", "Give change for the argument (cents) with the fewest coins of 25, 10, 5 and 1. "
      "Print the number of each coin, from largest to smallest, separated by spaces.",
      [["93"], ["0"], ["30"], ["99"]])
def _(a):
    n, out = int(a[0]), []
    for c in (25, 10, 5, 1):
        out.append(str(n // c))
        n %= c
    return " ".join(out)


@task("clock", "Print the non-negative number of seconds given as the argument as `HH:MM:SS`, with "
      "hours not limited to 24.",
      [["0"], ["59"], ["3661"], ["90000"]])
def _(a):
    s = int(a[0])
    return f"{s // 3600:02}:{s % 3600 // 60:02}:{s % 60:02}"


@task("next-day", "The argument is a date `YYYY-MM-DD` in the Gregorian calendar. Print the following "
      "day in the same format.",
      [["2024-02-28"], ["2023-02-28"], ["2023-12-31"], ["2024-04-30"], ["2000-02-29"]])
def _(a):
    import datetime
    d = datetime.date.fromisoformat(a[0]) + datetime.timedelta(days=1)
    return d.isoformat()


@task("day-of-year", "The argument is a date `YYYY-MM-DD` in the Gregorian calendar. Print its day "
      "number within the year (January 1 is 1).",
      [["2024-01-01"], ["2024-03-01"], ["2023-03-01"], ["2023-12-31"]])
def _(a):
    import datetime
    return str(datetime.date.fromisoformat(a[0]).timetuple().tm_yday)


@task("tic-tac-toe", "The argument is a board of 9 characters, row by row, each `X`, `O` or `.`. Print "
      "`X` or `O` if that player has three in a row (horizontally, vertically or diagonally), "
      "otherwise `none`. At most one player has a line.",
      [["XXXOO...."], ["O..O..O.."], ["X...X...X"], ["XOXOXOOXO"], ["..O.O.O.."]])
def _(a):
    b = a[0]
    for i, j, k in [(0, 1, 2), (3, 4, 5), (6, 7, 8), (0, 3, 6), (1, 4, 7), (2, 5, 8), (0, 4, 8), (2, 4, 6)]:
        if b[i] != "." and b[i] == b[j] == b[k]:
            return b[i]
    return "none"


@task("nesting-depth", "The argument consists of `(` and `)` and is balanced. Print the maximum nesting "
      "depth.",
      [["()"], ["(()(()))"], ["()()"], ["((((()))))"]])
def _(a):
    d = best = 0
    for c in a[0]:
        d += 1 if c == "(" else -1
        best = max(best, d)
    return str(best)


@task("snake-case", "The argument is in camelCase (ASCII letters). Print it in snake_case: an underscore "
      "before each upper-case letter, and all letters in lower case.",
      [["helloWorld"], ["simple"], ["parseHttpRequest"]])
def _(a):
    return "".join("_" + c.lower() if c.isupper() else c for c in a[0])


@task("camel-case", "The argument is in snake_case. Print it in camelCase: drop each underscore and "
      "make the letter after it upper case.",
      [["hello_world"], ["simple"], ["parse_http_request"]])
def _(a):
    parts = a[0].split("_")
    return parts[0] + "".join(p[:1].upper() + p[1:] for p in parts[1:])


@task("number-words", "Print the argument (0 to 99) in English words, lower case, with a hyphen "
      "between tens and units (`42` is `forty-two`).",
      [["0"], ["7"], ["13"], ["40"], ["42"], ["99"]])
def _(a):
    small = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split()
    tens = "_ _ twenty thirty forty fifty sixty seventy eighty ninety".split()
    n = int(a[0])
    if n < 20:
        return small[n]
    return tens[n // 10] + ("-" + small[n % 10] if n % 10 else "")


@task("look-and-say", "The first term of the look-and-say sequence is `1`; each next term reads the "
      "previous aloud (`1`, `11`, `21`, `1211`, ...). Print term n for the argument n (at least 1).",
      [["1"], ["2"], ["5"], ["8"]])
def _(a):
    s = "1"
    for _ in range(int(a[0]) - 1):
        s = "".join(f"{len(m.group(0))}{m.group(1)}" for m in re.finditer(r"(.)\1*", s))
    return s


@task("prime-factors", "Print the prime factors of the argument n (at least 2) in increasing order, with "
      "repetition, separated by spaces.",
      [["2"], ["12"], ["97"], ["360"], ["1001"]])
def _(a):
    n, d, out = int(a[0]), 2, []
    while d * d <= n:
        while n % d == 0:
            out.append(str(d))
            n //= d
        d += 1
    if n > 1:
        out.append(str(n))
    return " ".join(out)


@task("lcm", "Print the least common multiple of the positive integer arguments (at least one).",
      [["4", "6"], ["7"], ["2", "3", "4", "5"], ["12", "18", "30"]])
def _(a):
    r = 1
    for x in a:
        r = r * int(x) // math.gcd(r, int(x))
    return str(r)


@task("triangle", "The three arguments are side lengths. Print `invalid` if they cannot form a triangle "
      "with positive area, else `equilateral`, `isosceles` or `scalene`.",
      [["3", "3", "3"], ["3", "3", "5"], ["3", "4", "5"], ["1", "2", "3"], ["0", "1", "1"]])
def _(a):
    x, y, z = sorted(int(v) for v in a)
    if x <= 0 or x + y <= z:
        return "invalid"
    return "equilateral" if x == z else "isosceles" if x == y or y == z else "scalene"


@task("queue", "Process the arguments in order: `in:<word>` appends a word to a queue, `out` removes the "
      "word at its front (nothing if empty). Print the remaining words from front to back, or "
      "`empty`.",
      [["in:a", "in:b", "out", "in:c"], ["out"], ["in:x", "out", "out"], ["in:p", "in:q"]])
def _(a):
    q = []
    for op in a:
        if op == "out":
            if q:
                q.pop(0)
        else:
            q.append(op[3:])
    return " ".join(q) if q else "empty"


@task("binary-search", "The first argument is a target, the rest are integers in ascending order without "
      "repeats. Print the position (from 0) of the target among them, or `-1`.",
      [["7", "1", "3", "5", "7", "9"], ["4", "1", "3", "5"], ["1", "1"], ["9"]])
def _(a):
    t, xs = int(a[0]), [int(x) for x in a[1:]]
    return str(xs.index(t)) if t in xs else "-1"


@task("inversions", "Print the number of pairs of positions i < j where the i-th integer argument is "
      "greater than the j-th.",
      [["1", "2", "3"], ["3", "2", "1"], ["2", "4", "1", "3", "5"], []])
def _(a):
    xs = [int(x) for x in a]
    return str(sum(xs[i] > xs[j] for i in range(len(xs)) for j in range(i + 1, len(xs))))


@task("max-subarray", "Print the largest sum of a non-empty run of consecutive integer arguments. There is "
      "at least one argument.",
      [["-2", "1", "-3", "4", "-1", "2", "1", "-5", "4"], ["-3", "-1", "-2"], ["5"], ["1", "2", "3"]])
def _(a):
    xs = [int(x) for x in a]
    best = cur = xs[0]
    for x in xs[1:]:
        cur = max(x, cur + x)
        best = max(best, cur)
    return str(best)


@task("common-prefix", "Print the longest common prefix of the arguments (at least one); it may be empty.",
      [["flower", "flow", "flight"], ["dog", "car"], ["same"], ["inter", "internet", "interval"]])
def _(a):
    return os.path.commonprefix(a)


@task("edit-distance", "Print the edit distance between the two arguments: the fewest single-character "
      "insertions, deletions and substitutions turning the first into the second.",
      [["kitten", "sitting"], ["abc", "abc"], ["abc", "yabd"], ["flaw", "lawn"], ["a", "b"]])
def _(a):
    s, t = a[0], a[1]
    d = list(range(len(t) + 1))
    for i in range(1, len(s) + 1):
        prev, d[0] = d[0], i
        for j in range(1, len(t) + 1):
            prev, d[j] = d[j], min(d[j] + 1, d[j - 1] + 1, prev + (s[i - 1] != t[j - 1]))
    return str(d[len(t)])


@task("longest-increasing", "Print the length of the longest strictly increasing subsequence of the "
      "integer arguments (not necessarily consecutive).",
      [["10", "9", "2", "5", "3", "7", "101", "18"], ["5", "4", "3"], [], ["1", "2", "2", "3"]])
def _(a):
    xs = [int(x) for x in a]
    best = [1] * len(xs)
    for i in range(len(xs)):
        for j in range(i):
            if xs[j] < xs[i]:
                best[i] = max(best[i], best[j] + 1)
    return str(max(best, default=0))


@task("knapsack", "The first argument is a capacity, the rest are items `weight:value`. Print the largest "
      "total value of items whose total weight fits the capacity, each item used at most once.",
      [["10", "5:10", "4:40", "6:30", "3:50"], ["0", "1:5"], ["7", "3:4", "4:5", "2:3"]])
def _(a):
    cap = int(a[0])
    best = [0] * (cap + 1)
    for it in a[1:]:
        w, v = (int(x) for x in it.split(":"))
        for c in range(cap, w - 1, -1):
            best[c] = max(best[c], best[c - w] + v)
    return str(best[cap])


@task("coin-ways", "The first argument is an amount, the rest are coin values. Print in how many ways the "
      "amount can be paid with any number of each coin (order does not matter).",
      [["5", "1", "2", "5"], ["3", "2"], ["10", "10"], ["0", "1"], ["100", "1", "5", "10", "25", "50"]])
def _(a):
    amount = int(a[0])
    ways = [1] + [0] * amount
    for c in (int(x) for x in a[1:]):
        for v in range(c, amount + 1):
            ways[v] += ways[v - c]
    return str(ways[amount])


@task("grid-paths", "Print the number of paths from the top-left to the bottom-right cell of a grid with "
      "the given rows and columns (two arguments), moving only right or down.",
      [["1", "1"], ["2", "2"], ["3", "7"], ["10", "10"]])
def _(a):
    m, n = int(a[0]), int(a[1])
    return str(math.comb(m + n - 2, m - 1))


@task("islands", "The argument is a grid of `0` and `1`, rows separated by `;`. Print the number of "
      "islands: groups of `1` cells connected up, down, left or right.",
      [["110;010;001"], ["000"], ["111;101;111"], ["1010;0101"]])
def _(a):
    g = [list(r) for r in a[0].split(";")]
    h, w, count = len(g), len(g[0]), 0
    for i in range(h):
        for j in range(w):
            if g[i][j] == "1":
                count += 1
                stack = [(i, j)]
                while stack:
                    y, x = stack.pop()
                    if 0 <= y < h and 0 <= x < w and g[y][x] == "1":
                        g[y][x] = "0"
                        stack += [(y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)]
    return str(count)


@task("shortest-path", "The first two arguments are a start and an end node; each further argument `a-b` "
      "is an undirected edge. Print the fewest edges on a path from start to end, or `-1`.",
      [["a", "d", "a-b", "b-c", "c-d", "a-c"], ["a", "a"], ["x", "y", "x-z"], ["p", "q", "q-p"]])
def _(a):
    start, end, adj = a[0], a[1], {}
    for e in a[2:]:
        u, v = e.split("-")
        adj.setdefault(u, []).append(v)
        adj.setdefault(v, []).append(u)
    dist, frontier = {start: 0}, [start]
    while frontier:
        nxt = []
        for u in frontier:
            for v in adj.get(u, []):
                if v not in dist:
                    dist[v] = dist[u] + 1
                    nxt.append(v)
        frontier = nxt
    return str(dist.get(end, -1))


@task("topological-order", "Each argument `a>b` says node `a` comes before node `b`. Print all nodes in "
      "an order respecting these, choosing the smallest name (byte order) whenever several are "
      "possible, separated by spaces. There are no cycles.",
      [["a>b", "b>c"], ["c>a", "b>a"], ["x>y", "w>y", "w>x", "z>w"]])
def _(a):
    nodes, indeg, out = set(), Counter(), {}
    for e in a:
        u, v = e.split(">")
        nodes |= {u, v}
        indeg[v] += 1
        out.setdefault(u, []).append(v)
    order, ready = [], sorted(n for n in nodes if indeg[n] == 0)
    while ready:
        n = ready.pop(0)
        order.append(n)
        for v in out.get(n, []):
            indeg[v] -= 1
            if indeg[v] == 0:
                ready.append(v)
                ready.sort()
    return " ".join(order)


@task("has-cycle", "Each argument `a>b` is a directed edge. Print `true` if the graph has a cycle, else "
      "`false`.",
      [["a>b", "b>c"], ["a>b", "b>a"], ["a>a"], ["a>b", "b>c", "c>d", "d>b"], []])
def _(a):
    out = {}
    for e in a:
        u, v = e.split(">")
        out.setdefault(u, []).append(v)
    state = {}

    def visit(n):
        state[n] = 1
        for m in out.get(n, []):
            if state.get(m) == 1 or (m not in state and visit(m)):
                return True
        state[n] = 2
        return False
    return str(any(n not in state and visit(n) for n in list(out))).lower()


@task("catalan", "Print the number of balanced strings of n pairs of parentheses for the argument n "
      "(0 to 30).",
      [["0"], ["1"], ["3"], ["10"], ["30"]])
def _(a):
    n = int(a[0])
    return str(math.comb(2 * n, n) // (n + 1))


@task("n-queens", "Print the number of ways to place n queens on an n by n chess board so that no two "
      "attack each other, for the argument n (1 to 8).",
      [["1"], ["2"], ["4"], ["6"], ["8"]])
def _(a):
    n = int(a[0])

    def place(row, cols, d1, d2):
        if row == n:
            return 1
        total = 0
        for c in range(n):
            if c not in cols and row + c not in d1 and row - c not in d2:
                total += place(row + 1, cols | {c}, d1 | {row + c}, d2 | {row - c})
        return total
    return str(place(0, set(), set(), set()))


@task("permutations", "The argument has distinct characters. Print all orderings of its characters, "
      "sorted (byte order), separated by spaces.",
      [["ab"], ["abc"], ["x"], ["dcba"]])
def _(a):
    import itertools
    return " ".join(sorted("".join(p) for p in itertools.permutations(a[0])))


@task("subset-sum", "The first argument is a target, the rest are positive integers. Print `true` if some "
      "of them (each at most once) add up to the target, else `false`.",
      [["9", "3", "34", "4", "12", "5", "2"], ["30", "3", "34", "4", "12", "5", "2"], ["0"], ["7", "7"]])
def _(a):
    t = int(a[0])
    reach = {0}
    for x in (int(v) for v in a[1:]):
        reach |= {r + x for r in reach}
    return str(t in reach).lower()


@task("word-break", "The first argument is a word, the rest a dictionary. Print `true` if the word can be "
      "split into dictionary words (each usable many times), else `false`.",
      [["leetcode", "leet", "code"], ["applepenapple", "apple", "pen"], ["catsandog", "cats", "dog", "sand", "and", "cat"], ["a"]])
def _(a):
    w, words = a[0], set(a[1:])
    ok = [True] + [False] * len(w)
    for i in range(1, len(w) + 1):
        ok[i] = any(ok[j] and w[j:i] in words for j in range(i))
    return str(ok[len(w)]).lower()


@task("matrix-multiply", "The two arguments are integer matrices: rows separated by `;`, entries by `,`. "
      "The column count of the first equals the row count of the second. Print their product in "
      "the same format.",
      [["1,2;3,4", "5,6;7,8"], ["1,2,3", "4;5;6"], ["2", "3"]])
def _(a):
    A = [[int(x) for x in r.split(",")] for r in a[0].split(";")]
    B = [[int(x) for x in r.split(",")] for r in a[1].split(";")]
    return ";".join(",".join(str(sum(A[i][k] * B[k][j] for k in range(len(B)))) for j in range(len(B[0]))) for i in range(len(A)))


@task("sudoku-valid", "The argument is a 9 by 9 Sudoku grid as 81 characters, row by row, each a digit "
      "`1`-`9` or `.` for empty. Print `true` if no digit repeats in any row, column or 3 by 3 box, "
      "else `false`.",
      [["53..7....6..195....98....6.8...6...34..8.3..17...2...6.6....28....419..5....8..79"],
       ["55..7....6..195....98....6.8...6...34..8.3..17...2...6.6....28....419..5....8..79"],
       ["................................................................................."],
       ["5...............................................................................5"],
       ["5........5......................................................................."]])
def _(a):
    g = a[0]
    groups = [[r * 9 + c for c in range(9)] for r in range(9)] + [[r * 9 + c for r in range(9)] for c in range(9)]
    groups += [[(br + r) * 9 + bc + c for r in range(3) for c in range(3)] for br in (0, 3, 6) for bc in (0, 3, 6)]
    for grp in groups:
        ds = [g[i] for i in grp if g[i] != "."]
        if len(ds) != len(set(ds)):
            return "false"
    return "true"


HEADER = ("Write a complete program. It receives its input as command-line arguments "
          "(after the program name) and prints exactly one line to standard output.\n\n")

if __name__ == "__main__":
    for i, (slug, text, cases, ref) in enumerate(TASKS, 1):
        d = os.path.join("tasks", f"{i:03}-{slug}")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "task.md"), "w", encoding="utf-8", newline="\n") as f:
            f.write(HEADER + text + "\n")
        with open(os.path.join(d, "cases.txt"), "w", encoding="utf-8", newline="\n") as f:
            for c in cases:
                f.write(f"{' '.join(c)} => {ref(c)}\n".lstrip(" ") if c else f"=> {ref(c)}\n")
    print(f"{len(TASKS)} tasks")
