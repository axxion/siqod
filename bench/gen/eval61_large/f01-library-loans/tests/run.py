import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

CATALOG = """b1|Dune|book
b2|Emma|book
b3|Ulysses|book
b4|Kim|book
d1|Alien|dvd
m1|Wired|magazine
x1|Tape|vhs
junk line
"""


def report(events, catalog=CATALOG):
    with Workdir() as w:
        c = w.file("catalog.txt", catalog)
        e = w.file("events.txt", events)
        return run_ok([c, e])


def sections(events):
    return report(events)


def scenario(name, events, expected):
    def t():
        check_eq(report(events), expected)

    test(name)(t)


scenario(
    "on-time returns carry no fine, including the due date itself",
    """2024-03-01 CHECKOUT ann b1
2024-03-01 CHECKOUT ann d1
2024-03-22 RETURN ann b1
2024-03-08 RETURN ann d1
""",
    """-- errors --
-- on loan --
-- fines --
-- totals --
checkouts 2
returns 2
late 0""",
)

scenario(
    "late returns are fined per day by kind, ties by member name",
    """2024-03-01 CHECKOUT ann d1
2024-03-01 CHECKOUT ann b1
2024-03-01 CHECKOUT bob m1
2024-03-01 CHECKOUT zed b2
2024-03-01 CHECKOUT amy b3
2024-03-11 RETURN ann d1
2024-03-25 RETURN ann b1
2024-03-11 RETURN bob m1
2024-03-27 RETURN zed b2
2024-03-27 RETURN amy b3
""",
    """-- errors --
-- on loan --
-- fines --
ann 3.30
amy 0.50
zed 0.50
bob 0.15
-- totals --
checkouts 5
returns 5
late 5""",
)

scenario(
    "a fine never exceeds 25.00 for one loan",
    """2024-01-01 CHECKOUT cat b2
2024-03-01 CHECKOUT sam d1
2024-12-31 RETURN cat b2
2024-03-31 RETURN sam d1
""",
    """-- errors --
-- on loan --
-- fines --
cat 25.00
sam 23.00
-- totals --
checkouts 2
returns 2
late 2""",
)

scenario(
    "fines of one member add up over loans",
    """2024-05-01 CHECKOUT ann m1
2024-05-10 RETURN ann m1
2024-05-10 CHECKOUT ann m1
2024-05-20 RETURN ann m1
2024-06-01 CHECKOUT ann b1
2024-06-23 RETURN ann b1
""",
    """-- errors --
-- on loan --
-- fines --
ann 0.35
-- totals --
checkouts 3
returns 3
late 3""",
)

scenario(
    "a member holds at most three items",
    """2024-03-01 CHECKOUT ann b1
2024-03-01 CHECKOUT ann b2
2024-03-01 CHECKOUT ann b3
2024-03-01 CHECKOUT ann b4
2024-03-02 RETURN ann b1
2024-03-02 CHECKOUT ann b4
2024-03-02 CHECKOUT bob b1
""",
    """-- errors --
4: limit reached
-- on loan --
b2 Emma ann due 2024-03-22
b3 Ulysses ann due 2024-03-22
b1 Dune bob due 2024-03-23
b4 Kim ann due 2024-03-23
-- fines --
-- totals --
checkouts 5
returns 1
late 0""",
)

scenario(
    "errors name the line and are not counted",
    """2024-03-01 CHECKOUT ann b1

2024-03-01 CHECKOUT bob b1
2024-03-01 CHECKOUT bob q9
2024-03-02 RETURN bob b1
2024-03-02 RETURN ann d1
2024-03-02 BORROW ann b2
not-a-date CHECKOUT ann b2
2024-03-02 CHECKOUT ann
2024-03-03 RETURN ann b1
""",
    """-- errors --
3: already on loan
4: unknown item
5: wrong member
6: not on loan
7: malformed event
8: malformed event
9: malformed event
-- on loan --
-- fines --
-- totals --
checkouts 1
returns 1
late 0""",
)

scenario(
    "items still on loan are listed by due date, then by id",
    """2024-03-02 CHECKOUT ann b1
2024-03-01 CHECKOUT bob b3
2024-03-10 CHECKOUT cy m1
2024-03-10 CHECKOUT dee d1
2024-03-03 CHECKOUT eve b2
""",
    """-- errors --
-- on loan --
d1 Alien dee due 2024-03-17
m1 Wired cy due 2024-03-17
b3 Ulysses bob due 2024-03-22
b1 Dune ann due 2024-03-23
b2 Emma eve due 2024-03-24
-- fines --
-- totals --
checkouts 5
returns 0
late 0""",
)

scenario(
    "due dates cross month, leap day and year ends",
    """2024-02-25 CHECKOUT ann d1
2023-12-28 CHECKOUT bob b1
2024-03-04 RETURN ann d1
2024-02-25 CHECKOUT cy m1
""",
    """-- errors --
-- on loan --
b1 Dune bob due 2024-01-18
m1 Wired cy due 2024-03-03
-- fines --
ann 1.00
-- totals --
checkouts 3
returns 1
late 1""",
)

scenario(
    "a catalog with unknown kinds and junk lines is read, the rest ignored",
    """2024-03-01 CHECKOUT ann x1
2024-03-01 CHECKOUT ann junk
""",
    """-- errors --
1: unknown item
2: unknown item
-- on loan --
-- fines --
-- totals --
checkouts 0
returns 0
late 0""",
)


@test("an unreadable input is reported")
def t_missing():
    with Workdir() as w:
        out = run_ok([w.p("nope1"), w.p("nope2")])
        check(out.strip().startswith("error: cannot read"), "want 'error: cannot read input', got %r" % out)


main("f01-library-loans")
