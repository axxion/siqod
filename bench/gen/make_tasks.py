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
