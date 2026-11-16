import os, random, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def model(accounts, transfer_lines):
    opening = dict(accounts)
    spent = {k: 0 for k in opening}
    credit = {k: 0 for k in opening}
    bad = []
    ok = 0
    for n, line in enumerate(transfer_lines, 1):
        p = line.split()
        if not p:
            continue
        try:
            amount = int(p[2]) if len(p) == 3 else None
        except ValueError:
            amount = None
        if amount is None or amount <= 0:
            bad.append("rejected: line %d invalid line" % n)
        elif p[0] == p[1]:
            bad.append("rejected: line %d same account" % n)
        elif p[0] not in opening:
            bad.append("rejected: line %d unknown account %s" % (n, p[0]))
        elif p[1] not in opening:
            bad.append("rejected: line %d unknown account %s" % (n, p[1]))
        elif opening[p[0]] - spent[p[0]] < amount:
            bad.append("rejected: line %d insufficient funds" % n)
        else:
            spent[p[0]] += amount
            credit[p[1]] += amount
            ok += 1
    out = list(bad)
    total = 0
    for name in sorted(opening):
        f = opening[name] - spent[name] + credit[name]
        total += f
        out.append("%s %d" % (name, f))
    out.append("total=%d transfers=%d rejected=%d" % (total, ok, len(bad)))
    return "\n".join(out)


def go(accounts, lines, workers):
    with Workdir() as w:
        a = w.file("accounts.txt", "".join("%s %d\n" % kv for kv in accounts))
        t = w.file("transfers.txt", "\n".join(lines) + "\n")
        return run_ok([a, t, workers])


def both(accounts, lines, workers=4):
    check_eq(go(accounts, lines, workers), model(accounts, lines))


@test("small example")
def t1():
    out = go([("alice", 100), ("bob", 50), ("carol", 0)], ["alice bob 30", "bob carol 70", "alice carol 80", "carol alice 5"], 2)
    check_eq(out, "rejected: line 2 insufficient funds\nrejected: line 3 insufficient funds\nrejected: line 4 insufficient funds\nalice 70\nbob 80\ncarol 0\ntotal=150 transfers=1 rejected=3")


@test("money received during the run cannot be spent in it")
def t2():
    accounts = [("a", 100), ("b", 0), ("c", 0)]
    out = go(accounts, ["a b 100", "b c 10"], 3)
    check_eq(out, "rejected: line 2 insufficient funds\na 0\nb 100\nc 0\ntotal=100 transfers=1 rejected=1")


@test("an account spends its opening balance in file order")
def t3():
    accounts = [("a", 100), ("b", 0)]
    lines = ["a b 60", "a b 50", "a b 40", "a b 1"]
    check_eq(go(accounts, lines, 4), "rejected: line 2 insufficient funds\nrejected: line 4 insufficient funds\na 0\nb 100\ntotal=100 transfers=2 rejected=2".replace("a 0\nb 100", "a 0\nb 100"))


@test("rejection reasons, blank lines count in numbering")
def t4():
    accounts = [("a", 10), ("b", 10)]
    lines = ["a b 5", "", "a a 1", "a b x", "a b -3", "a b 0", "a b", "z a 1", "a z 1", "a b 5 6", "a b 6"]
    both(accounts, lines)
    out = go(accounts, lines, 2)
    check_eq(out.split("\n")[0], "rejected: line 3 same account")
    check("line 8 unknown account z" in out and "line 9 unknown account z" in out, "unknown account lines missing:\n" + out)
    check("line 11 insufficient funds" in out, "line 11 should be insufficient funds (5 + 6 > 10):\n" + out)


@test("many transfers into one account")
def t5():
    names = ["s%02d" % i for i in range(20)] + ["sink"]
    accounts = [(n, 1000) for n in names[:-1]] + [("sink", 0)]
    lines = ["s%02d sink 7" % (i % 20) for i in range(1500)]
    both(accounts, lines, 8)


@test("random transfers: 1, 3 and 16 workers agree with the model")
def t6():
    r = random.Random(5)
    names = ["acct%02d" % i for i in range(15)]
    accounts = [(n, r.randint(0, 400)) for n in names]
    lines = []
    for _ in range(2500):
        a, b = r.choice(names), r.choice(names)
        lines.append("%s %s %d" % (a, b, r.randint(1, 120)))
        if r.random() < 0.02:
            lines.append("")
    exp = model(accounts, lines)
    for w in (1, 3, 16):
        check_eq(go(accounts, lines, w), exp, "output with %d workers" % w)
    check(exp.split("\n")[-1].startswith("total=%d " % sum(b for _, b in accounts)), "money not conserved in the model?")


@test("no transfers")
def t7():
    check_eq(go([("x", 5), ("y", 6)], [], 2), "x 5\ny 6\ntotal=11 transfers=0 rejected=0")


main("d05-bank-transfers")
