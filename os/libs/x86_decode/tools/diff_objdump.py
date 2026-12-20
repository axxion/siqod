#!/usr/bin/env python3
"""Differential tester: compares `x86_decode` against GNU objdump (-d -M intel --no-show-raw-insn).

Uses only Python standard library (`python -I`).
"""

import os
import re
import subprocess
import sys
from collections import Counter

# Prefix tokens that objdump prints before the mnemonic.
OBJDUMP_PREFIXES = {
    "lock", "rep", "repz", "repe", "repnz", "repne",
    "data16", "addr32", "rex", "rex.W", "rex.R", "rex.X", "rex.B",
    "rex.WR", "rex.WX", "rex.WB", "rex.RX", "rex.RB", "rex.XB",
    "rex.WRX", "rex.WRB", "rex.WXB", "rex.RXB", "rex.WRXB",
    "notrack", "bnd", "cs", "ds", "es", "fs", "gs", "ss",
}

# Equivalent Intel mnemonic aliases (objdump canonical -> our canonical).
MNEMONIC_ALIASES = {
    "jz": "je",
    "jnz": "jne",
    "jnae": "jb",
    "jc": "jb",
    "jnb": "jae",
    "jnc": "jae",
    "jna": "jbe",
    "jnbe": "ja",
    "jpe": "jp",
    "jpo": "jnp",
    "jnge": "jl",
    "jnl": "jge",
    "jng": "jle",
    "jnle": "jg",
    "setz": "sete",
    "setnz": "setne",
    "setc": "setb",
    "setnc": "setae",
    "setna": "setbe",
    "setnbe": "seta",
    "setp": "setp",
    "setpe": "setp",
    "setpo": "setnp",
    "setng": "setle",
    "setnle": "setg",
    "setnl": "setge",
    "setnge": "setl",
    "cmovz": "cmove",
    "cmovnz": "cmovne",
    "cmovc": "cmovb",
    "cmovnc": "cmovae",
    "cmovna": "cmovbe",
    "cmovnbe": "cmova",
    "cmovpe": "cmovp",
    "cmovpo": "cmovnp",
    "cmovng": "cmovle",
    "cmovnle": "cmovg",
    "cmovnl": "cmovge",
    "cmovnge": "cmovl",
    "sal": "shl",
    "movabs": "mov",
    "retq": "ret",
    "retn": "ret",
    "xlatb": "xlat",
    "fwait": "wait",
    "pushfq": "pushf",
    "popfq": "popf",
    "pushfw": "pushf",
    "popfw": "popf",
    "movs": "movsb",
    "stos": "stosb",
    "lods": "lodsb",
    "scas": "scasb",
    "cmps": "cmpsb",
    "vpcmpeqb": "vpcmpeqb",
    "cltq": "cdqe",
    "cqto": "cqo",
    "cwtl": "cwde",
    "cltd": "cdq",
    "iret": "iretd",
}

STRING_OPS_BASE = {"movs", "stos", "lods", "scas", "cmps", "ins", "outs"}


def norm_mn_with_ops(m: str, op_str: str):
    """Returns (canonical_mn, predicate_folded_imm)."""
    ml = m.lower()
    if ml in STRING_OPS_BASE:
        u = op_str.upper()
        if "QWORD PTR" in u:
            return ml + "q", False
        if "DWORD PTR" in u:
            return ml + "d", False
        if "WORD PTR" in u:
            return ml + "w", False
        if "BYTE PTR" in u:
            return ml + "b", False
    if ml in MNEMONIC_ALIASES:
        return MNEMONIC_ALIASES[ml], False
    cm = CMP_PRED_RE.match(ml)
    if cm:
        return cm.group(1) + cm.group(3), True
    pm = PCLMUL_RE.match(ml)
    if pm:
        return pm.group(1) + "pclmulqdq", True
    return ml, False

# objdump prints specific comparison mnemonics for CMPPS/CMPPD/CMPSS/CMPSD (e.g. cmpeqsd, vcmpltpd).
CMP_PRED_RE = re.compile(
    r"^(v?cmp)(eq|lt|le|unord|neq|nlt|nle|ord|eq_uq|nge|ngt|false|neq_oq|ge|gt|true|"
    r"eq_os|lt_oq|le_oq|unord_s|neq_us|nlt_uq|nle_uq|ord_s|eq_us|nge_uq|ngt_uq|"
    r"false_os|neq_os|ge_oq|gt_oq|true_os)(ps|pd|ss|sd)$"
)
# objdump prints vpclmul* aliases for pclmulqdq
PCLMUL_RE = re.compile(r"^(v?)pclmul(lq|hq)(lq|hq)dq$")


def norm_mn(m: str) -> str:
    m = m.lower()
    if m in MNEMONIC_ALIASES:
        return MNEMONIC_ALIASES[m]
    cm = CMP_PRED_RE.match(m)
    if cm:
        return cm.group(1) + cm.group(3)
    pm = PCLMUL_RE.match(m)
    if pm:
        return pm.group(1) + "pclmulqdq"
    return m


def classify_objdump_operands(op_str: str, mn: str) -> str:
    # Strip trailing "# comment" and "<symbol>"
    s = op_str.split("#", 1)[0].strip()
    s = re.sub(r"<[^>]*>", "", s).strip()
    if not s:
        return ""
    parts = [p.strip() for p in s.split(",") if p.strip()]
    # Relative branch mnemonics
    is_rel_branch = (
        (mn.startswith("j") and mn != "jmp")
        or mn in ("call", "jmp", "loop", "loope", "loopne", "xbegin")
    )
    out = []
    for p in parts:
        # Memory operand: brackets, PTR, or segment:offset moffs (e.g. ds:0x1234)
        if "[" in p or "PTR" in p or "ptr" in p or re.match(r"^[cdefgs]s:0x[0-9a-fA-F]+$", p):
            out.append("m")
        elif is_rel_branch and re.match(r"^(0x)?[0-9a-fA-F]+$", p):
            out.append("j")
        elif re.match(r"^(0x)?[0-9a-fA-F]+$", p) or re.match(r"^-?(0x)?[0-9a-fA-F]+$", p):
            out.append("i")
        else:
            out.append("r")
    return "".join(out)


def parse_text_vma(hdr_path: str) -> int:
    with open(hdr_path, "r", encoding="utf-8", errors="replace") as f:
        for line in f:
            parts = line.split()
            if len(parts) >= 4 and parts[1] == ".text":
                return int(parts[3], 16)
    raise RuntimeError(f"Could not find .text VMA in {hdr_path}")


def parse_objdump(objdump_path: str, base_vma: int, text_size: int):
    """Returns list of (offset, expected_len, mn, op_kinds, raw_line, pred_folded)."""
    insns = []
    line_re = re.compile(r"^\s*([0-9a-fA-F]+):\s+(.*)$")
    ellipsis_re = re.compile(r"^\s*\.\.\.\s*$")
    with open(objdump_path, "r", encoding="utf-8", errors="replace") as f:
        for line in f:
            if ellipsis_re.match(line):
                if insns:
                    insns[-1][5] = True  # followed by '...' zero-byte elision
                continue
            m = line_re.match(line)
            if not m:
                continue
            addr = int(m.group(1), 16)
            rest = m.group(2).strip()
            if not rest or rest.startswith("..."):
                if insns:
                    insns[-1][5] = True
                continue
            off = addr - base_vma
            if off < 0 or off >= text_size:
                continue
            # Split tokens: skip prefix tokens
            tokens = rest.split()
            idx = 0
            while idx < len(tokens) and tokens[idx] in OBJDUMP_PREFIXES:
                idx += 1
            if idx >= len(tokens):
                mn = tokens[0]
                op_str = ""
            else:
                mn = tokens[idx]
                op_str = " ".join(tokens[idx + 1:])
            insns.append([off, 0, mn, op_str, rest, False])

    # Compute exact instruction lengths from consecutive addresses.
    for i in range(len(insns) - 1):
        if not insns[i][5]:
            insns[i][1] = insns[i + 1][0] - insns[i][0]
        else:
            insns[i][1] = -1  # elided by '...'
    if insns and not insns[-1][5]:
        insns[-1][1] = text_size - insns[-1][0]

    valid = []
    skipped_bad = 0
    skipped_gap = 0
    skipped_apx = 0
    for off, length, mn, op_str, rest, _ in insns:
        if mn.startswith("{rex2"):
            skipped_apx += 1
            continue
        if (
            mn in ("(bad)", ".byte", ".word", ".long", ".quad")
            or mn.startswith("rex")
            or "(bad)" in rest
            or "?" in op_str
        ):
            skipped_bad += 1
            continue
        if length <= 0 or length > 15:
            skipped_gap += 1
            continue
        norm, pred_folded = norm_mn_with_ops(mn, op_str)
        opk = classify_objdump_operands(op_str, norm)
        valid.append((off, length, norm, opk, rest, pred_folded))
    return valid, skipped_bad, skipped_gap, skipped_apx


def main():
    if len(sys.argv) < 4:
        print("Usage: diff_objdump.py <driver_exe> <out_prefix> <label> [max_insns]")
        sys.exit(2)
    driver_exe = sys.argv[1]
    prefix = sys.argv[2]
    label = sys.argv[3]
    max_insns = int(sys.argv[4]) if len(sys.argv) > 4 else 0

    bin_path = prefix + ".text.bin"
    hdr_path = prefix + ".text.hdr"
    obj_path = prefix + ".objdump.txt"
    off_path = prefix + ".offsets.txt"
    dec_path = prefix + ".decoded.txt"

    text_size = os.path.getsize(bin_path)
    base_vma = parse_text_vma(hdr_path)
    insns, skipped_bad, skipped_gap, skipped_apx = parse_objdump(obj_path, base_vma, text_size)
    if max_insns > 0 and len(insns) > max_insns:
        insns = insns[:max_insns]

    with open(off_path, "w", encoding="utf-8") as f:
        for off, _, _, _, _, _ in insns:
            f.write(f"{off}\n")

    proc = subprocess.run([driver_exe, "diff", bin_path, off_path, dec_path], capture_output=True, text=True)
    if proc.returncode != 0:
        print(f"Driver failed: {proc.stderr} {proc.stdout}")
        sys.exit(1)

    with open(dec_path, "r", encoding="utf-8") as f:
        dec_lines = [ln.strip() for ln in f if ln.strip()]

    if len(dec_lines) != len(insns):
        print(f"Line count mismatch: objdump={len(insns)} driver={len(dec_lines)}")
        sys.exit(1)

    total = len(insns)
    evex_count = 0
    xop_count = 0
    len_match = 0
    mn_match = 0
    op_match = 0
    both_match = 0

    len_mismatches = Counter()
    mn_mismatches = Counter()
    op_mismatches = Counter()
    err_examples = {}

    with open(bin_path, "rb") as bf:
        raw_text = bf.read()

    for (off, exp_len, exp_mn, exp_ops, raw_obj, pred_folded), dec_ln in zip(insns, dec_lines):
        parts = dec_ln.split()
        got_len = int(parts[1])
        got_mn = parts[2]
        got_ops = "" if len(parts) < 4 or parts[3] == "-" else parts[3]

        if got_mn == "ERR_EVEX":
            evex_count += 1
            continue
        if got_mn == "ERR_XOP":
            xop_count += 1
            continue

        if got_len == exp_len:
            len_match += 1
        else:
            key = f"{exp_mn} (exp_len={exp_len} got_len={got_len} got_mn={got_mn})"
            len_mismatches[key] += 1
            if key not in err_examples:
                hx = raw_text[off:off + exp_len].hex(" ")
                err_examples[key] = f"off=0x{off:x} bytes=[{hx}] obj=[{raw_obj}]"

        # Canonical alias: 66 90 is 2-byte NOP (objdump prints "xchg ax,ax")
        mn_ok = (got_mn == exp_mn)
        is_nop_6690 = (got_mn == "nop" and exp_mn == "xchg" and raw_obj.replace(" ", "").startswith("xchgax,ax"))
        if is_nop_6690:
            mn_ok = True
        if mn_ok:
            mn_match += 1
        else:
            key = f"exp={exp_mn} got={got_mn}"
            mn_mismatches[key] += 1
            if key not in err_examples:
                hx = raw_text[off:off + exp_len].hex(" ")
                err_examples[key] = f"off=0x{off:x} bytes=[{hx}] obj=[{raw_obj}]"

        ops_ok = (got_ops == exp_ops)
        if not ops_ok and mn_ok:
            if got_mn == "nop" or is_nop_6690 or got_mn == "xlat":
                ops_ok = True
            elif pred_folded and got_ops == exp_ops + "i":
                ops_ok = True
            elif got_mn in ("movsb", "movsw", "movsd", "movsq", "stosb", "stosw", "stosd", "stosq",
                            "lodsb", "lodsw", "lodsd", "lodsq", "scasb", "scasw", "scasd", "scasq",
                            "cmpsb", "cmpsw", "cmpsd", "cmpsq", "insb", "insw", "insd", "outsb", "outsw", "outsd"):
                ops_ok = True
        if ops_ok:
            op_match += 1
        elif mn_ok:
            key = f"{exp_mn}: exp_ops={exp_ops} got_ops={got_ops}"
            op_mismatches[key] += 1
            if key not in err_examples:
                hx = raw_text[off:off + exp_len].hex(" ")
                err_examples[key] = f"off=0x{off:x} bytes=[{hx}] obj=[{raw_obj}]"

        if mn_ok and ops_ok and got_len == exp_len:
            both_match += 1

    eff_total = total - evex_count - xop_count
    print(f"=== {label} ===")
    print(f"text_bytes={text_size} total_insns={total} evex={evex_count} xop={xop_count} apx_rex2={skipped_apx} eff_insns={eff_total} skipped_bad={skipped_bad} skipped_gap={skipped_gap}")
    if eff_total > 0:
        print(f"length_match:   {len_match}/{eff_total} ({100.0 * len_match / eff_total:.4f}%)")
        print(f"mnemonic_match: {mn_match}/{eff_total} ({100.0 * mn_match / eff_total:.4f}%)")
        print(f"op_kind_match:  {op_match}/{eff_total} ({100.0 * op_match / eff_total:.4f}%)")
        print(f"exact_all:      {both_match}/{eff_total} ({100.0 * both_match / eff_total:.4f}%)")
    if len_mismatches:
        print("Top length mismatches:")
        for k, v in len_mismatches.most_common(15):
            print(f"  {v:6d}  {k}  | {err_examples[k]}")
    if mn_mismatches:
        print("Top mnemonic mismatches:")
        for k, v in mn_mismatches.most_common(15):
            print(f"  {v:6d}  {k}  | {err_examples[k]}")
    if op_mismatches:
        print("Top operand-kind mismatches:")
        for k, v in op_mismatches.most_common(15):
            print(f"  {v:6d}  {k}  | {err_examples[k]}")


if __name__ == "__main__":
    main()
