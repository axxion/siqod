import time
from dataclasses import dataclass


@dataclass
class Job:
    id: int
    kind: str
    args: list


@dataclass
class Outcome:
    id: int
    ok: bool
    text: str


def parse(text):
    out = []
    for line in text.split("\n"):
        f = line.split()
        if len(f) >= 2 and not f[0].startswith("#"):
            try:
                out.append(Job(int(f[0]), f[1], f[2:]))
            except ValueError:
                pass
    return out


def fib(n):
    a, b = 0, 1
    for _ in range(n):
        a, b = b, a + b
    return a


def to_int(args):
    if len(args) != 1:
        return None
    try:
        return int(args[0])
    except ValueError:
        return None


def run(j):
    n = to_int(j.args)
    if j.kind == "upper":
        return Outcome(j.id, True, " ".join(j.args).upper())
    if j.kind == "fail":
        return Outcome(j.id, False, " ".join(j.args))
    if j.kind not in ("sleep", "sum", "fib"):
        return Outcome(j.id, False, "unknown job kind " + j.kind)
    if n is None or (j.kind == "fib" and not 0 <= n <= 90):
        return Outcome(j.id, False, "bad argument")
    if j.kind == "sleep":
        time.sleep(n / 1000)
        return Outcome(j.id, True, "slept %d" % n)
    if j.kind == "sum":
        return Outcome(j.id, True, str(sum(range(1, n + 1))))
    return Outcome(j.id, True, str(fib(n)))
