#!/usr/bin/env python3
"""Writes the generated end of compiler/std/fixint.sq: one width marker type for each of 1 to 256 bits with its `BitWidth` impl,
and the aliases `U<n>` and `I<n>` (but for the widths the language has as types of its own: 8, 16, 32 and 64, which are
`fixint.Bits[fixint.Bit8, fixint.Un]` and so on). `python gen_fixint.py` rewrites the file in place, `--check` only compares."""
import sys, os

HERE = os.path.dirname(os.path.abspath(__file__))
PATH = os.path.normpath(os.path.join(HERE, "..", "..", "..", "std", "fixint.sq"))
BEGIN = "// BEGIN GENERATED (compiler/tests/fixint/tools/gen_fixint.py)\n"
END = "// END GENERATED\n"
OWN = {8, 16, 32, 64}


def block():
    out = [BEGIN]
    for n in range(1, 257):
        out.append(f"pub struct Bit{n}{{}}\n")
        out.append(f"impl BitWidth for fixint.Bit{n}{{\nfn bits()->Int{{\n{n}\n}}\n}}\n")
    for n in range(1, 257):
        if n in OWN:
            continue
        out.append(f"pub type U{n}=fixint.Bits[fixint.Bit{n},fixint.Un]\n")
        out.append(f"pub type I{n}=fixint.Bits[fixint.Bit{n},fixint.Sg]\n")
    out.append(END)
    return "".join(out)


def main():
    text = open(PATH, encoding="utf-8", newline="").read()
    a = text.index(BEGIN)
    b = text.index(END) + len(END)
    new = text[:a] + block() + text[b:]
    if "--check" in sys.argv:
        if new != text:
            print("compiler/std/fixint.sq is not what gen_fixint.py writes")
            sys.exit(1)
        return
    if new != text:
        open(PATH, "w", encoding="utf-8", newline="").write(new)


main()
