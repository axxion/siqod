#!/usr/bin/env python3
"""The independent model of `std.fixint`: plain Python integers and explicit masks, nothing shared with the Siqod library.

It writes the lines `src/main.sq` prints (the same widths, the same vectors from the same generator, the same digests), so
`expected.txt` is what Python says and the library has to agree with it bit for bit. A number of `n` bits is held as its
pattern `p`, `0 <= p < 2^n`; the value of a signed type is `p - 2^n` when bit `n - 1` is set. Division truncates toward zero.
"""
import sys

M64 = (1 << 64) - 1
PRIME = 1099511628211
BASIS = 14695981039346656037

WIDTHS = [1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 24, 31, 32, 33, 48, 63, 64, 65, 100, 127, 128, 129, 192, 255, 256]


def rnd(s):
    s = (s * 6364136223846793005 + 1442695040888963407) & M64
    return s, (s >> 33) & 0x7FFFFFFF


class Book:
    def __init__(self):
        self.names = []
        self.h = {}
        self.n = {}

    def put(self, name, tok):
        if name not in self.h:
            self.names.append(name)
            self.h[name] = BASIS
            self.n[name] = 0
        h = self.h[name]
        for c in tok.encode("ascii"):
            h = ((h ^ c) * PRIME) & M64
        h = ((h ^ 44) * PRIME) & M64
        self.h[name] = h
        self.n[name] += 1


def shifts(n):
    out = []
    for k in [0, 1, 2, 3, 7, n - 1, n, n + 1, 63, 64, 65]:
        if k >= 0 and k not in out:
            out.append(k)
    return out


def check_type(n, sg, s, random, full):
    mask = (1 << n) - 1
    tag = ("I" if sg else "U") + str(n)
    hexw = (n + 3) // 4

    def val(p):
        return p - (1 << n) if sg and (p >> (n - 1)) & 1 else p

    def hexs(p):
        return format(p, "x").zfill(hexw)

    lo = -(1 << (n - 1)) if sg else 0
    hi = (1 << (n - 1)) - 1 if sg else mask

    def fits(v):
        return lo <= v <= hi

    def clamp(v):
        return max(lo, min(hi, v))

    def opt(v):
        return hexs(v & mask) if fits(v) else "none"

    def val_at(p, width, signed):
        # the number the pattern `p` of `width` bits is, as a signed or unsigned type
        return p - (1 << width) if signed and (p >> (width - 1)) & 1 else p

    def tdiv(a, b):
        q = abs(a) // abs(b)
        return -q if (a < 0) != (b < 0) else q

    b = Book()
    # the vectors
    vs = []
    if n <= 4 or (full and n <= 8):
        vs = list(range(1 << n))
    else:
        top = 1 << (n - 1)
        vs = [0, 1, mask, top, mask ^ top]
        k = (n + 7) // 8
        for _ in range(random):
            raw = []
            for _j in range(k):
                s, r = rnd(s)
                raw.append((r >> 7) & 255)
            vs.append(int.from_bytes(bytes(raw), "little") & mask)
    for x in vs:
        vx = val(x)
        b.put("neg_wrap", hexs((-vx) & mask))
        b.put("neg_checked", opt(-vx))
        b.put("not", hexs(mask ^ x))
        b.put("count_ones", str(bin(x).count("1")))
        b.put("leading_zeros", str(n - x.bit_length()))
        b.put("trailing_zeros", str(n if x == 0 else (x & -x).bit_length() - 1))
        b.put("bin", format(x, "b").zfill(n))
        b.put("hex", hexs(x))
        b.put("dec", str(vx))
        b.put("as_unsigned", str(x))
        b.put("as_signed", str(val_at(x, n, True)))
        # zext/sext/ext to 256 bits keep the sign of the type
        zp = x
        b.put("zext256", str(val_at(zp, 256, sg)))
        sp = (x - (1 << n) if (x >> (n - 1)) & 1 else x) & ((1 << 256) - 1)
        b.put("sext256", str(val_at(sp, 256, sg)))
        b.put("ext256", str(val_at(sp if sg else zp, 256, sg)))
        b.put("trunc1", format(x & 1, "x"))
        if n >= 4:
            b.put("trunc4", format(x & 15, "x"))
            for lo_ in range(n - 3):
                b.put("slice4", format((x >> lo_) & 15, "x"))
            b.put("slice1", format((x >> (n - 1)) & 1, "x"))
        kb = (n + 7) // 8
        b.put("le_bytes", x.to_bytes(kb, "little").hex())
        b.put("be_bytes", x.to_bytes(kb, "big").hex())
        b.put("from_le", hexs(x))
        b.put("from_be", hexs(x))
        raw_ = val_at(x & M64, 64, True) if n >= 64 else vx
        b.put("try_of_raw", hexs(raw_ & mask) if fits(raw_) else "none")
        i64 = -(1 << 63) <= vx < (1 << 63)
        b.put("to_int", str(vx) if i64 else "none")
        raw64 = val_at(x & M64, 64, True) if n >= 64 else vx
        b.put("raw", str(raw64))
        b.put("parse_dec", hexs(x))
        b.put("parse_hex", hexs(x))
        b.put("parse_bin", hexs(x))
        b.put("bits", "".join(str((x >> i) & 1) for i in range(n)))
        b.put("with_bit0", hexs(x | 1))
        b.put("with_bitn", hexs(x & ~(1 << (n - 1)) & mask))
        for k in shifts(n):
            b.put("shl", hexs((x << k) & mask if k < n else 0))
            b.put("shr", hexs((vx >> min(k, n)) & mask if sg else (x >> k)))
            b.put("shr_logical", hexs(x >> k))
            c = k % n
            b.put("rotl", hexs(((x << c) | (x >> (n - c))) & mask if c else x))
            b.put("rotr", hexs(((x >> c) | (x << (n - c))) & mask if c else x))
        for y in vs:
            vy = val(y)
            b.put("add_wrap", hexs((vx + vy) & mask))
            b.put("sub_wrap", hexs((vx - vy) & mask))
            b.put("mul_wrap", hexs((vx * vy) & mask))
            b.put("add_sat", hexs(clamp(vx + vy) & mask))
            b.put("sub_sat", hexs(clamp(vx - vy) & mask))
            b.put("mul_sat", hexs(clamp(vx * vy) & mask))
            b.put("add_checked", opt(vx + vy))
            b.put("sub_checked", opt(vx - vy))
            b.put("mul_checked", opt(vx * vy))
            if fits(vx + vy):
                b.put("add_op", hexs((vx + vy) & mask))
            if fits(vx - vy):
                b.put("sub_op", hexs((vx - vy) & mask))
            if fits(vx * vy):
                b.put("mul_op", hexs((vx * vy) & mask))
            if vy == 0:
                b.put("div_checked", "none")
                b.put("rem_checked", "none")
            else:
                q = tdiv(vx, vy)
                r = vx - q * vy
                b.put("div_checked", opt(q))
                b.put("rem_checked", hexs(r & mask))
            if vy != 0:
                b.put("div_wrap", hexs(q & mask))
                if fits(q):
                    b.put("div_op", hexs(q & mask))
                b.put("rem_op", hexs(r & mask))
            b.put("and", hexs(x & y))
            b.put("or", hexs(x | y))
            b.put("xor", hexs(x ^ y))
            b.put("cmp", "<" if vx < vy else ("=" if vx == vy else ">"))
            b.put("min", hexs(x if vx < vy else y if vy < vx else x))
            b.put("max", hexs(y if vx < vy else x))
            b.put("abs_diff", hexs(abs(vx - vy)))
            eq = "true" if x == y else "false"
            b.put("hash_eq", eq + "==" + eq)
            if n <= 128:
                b.put("mul_wide", str(vx * vy))
            if n >= 4:
                b.put("with_slice_lo", hexs(((x & ~15) | (y & 15)) & mask))
                b.put("with_slice_hi", hexs(((x & ~(15 << (n - 4))) | ((y & 15) << (n - 4))) & mask))
    lines = ["%s %s %d %016x" % (tag, nm, b.n[nm], b.h[nm]) for nm in b.names]
    return s, lines


def cat_lines(seed):
    s = seed
    out = []
    for (a, bw, r) in [(4, 12, 16), (1, 63, 64), (24, 24, 48), (64, 1, 65), (100, 28, 128), (128, 128, 256), (7, 9, 16), (32, 32, 64)]:
        book = Book()
        for _ in range(40):
            xb = []
            for _j in range((a + 7) // 8):
                s, rr = rnd(s)
                xb.append((rr >> 7) & 255)
            yb = []
            for _j in range((bw + 7) // 8):
                s, rr = rnd(s)
                yb.append((rr >> 7) & 255)
            x = int.from_bytes(bytes(xb), "little") & ((1 << a) - 1)
            y = int.from_bytes(bytes(yb), "little") & ((1 << bw) - 1)
            h = format((x << bw) | y, "x").zfill((r + 3) // 4)
            book.put("cat_sg_un", h)
            book.put("cat_un_sg", h)
        for nm in book.names:
            out.append("cat%d+%d %s %d %016x" % (a, bw, nm, book.n[nm], book.h[nm]))
    return out


def main():
    full = len(sys.argv) > 1 and sys.argv[1] == "full"
    out = []
    for n in WIDTHS:
        random = 12 if n <= 64 else 8
        s = 1000 + n
        for sg in (False, True):
            s, lines = check_type(n, sg, s, random, full)
            out.extend(lines)
    out.extend(cat_lines(777))
    sys.stdout.buffer.write(("\n".join(out) + "\n").encode("ascii"))


main()
