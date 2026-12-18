#!/usr/bin/env python3
"""Reads an `objdump -d --no-show-raw-insn` listing of a program built with `siq build -g` and reports, for every function whose symbol starts with a prefix
(default `mlkem.`), its size, its conditional jumps and the instructions that matter for constant time: `div` and `idiv` (a division whose time depends on the
operands), `cmov`, `imul`. A function ends at the first `int3` of the padding after it (the listing has no sizes). Item 9.444 uses it on `std.mlkem` (Linux build, read in WSL):

    siq build -g --target linux prog.sq -o prog_linux
    objdump -d --no-show-raw-insn prog_linux > prog.dis
    python compiler/tests/tools/scan_machine_code.py prog.dis [prefix]

The exit status is 1 when a function of the prefix has a `div` or an `idiv`. It does not decide whether a branch depends on a secret: that is the reading of the listing (9.158 is the check on SIR).
"""
import re
import sys


def main():
    path = sys.argv[1]
    prefix = sys.argv[2] if len(sys.argv) > 2 else "mlkem."
    funcs = {}
    cur = None
    done = False
    for line in open(path, encoding="utf-8", errors="replace"):
        m = re.match(r"^[0-9a-f]+ <(.*)>:", line)
        if m:
            cur = m.group(1)
            funcs[cur] = []
            done = False
            continue
        if cur and "\t" in line and not done:
            ins = line.split("\t", 1)[1].strip()
            if ins.startswith("int3"):
                done = True
                continue
            funcs[cur].append(ins)
    bad = 0
    print("%-34s %6s %5s %6s %5s %5s" % ("function", "insns", "jcc", "div", "cmov", "imul"))
    for name in sorted(funcs):
        if not name.startswith(prefix):
            continue
        ins = funcs[name]
        div = sum(1 for i in ins if re.match(r"i?div", i))
        jcc = sum(1 for i in ins if re.match(r"j(?!mp)", i))
        cmov = sum(1 for i in ins if i.startswith("cmov"))
        imul = sum(1 for i in ins if i.startswith("imul"))
        bad += div
        print("%-34s %6d %5d %6d %5d %5d" % (name, len(ins), jcc, div, cmov, imul))
    print("div or idiv in the functions of %s: %d" % (prefix, bad))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
