import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

HEADER = "date,region,product,qty,unit_price"

MAIN_ROWS = [
    "2024-01-05,north,Widget,10,2.50",
    '2024-01-17,south,"Gadget, large",2,19.99',
    "2024-02-03,north,Widget,4,2.5",
    "2024-02-10,south,Gizmo,1,100",
    '2024-02-11,east,"Say ""hi"" card",3,0.05',
    "2024-03-01,north,Gizmo,2,99.90",
    "2024-03-09,east,Widget,7,2.505",
    "bad,row",
    "2024-03-15,south,Gadget,x,5.00",
    "2024-03-20,east,Widget,5,3.10",
]

MAIN_EXPECTED = """rows: 7 (skipped 3)
revenue: 390.43
-- regions --
east: 2 orders, revenue 15.65, avg 7.83
north: 3 orders, revenue 234.80, avg 78.27
south: 2 orders, revenue 139.98, avg 69.99
-- months --
2024-01: 64.98
2024-02: 110.15
2024-03: 215.30
-- top products --
1. Gizmo 299.80
2. Widget 50.50
3. Gadget, large 39.98"""


def report(text):
    with Workdir() as w:
        p = w.file("sales.csv", text)
        return run_ok([p])


def scenario(name, text, expected):
    test(name)(lambda: check_eq(report(text), expected))


scenario("full report", "\n".join([HEADER] + MAIN_ROWS) + "\n", MAIN_EXPECTED)
scenario("the last row counts without a final newline", "\n".join([HEADER] + MAIN_ROWS), MAIN_EXPECTED)
scenario("carriage returns before line ends", "\r\n".join([HEADER] + MAIN_ROWS) + "\r\n", MAIN_EXPECTED)

scenario(
    "amounts are printed with two digits after the point",
    "\n".join([HEADER, "2024-05-01,a,P,1,0.05", "2024-05-02,a,Q,1,12.05", "2024-05-03,b,R,2,50"]) + "\n",
    """rows: 3 (skipped 0)
revenue: 112.10
-- regions --
a: 2 orders, revenue 12.10, avg 6.05
b: 1 orders, revenue 100.00, avg 100.00
-- months --
2024-05: 112.10
-- top products --
1. R 100.00
2. Q 12.05
3. P 0.05""",
)

scenario(
    "averages are rounded half up",
    "\n".join([HEADER, "2024-05-01,x,P,1,0.01", "2024-05-02,x,P,1,0.02", "2024-05-03,y,P,3,0.01", "2024-05-04,y,P,1,0.01"]) + "\n",
    """rows: 4 (skipped 0)
revenue: 0.07
-- regions --
x: 2 orders, revenue 0.03, avg 0.02
y: 2 orders, revenue 0.04, avg 0.02
-- months --
2024-05: 0.07
-- top products --
1. P 0.07""",
)

scenario(
    "malformed rows are skipped and counted, blank lines are not rows",
    "\n".join(
        [
            HEADER,
            "2024-01-01,n,A,1,1.00",
            "2024-01-02,n,A,0,1.00",
            "2024-01-03,n,A,-2,1.00",
            "2024-01-04,n,A,1,1.001",
            "2024-01-05,n,A,1",
            "2024-1-6,n,A,1,1.00",
            "2024-01-07,n,A,1,",
            "",
            "2024-01-08,n,A,1,.5",
            "2024-01-09,n,A,1,1.5.0",
            "2024-01-10,n,B,2,0.5",
        ]
    )
    + "\n",
    """rows: 2 (skipped 8)
revenue: 2.00
-- regions --
n: 2 orders, revenue 2.00, avg 1.00
-- months --
2024-01: 2.00
-- top products --
1. A 1.00
2. B 1.00""",
)

scenario(
    "no data rows",
    HEADER + "\n",
    """rows: 0 (skipped 0)
revenue: 0.00
-- regions --
-- months --
-- top products --""",
)
scenario(
    "an empty file",
    "",
    """rows: 0 (skipped 0)
revenue: 0.00
-- regions --
-- months --
-- top products --""",
)

scenario(
    "only the top three products, ties by name",
    "\n".join([HEADER, "2024-02-01,r,Z,1,1.00", "2024-02-01,r,M,1,1.00", "2024-02-01,r,B,1,1.00", "2024-02-01,r,A,1,0.50"]) + "\n",
    """rows: 4 (skipped 0)
revenue: 3.50
-- regions --
r: 4 orders, revenue 3.50, avg 0.88
-- months --
2024-02: 3.50
-- top products --
1. B 1.00
2. M 1.00
3. Z 1.00""",
)


@test("an unreadable file is reported")
def t_missing():
    with Workdir() as w:
        out = run_ok([w.p("nope.csv")])
        check(out.strip().startswith("error: cannot read"), "want 'error: cannot read ...', got %r" % out)


main("f04-sales-report")
