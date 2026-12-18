#!/usr/bin/env python3
"""Makes `src/main.sq` and `expected_bits.txt` of the bit operations of the integer types (7.14: popcount, leading_zeros, trailing_zeros,
rotate_left, rotate_right, byte_swap, reverse_bits and the complement `~`).

The program prints one digest line per type and operation, over the same patterns that this script builds (every single bit and its complement,
the landmarks of every width, 400 draws of a fixed generator). The expected lines come from the model below, which is plain Python integers,
not the library: `python tools/gen_bits.py` writes both files, `--check` says whether they are current."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
M64 = (1 << 64) - 1
TYPES = [("Int", 64, True), ("I8", 8, True), ("I16", 16, True), ("I32", 32, True), ("U8", 8, False), ("U16", 16, False), ("U32", 32, False), ("U64", 64, False)]
SHIFTS = [0, 1, 3, 7, 8, 13, 31, 32, 33, 63, 64, 65, -1, -5, -64, 1000]
N_RANDOM = 400


def patterns():
    out = []
    for i in range(64):
        out.append((1 << i) & M64)
        out.append((~(1 << i)) & M64)
    out += [0, 1, 2, 3, 0xFF, 0xFFFF, 0xFFFFFFFF, 0x7F, 0x7FFF, 0x7FFFFFFF, 0x7FFFFFFFFFFFFFFF, M64, 0x80, 0x8000, 0x80000000, 0x0123456789ABCDEF]
    x = 12345
    for _ in range(N_RANDOM):
        x = (x * 6364136223846793005 + 1442695040888963407) & M64
        hi = (x >> 32) & 0xFFFFFFFF
        x = (x * 6364136223846793005 + 1442695040888963407) & M64
        lo = (x >> 32) & 0xFFFFFFFF
        out.append(hi << 32 | lo)
    return out


def digest(values):
    h1 = h2 = 0
    for v in values:
        v &= M64
        w = (v & 0xFFFFFFFF) ^ (((v >> 32) & 0xFFFFFFFF) * 31)
        h1 = (h1 * 1000003 + w + 1) % 2147483647
        h2 = (h2 * 998244353 + w + 7) % 2147483629
    return len(values), h1, h2


def rotl(u, n, w):
    k = n % w
    return ((u << k) | (u >> (w - k))) & ((1 << w) - 1) if k else u


def bswap(u, w):
    return int.from_bytes(u.to_bytes(w // 8, "little"), "big")


def rev(u, w):
    return int(format(u, "0%db" % w)[::-1], 2)


def lz(u, w):
    return w - u.bit_length()


def tz(u, w):
    return w if u == 0 else (u & -u).bit_length() - 1


def model(w):
    mask = (1 << w) - 1
    us = [p & mask for p in patterns()]
    res = {
        "popcount": [bin(u).count("1") for u in us],
        "leading_zeros": [lz(u, w) for u in us],
        "trailing_zeros": [tz(u, w) for u in us],
        "byte_swap": [bswap(u, w) for u in us],
        "reverse_bits": [rev(u, w) for u in us],
        "complement": [(~u) & mask for u in us],
        "rotate_left": [rotl(u, n, w) for u in us for n in SHIFTS],
        "rotate_right": [rotl(u, -n, w) for u in us for n in SHIFTS],
    }
    return res


OPS = ["popcount", "leading_zeros", "trailing_zeros", "byte_swap", "reverse_bits", "complement", "rotate_left", "rotate_right"]


def expected():
    lines = []
    for t, w, _ in TYPES:
        m = model(w)
        for op in OPS:
            n, h1, h2 = digest(m[op])
            lines.append("%s %s %d %d %d" % (t, op, n, h1, h2))
    return "\n".join(lines) + "\n"


HEAD = '''// The digests of the bit operations of the integer types (7.14), the lines of `expected_bits.txt`, made by `tools/gen_bits.py` from a model in plain
// Python integers. Generated: change the script, not this file. The same lines on the interpreter, natively, on wasm and under qemu; natively also with
// the argument `soft`, which switches the optional CPU instructions off (`crypto.use_hardware(false)`: `popcnt` on x86-64) before anything is computed.
use std.crypto
struct Dg{
n:Int
h1:Int
h2:Int
}
fn dg_add(mut d:Dg,v:Int){
let w=(v&0xFFFFFFFF)^(((v>>32)&0xFFFFFFFF)*31)
d.h1=(d.h1*1000003+w+1)%2147483647
d.h2=(d.h2*998244353+w+7)%2147483629
d.n+=1
}
fn patterns()->List[Int]{
var out:List[Int]=[]
for i in 0..64{
out.push(1<<i)
out.push(~(1<<i))
}
for p in [0,1,2,3,0xFF,0xFFFF,0xFFFFFFFF,0x7F,0x7FFF,0x7FFFFFFF,0x7FFFFFFFFFFFFFFF,-1,0x80,0x8000,0x80000000,0x0123456789ABCDEF]{
out.push(p)
}
var x=12345
for _ in 0..%(n)d{
x=x.wrap_mul(6364136223846793005).wrap_add(1442695040888963407)
let hi=(x>>32)&0xFFFFFFFF
x=x.wrap_mul(6364136223846793005).wrap_add(1442695040888963407)
let lo=(x>>32)&0xFFFFFFFF
out.push((hi<<32)|lo)
}
out
}
const SHIFTS:List[Int]=%(shifts)s
fn line(t:Str,op:Str,d:Dg){
print("{t} {op} {d.n} {d.h1} {d.h2}")
}
fn mk_u64(p:Int)->U64{
if p<0{
return(p&0x7FFFFFFFFFFFFFFF).to[U64]()+9223372036854775808
}
p.to[U64]()
}
fn pat_u64(x:U64)->Int{
if x>=9223372036854775808{
return(x&0x7FFFFFFFFFFFFFFF).to[Int]()-9223372036854775807-1
}
x.to[Int]()
}
'''


def type_block(t, w, signed):
    mask = (1 << w) - 1
    if t == "Int":
        mk, pat = "p", (lambda e: e)
    elif t == "U64":
        mk, pat = "mk_u64(p)", (lambda e: "pat_u64(%s)" % e)
    elif signed:
        mk = "(if (p&%d)>=%d{(p&%d)-%d}else{p&%d}).to[%s]()" % (mask, 1 << (w - 1), mask, 1 << w, mask, t)
        pat = lambda e: "(%s).to[Int]()&%d" % (e, mask)
    else:
        mk, pat = "(p&%d).to[%s]()" % (mask, t), (lambda e: "(%s).to[Int]()" % e)
    s = "fn run_%s(ps:List[Int]){\n" % t.lower()
    for op in OPS:
        s += "var d_%s=Dg{n:0,h1:0,h2:0}\n" % op
    s += "for p in ps{\nlet x:%s=%s\n" % (t, mk)
    for op in ("popcount", "leading_zeros", "trailing_zeros"):
        s += "dg_add(mut d_%s,x.%s())\n" % (op, op)
    for op, e in (("byte_swap", "x.byte_swap()"), ("reverse_bits", "x.reverse_bits()"), ("complement", "~x")):
        s += "dg_add(mut d_%s,%s)\n" % (op, pat(e))
    s += "for n in SHIFTS{\n"
    for op in ("rotate_left", "rotate_right"):
        s += "dg_add(mut d_%s,%s)\n" % (op, pat("x.%s(n)" % op))
    s += "}\n}\n"
    for op in OPS:
        s += 'line("%s","%s",d_%s)\n' % (t, op, op)
    s += "}\n"
    return s


def main_sq():
    out = HEAD.replace("%(n)d", str(N_RANDOM)).replace("%(shifts)s", "[" + ",".join(str(n) for n in SHIFTS) + "]")
    for t, w, signed in TYPES:
        out += type_block(t, w, signed)
    out += "fn main(){\nlet ps=patterns()\n"
    for t, _, _ in TYPES:
        out += "run_%s(ps)\n" % t.lower()
    out += "}\n"
    return out


def main():
    files = {os.path.join(ROOT, "src", "main.sq"): main_sq(), os.path.join(ROOT, "expected_bits.txt"): expected()}
    if "--check" in sys.argv:
        ok = True
        for p, text in files.items():
            have = open(p, encoding="utf-8", newline="").read().replace("\r\n", "\n") if os.path.exists(p) else None
            if have != text:
                print("not current:", p)
                ok = False
        print("files are current" if ok else "files differ")
        sys.exit(0 if ok else 1)
    for p, text in files.items():
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        print("wrote", p)


if __name__ == "__main__":
    main()
