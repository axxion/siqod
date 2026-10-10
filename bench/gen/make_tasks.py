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
