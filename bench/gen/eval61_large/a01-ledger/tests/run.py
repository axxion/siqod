import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def go(text):
    with Workdir() as w:
        p = w.file("tx.txt", text)
        return run_ok([p])


@test("opens and balances sorted by name")
def t1():
    check_eq(go("open bob 50\nopen alice 100\nopen carol 0\n"), "alice 100\nbob 50\ncarol 0\ntotal 150")


@test("deposit withdraw transfer")
def t2():
    check_eq(
        go("open alice 100\nopen bob 50\ndeposit bob 20\nwithdraw alice 30\ntransfer alice bob 25\n"),
        "alice 45\nbob 95\ntotal 140",
    )


@test("insufficient funds and no change")
def t3():
    check_eq(
        go("open a 10\nopen b 5\nwithdraw a 11\ntransfer a b 11\ntransfer a b 10\n"),
        "line 3: rejected: insufficient funds\nline 4: rejected: insufficient funds\na 0\nb 15\ntotal 15",
    )


@test("unknown account, bad amount, same account")
def t4():
    check_eq(
        go("open a 10\ndeposit z 5\ndeposit a 0\nwithdraw a 0\ntransfer a a 5\ntransfer a z 5\ntransfer z a 5\n"),
        "line 2: rejected: no such account\nline 3: rejected: bad amount\nline 4: rejected: bad amount\n"
        "line 5: rejected: same account\nline 6: rejected: no such account\nline 7: rejected: no such account\na 10\ntotal 10",
    )


@test("open twice and close")
def t5():
    check_eq(
        go("open a 10\nopen a 5\nclose a\nwithdraw a 10\nclose a\nclose a\nclose b\nopen a 7\n"),
        "line 2: rejected: account exists\nline 3: rejected: balance not zero\nline 6: rejected: no such account\n"
        "line 7: rejected: no such account\na 7\ntotal 7",
    )


@test("syntax errors keep line numbers; comments and blanks skipped")
def t6():
    check_eq(
        go("# header\n\nopen a 10\nfly a 3\ndeposit a\nopen A 3\nopen b x1\nopen c -5\n  deposit   a   5  \nopen d 1 2\n"),
        "line 4: rejected: unknown command\nline 5: rejected: bad syntax\nline 6: rejected: bad name\n"
        "line 7: rejected: bad amount\nline 8: rejected: bad amount\nline 10: rejected: bad syntax\na 15\ntotal 15",
    )


@test("a larger run")
def t7():
    lines = ["open acc%s %d" % (chr(97 + i), 100 * i) for i in range(10)]
    exp = {chr(97 + i): 100 * i for i in range(10)}
    names = list(exp)
    for k in range(60):
        a, b = names[k % 10], names[(k * 7 + 3) % 10]
        amt = (k * 13) % 90 + 1
        lines.append("transfer %s %s %d" % ("acc" + a, "acc" + b, amt))
        if a != b and exp[a] >= amt:
            exp[a] -= amt
            exp[b] += amt
    out = "\n".join("acc%s %d" % (n, exp[n]) for n in sorted(exp))
    got = go("\n".join(lines) + "\n")
    got_acc = "\n".join(l for l in got.split("\n") if not l.startswith("line "))
    check_eq(got_acc, out + "\ntotal %d" % sum(exp.values()))


@test("missing file")
def t8():
    out = run_ok(["/no/such/file.txt"])
    check(out.startswith("cannot read"), "want a line starting with 'cannot read', got %r" % out[:80])


main("a01-ledger")
