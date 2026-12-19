#!/usr/bin/env python3
"""Writes `t0.txt` (the golden lines of the font-free test T0 of the Arabic shaper) from the Unicode Character Database 16.0.0 in `SIQ_UCD=dir`
(ArabicShaping.txt, UnicodeData.txt, PropList.txt), by a reader of the rules that shares no code with `std.shape_ar`: the joining form of each of 66 code
point sequences by the rules of chapter 9 of the standard, and the order of the marks by the steps of UAX #53 (shadda to the front, then the modifier
combining marks of class 230, then of class 220, in front of it; the marks of a run in canonical order first). One line per sequence:
`id|code points in hex|form of each character (none isol init medi fina)|the marks in the order AMTRA gives, in hex`.
    python gen_t0.py            write t0.txt beside src/
    python gen_t0.py --check    print it (the test compares it with t0.txt)
Exits with status 77 when the files are not there."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "unicode", "tools"))
import gen_arabic  # noqa: E402

SAMPLES = """0628|0628 0628|0628 0628 0628|0627|0628 0627|0627 0628|062F 0628 062F|0631 0648 0632|0628 0621 0628|0633 0645|0643 062A 0627 0628|0645 0631 062D 0628 0627|0627 0644 0644 0647
0644 0627|0628 0644 0627|0627 0644 0627|0628 0644 0627 0628|0644 0622|0644 0623|0644 0625|0644 064E 0627|0644 0651 064E 0627|0644 0644 0627|0644 200C 0627|0644 200D 0627
200D 0628|0628 200D|200D 0628 200D|0628 200C 0628|0627 200D 0628|0628 064E 0628|0628 064E 0651 0628|0628 0651 064E 0628|0628 064F 0651|0628 0651 064B 0627|0628 064B 0651 0627
0628 064E 0654|0628 0654 064E|0628 0650 0651 0655|0628 0653|0640 0628 0640|0628 0640 0628|0640|067E 0686 0698 06AF|06A9 06CC|06CC 0628|06C1 06C1 06C1|06BE 06BE 06BE
0628 06D2|0628 06BA|06C6 0695 06B5|06C0|0628 06CE 0628|0628 06CD|0628 06CC 0654|064A 0654|0627 0653|0627 0670 0653|0628 0661 0662|0628 0020 0628|00A0 064E|25CC 064E
0628 034F 064E|0628 0654 034F 064F|0712 0713|07CB 07CB 07CB"""


def main():
    jt, jg = gen_arabic.ucd_table()
    d = os.environ["SIQ_UCD"]
    ccc = {}
    for line in open(os.path.join(d, "UnicodeData.txt"), encoding="utf-8"):
        x = line.split(";")
        if x[3] != "0":
            ccc[int(x[0], 16)] = int(x[3])
    mcm = set()
    for line in open(os.path.join(d, "PropList.txt"), encoding="utf-8"):
        line = line.split("#")[0].strip()
        if line.endswith("Modifier_Combining_Mark"):
            r = line.split(";")[0].strip().split("..")
            for c in range(int(r[0], 16), int(r[-1], 16) + 1):
                mcm.add(c)
    seqs = [[int(h, 16) for h in s.split()] for s in SAMPLES.replace("\n", "|").split("|")]
    assert len(seqs) == 66, len(seqs)
    out = []
    for n, cs in enumerate(seqs, 1):
        types = [jt[c] for c in cs]
        idx = [i for i, t in enumerate(types) if t != "T"]
        forms = ["none"] * len(cs)
        for k, i in enumerate(idx):
            t = types[i]
            if cs[i] == 0x200D or t == "U":
                continue
            before = types[idx[k - 1]] if k > 0 else "U"
            after = types[idx[k + 1]] if k + 1 < len(idx) else "U"
            jp = before in "LDC" and t in "RDC"
            jn = after in "RDC" and t in "LDC"
            if t == "R":
                forms[i] = "fina" if jp else "isol"
            elif t == "L":
                forms[i] = "init" if jn else "isol"
            else:
                forms[i] = {(1, 1): "medi", (1, 0): "fina", (0, 1): "init", (0, 0): "isol"}[(int(jp), int(jn))]
        # the marks: each maximal run of non-starters
        res = []
        i = 0
        while i < len(cs):
            if ccc.get(cs[i], 0) == 0:
                res.append(cs[i])
                i += 1
                continue
            j = i
            while j < len(cs) and ccc.get(cs[j], 0) != 0:
                j += 1
            run = sorted(cs[i:j], key=lambda c: ccc[c])  # stable: canonical order
            run = [c for c in run if c == 0x651] + [c for c in run if c != 0x651]
            for cc in (230, 220):
                p = next((k for k, c in enumerate(run) if ccc[c] == cc), None)
                if p is not None:
                    q = p
                    while q < len(run) and ccc[run[q]] == cc and run[q] in mcm:
                        q += 1
                    run = run[p:q] + run[:p] + run[q:]
            res += run
            i = j
        out.append("%d|%s|%s|%s" % (n, " ".join("%04X" % c for c in cs), " ".join(forms), " ".join("%04X" % c for c in res)))
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    text = main()
    if "--check" in sys.argv:
        sys.stdout.write(text)
    else:
        open(os.path.join(HERE, "..", "t0.txt"), "w", encoding="utf-8", newline="\n").write(text)
