"""Differential generator for `@layout(c)` structs by value (5.6c5d).

    python gen.py --seed N --count K --os win|posix --out DIR [--direct]

Writes DIR/abi.c (a C library) and DIR/abi.sq (a Siqod program that loads it, calls it and is called by it). The
shapes, the signatures and the values are random but follow from the seed. For every case there are three kinds of
function, each implemented in C (the library) and in Siqod (an `@export(c)` function), and called from the other side:

    chk   int64 chk(pre scalars, struct, [struct], [tail scalar])  folds every field and scalar, in order, into a number
    make  struct make(pre scalars)                                 builds a struct of known values, plus a number d the
                                                                   scalars give (d = sum((j+1) * pre_j) % 7)
    rt    struct rt(pre scalars, struct)                           returns its argument with d added to every number

The expected numbers are computed here, in Python, from the values written into both programs, so neither compiler
is the reference of the other. The fold is  acc = (acc * 31 + x + 2^42) % 1000000007  with x the field as an integer (a
float is x * 4: all floats are multiples of a quarter). The Siqod program prints one line per failure and `ok N` at
the end (N cases, both directions).

C arrays (`T a[n]`) are written as n fields in Siqod (the layout and the classification are the same), or with
`--arrays` as `Array[T, n]` fields (5.6c5f): the same C library, the same numbers.
"""

import argparse
import os
import random

P = 1000000007
OFF = 1 << 42
ARRAYS = False  # --arrays: a C array is an `Array[T, n]` field in Siqod


class Sc:
    def __init__(self, name, c, sq, size, signed, flt):
        self.name, self.c, self.sq, self.size, self.signed, self.flt = name, c, sq, size, signed, flt


SCALARS = [
    Sc("I8", "int8_t", "I8", 1, True, False),
    Sc("U8", "uint8_t", "U8", 1, False, False),
    Sc("I16", "int16_t", "I16", 2, True, False),
    Sc("U16", "uint16_t", "U16", 2, False, False),
    Sc("I32", "int32_t", "I32", 4, True, False),
    Sc("U32", "uint32_t", "U32", 4, False, False),
    Sc("I64", "int64_t", "I64", 8, True, False),
    Sc("U64", "uint64_t", "U64", 8, False, False),
    Sc("F32", "float", "F32", 4, True, True),
    Sc("F64", "double", "F64", 8, True, True),
    Sc("Bool", "_Bool", "Bool", 1, False, False),
    Sc("Ptr", "void*", "Ptr[U8]", 8, False, False),
]
BY = {s.name: s for s in SCALARS}


def rand_value(rng, sc, room):
    """A value of the scalar that stays in range when up to `room` is added."""
    if sc.name == "Bool":
        return rng.randint(0, 1)
    if sc.name == "Ptr":
        return rng.randint(0, 1 << 30) * 8
    if sc.flt:
        return rng.randint(-4000, 4000) / 4.0
    bits = sc.size * 8
    if sc.signed:
        lo, hi = -(1 << (bits - 1)), (1 << (bits - 1)) - 1
        hi = min(hi, 1 << 40)
        lo = max(lo, -(1 << 40))
    else:
        lo, hi = 0, min((1 << bits) - 1, 1 << 40)
    hi -= room
    pick = rng.random()
    if pick < 0.15:
        return lo
    if pick < 0.3:
        return hi
    if pick < 0.6:
        return rng.randint(max(lo, -100), min(hi, 100))
    return rng.randint(lo, hi)


class Struct:
    """fields: ('s', name, Sc) | ('n', name, Struct) | ('a', name, Sc, count)."""

    def __init__(self, name, fields):
        self.name, self.fields = name, fields
        self.size, self.align = self.layout()

    def layout(self):
        at, align = 0, 1
        for f in self.fields:
            if f[0] == 's':
                sz = al = f[2].size
            elif f[0] == 'a':
                sz, al = f[2].size * f[3], f[2].size
            else:
                sz, al = f[2].size, f[2].align
            at = (at + al - 1) // al * al + sz
            align = max(align, al)
        return (at + align - 1) // align * align, align

    def leaves(self):
        """The scalars in order: (Sc, c path, siqod path)."""
        out = []
        for f in self.fields:
            if f[0] == 's':
                out.append((f[2], f[1], f[1]))
            elif f[0] == 'a':
                for k in range(f[3]):
                    out.append((f[2], "%s[%d]" % (f[1], k), ("%s[%d]" if ARRAYS else "%s_%d") % (f[1], k)))
            else:
                for sc, c, s in f[2].leaves():
                    out.append((sc, f[1] + "." + c, f[1] + "." + s))
        return out


class Gen:
    def __init__(self, seed, direct, osname):
        self.rng = random.Random(seed)
        self.structs = []
        self.direct = direct
        self.os = osname

    def new_struct(self, depth=0, limit=40):
        rng = self.rng
        for _ in range(100):
            n = rng.choice([1, 1, 2, 2, 3, 3, 4, 5])
            style = rng.choice(["mixed", "mixed", "floats", "floats32", "ints", "wide"])
            fields = []
            for k in range(n):
                name = "f%d" % k
                roll = rng.random()
                if depth < 2 and roll < 0.18:
                    inner = self.new_struct(depth + 1, 24)
                    fields.append(('n', name, inner))
                    continue
                if style == "floats":
                    sc = rng.choice([BY["F32"], BY["F64"]])
                elif style == "floats32":
                    sc = BY["F32"]
                elif style == "ints":
                    sc = rng.choice(SCALARS[:8] + [BY["Bool"]])
                elif style == "wide":
                    sc = rng.choice([BY["I64"], BY["F64"], BY["Ptr"], BY["U64"]])
                else:
                    sc = rng.choice(SCALARS)
                if roll > 0.85:
                    fields.append(('a', name, sc, rng.randint(2, 4)))
                else:
                    fields.append(('s', name, sc))
            st = Struct("Sh%d" % len(self.structs), fields)
            if 1 <= st.size <= limit:
                self.structs.append(st)
                return st
        st = Struct("Sh%d" % len(self.structs), [('s', "f0", BY["I32"])])
        self.structs.append(st)
        return st


# --------------------------------------------------------------------------- literals
def lit_c(sc, v):
    if sc.name == "Bool":
        return str(v)
    if sc.name == "Ptr":
        return "(void*)(uintptr_t)%dULL" % v
    if sc.name == "F32":
        return repr(float(v)) + "f"
    if sc.name == "F64":
        return repr(float(v))
    if sc.size == 8:
        return "(%s)%d%s" % (sc.c, v, "LL" if sc.signed else "ULL")
    return "(%s)%d" % (sc.c, v)


def lit_sq(sc, v):
    if sc.name == "Bool":
        return "true" if v else "false"
    if sc.name == "Ptr":
        return "Ptr.from_addr(%d)" % v
    if sc.flt:
        return repr(float(v))
    return "(%d)" % v if v < 0 else str(v)


def to_int_py(sc, v):
    if sc.flt:
        return int(v * 4)
    return int(v)


def fold_py(acc, x):
    return (acc * 31 + x + OFF) % P


def fold_c(sc, expr):
    if sc.flt:
        return "(int64_t)(%s * 4.0)" % expr
    if sc.name == "Ptr":
        return "(int64_t)(uintptr_t)%s" % expr
    return "(int64_t)%s" % expr


def fold_sq(sc, expr):
    if sc.flt:
        return "(%s.to[Float]() * 4.0).to[Int]()" % expr if sc.name == "F32" else "(%s * 4.0).to[Int]()" % expr
    if sc.name == "Ptr":
        return "%s.addr().to[Int]()" % expr
    if sc.name == "Bool":
        return "(if %s { 1 } else { 0 })" % expr
    return "%s.to[Int]()" % expr


def add_sq(sc, expr, d):
    """expr (a field of type sc) plus the Int d."""
    if sc.name in ("Bool", "Ptr"):
        return expr
    if sc.name == "F32":
        return "(%s.to[Float]() + %s.to[Float]()).to[F32]()" % (expr, d)
    if sc.name == "F64":
        return "(%s + %s.to[Float]())" % (expr, d)
    return "(%s.to[Int]() + %s).to[%s]()" % (expr, d, sc.sq)


def add_c(sc, expr, d):
    if sc.name in ("Bool", "Ptr"):
        return expr
    return "(%s)(%s + %s)" % (sc.c, expr, d)


def add_py(sc, v, d):
    if sc.name in ("Bool", "Ptr"):
        return v
    return v + d


# --------------------------------------------------------------------------- cases
class Case:
    pass


def make_case(g, i):
    rng = g.rng
    c = Case()
    c.i = i
    c.kind = rng.choice(["chk", "chk", "make", "rt"])
    npre = rng.choice([0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 8, 9, 10])
    pf = rng.choice([0.0, 0.2, 0.5, 0.8, 1.0])
    c.pre = []
    for _ in range(npre):
        if rng.random() < pf:
            sc = rng.choice([BY["F32"], BY["F64"]])
        else:
            sc = rng.choice([BY["I8"], BY["U8"], BY["I16"], BY["U16"], BY["I32"], BY["U32"], BY["I64"], BY["U64"], BY["Bool"], BY["Ptr"]])
        c.pre.append(sc)
    # distinct small values: 0..3
    c.pre_vals = [rng.randint(0, 3) if sc.name != "Bool" else rng.randint(0, 1) for sc in c.pre]
    c.pre_vals = [v * 8 if sc.name == "Ptr" else v for sc, v in zip(c.pre, c.pre_vals)]
    c.d = sum((j + 1) * (v // 8 if sc.name == "Ptr" else v) for j, (sc, v) in enumerate(zip(c.pre, c.pre_vals)))
    c.d %= 7
    c.args = []  # (struct, values)
    c.tail = None
    if c.kind in ("chk", "rt"):
        nst = 1 if c.kind == "rt" else rng.choice([0, 1, 1, 1, 2])
        for _ in range(nst):
            st = g.new_struct()
            c.args.append((st, [rand_value(rng, sc, 7) for sc, _, _ in st.leaves()]))
        if c.kind == "chk" and (rng.random() < 0.4 or not c.args):
            sc = rng.choice(SCALARS)
            c.tail = (sc, rand_value(rng, sc, 7))
    if c.kind in ("make", "rt"):
        st = c.args[0][0] if c.kind == "rt" else g.new_struct()
        c.ret = st
        if c.kind == "make":
            c.make_vals = [rand_value(rng, sc, 7) for sc, _, _ in st.leaves()]
    # the expected number
    acc = 0
    if c.kind == "chk":
        for sc, v in zip(c.pre, c.pre_vals):
            acc = fold_py(acc, to_int_py(sc, v))
        for st, vals in c.args:
            for (sc, _, _), v in zip(st.leaves(), vals):
                acc = fold_py(acc, to_int_py(sc, v))
        if c.tail:
            acc = fold_py(acc, to_int_py(c.tail[0], c.tail[1]))
    elif c.kind == "make":
        for (sc, _, _), v in zip(c.ret.leaves(), c.make_vals):
            acc = fold_py(acc, to_int_py(sc, add_py(sc, v, c.d)))
    else:
        st, vals = c.args[0]
        for (sc, _, _), v in zip(st.leaves(), vals):
            acc = fold_py(acc, to_int_py(sc, add_py(sc, v, c.d)))
    c.expect = acc
    return c


# --------------------------------------------------------------------------- C
def c_struct_decl(st):
    lines = ["typedef struct {"]
    for f in st.fields:
        if f[0] == 's':
            lines.append("    %s %s;" % (f[2].c, f[1]))
        elif f[0] == 'a':
            lines.append("    %s %s[%d];" % (f[2].c, f[1], f[3]))
        else:
            lines.append("    %s %s;" % (f[2].name, f[1]))
    lines.append("} %s;" % st.name)
    return "\n".join(lines)


def c_init(st, vals):
    it = iter(vals)
    leaves = st.leaves()
    idx = [0]

    def rec(s):
        parts = []
        for f in s.fields:
            if f[0] == 's':
                sc = f[2]
                parts.append(lit_c(sc, vals[idx[0]]))
                idx[0] += 1
            elif f[0] == 'a':
                sc = f[2]
                items = []
                for _ in range(f[3]):
                    items.append(lit_c(sc, vals[idx[0]]))
                    idx[0] += 1
                parts.append("{" + ", ".join(items) + "}")
            else:
                parts.append(rec(f[2]))
        return "{" + ", ".join(parts) + "}"

    return rec(st)


def c_params(c):
    ps = ["%s a%d" % (sc.c, j) for j, sc in enumerate(c.pre)]
    for k, (st, _) in enumerate(c.args):
        ps.append("%s s%d" % (st.name, k))
    if c.tail:
        ps.append("%s t" % c.tail[0].c)
    return ps


def c_ret(c):
    return "int64_t" if c.kind == "chk" else c.ret.name


def c_pre_args(c):
    return [lit_c(sc, v) for sc, v in zip(c.pre, c.pre_vals)]


def c_d_expr(c):
    if not c.pre:
        return "0"
    terms = []
    for j, sc in enumerate(c.pre):
        if sc.flt:
            terms.append("%d * (int64_t)a%d" % (j + 1, j))
        elif sc.name == "Ptr":
            terms.append("%d * ((int64_t)(uintptr_t)a%d / 8)" % (j + 1, j))
        else:
            terms.append("%d * (int64_t)a%d" % (j + 1, j))
    return "((" + " + ".join(terms) + ") % 7)"


def c_fold_stmts(st, var, acc="acc"):
    out = []
    for sc, cpath, _ in st.leaves():
        out.append("    %s = FOLD(%s, %s);" % (acc, acc, fold_c(sc, "%s.%s" % (var, cpath))))
    return out


def c_function(c):
    name = "f%d" % c.i
    lines = ["%s %s(%s) {" % (c_ret(c), name, ", ".join(c_params(c)) or "void")]
    if c.kind == "chk":
        lines.append("    int64_t acc = 0;")
        for j, sc in enumerate(c.pre):
            lines.append("    acc = FOLD(acc, %s);" % fold_c(sc, "a%d" % j))
        for k, (st, _) in enumerate(c.args):
            lines += c_fold_stmts(st, "s%d" % k)
        if c.tail:
            lines.append("    acc = FOLD(acc, %s);" % fold_c(c.tail[0], "t"))
        lines.append("    return acc;")
    else:
        lines.append("    int64_t d = %s;" % c_d_expr(c))
        lines.append("    %s r;" % c.ret.name)
        if c.kind == "make":
            for (sc, cpath, _), v in zip(c.ret.leaves(), c.make_vals):
                lines.append("    r.%s = %s;" % (cpath, add_c(sc, lit_c(sc, v), "d")))
        else:
            for sc, cpath, _ in c.ret.leaves():
                lines.append("    r.%s = %s;" % (cpath, add_c(sc, "s0.%s" % cpath, "d")))
        lines.append("    return r;")
    lines.append("}")
    return "\n".join(lines)


def c_caller(c):
    """call_cbN(cb): C calls the Siqod function with the values of the case and returns the number."""
    name = "call_cb%d" % c.i
    params = ", ".join(["%s a%d" % (sc.c, j) for j, sc in enumerate(c.pre)] + [])
    ptypes = [sc.c for sc in c.pre] + [st.name for st, _ in c.args] + ([c.tail[0].c] if c.tail else [])
    lines = ["int64_t %s(void *cbp) {" % name]
    lines.append("    typedef %s (*cbt)(%s);" % (c_ret(c), ", ".join(ptypes) or "void"))
    lines.append("    cbt cb = (cbt)cbp;")
    args = c_pre_args(c)
    for k, (st, vals) in enumerate(c.args):
        lines.append("    %s s%d = %s;" % (st.name, k, c_init(st, vals)))
        args.append("s%d" % k)
    if c.tail:
        args.append(lit_c(c.tail[0], c.tail[1]))
    if c.kind == "chk":
        lines.append("    return cb(%s);" % ", ".join(args))
    else:
        lines.append("    %s r = cb(%s);" % (c.ret.name, ", ".join(args)))
        lines.append("    int64_t acc = 0;")
        lines += c_fold_stmts(c.ret, "r")
        lines.append("    return acc;")
    lines.append("}")
    return "\n".join(lines)


def gen_c(g, cases):
    out = ["#include <stdint.h>", "#include <stdlib.h>", "#ifdef _WIN32", "#define EXPORT __declspec(dllexport)", "#else", "#define EXPORT __attribute__((visibility(\"default\")))", "#endif",
           "#define FOLD(acc, x) (((acc) * 31 + (x) + 4398046511104LL) % 1000000007LL)", ""]
    for st in g.structs:
        out.append(c_struct_decl(st))
    out.append("")
    for c in cases:
        fn = c_function(c)
        out.append("EXPORT " + fn)
        out.append("EXPORT " + c_caller(c))
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------- Siqod
def sq_struct_decl(st):
    lines = ["@layout(c)", "struct %s {" % st.name]
    for f in st.fields:
        if f[0] == 's':
            lines.append("    %s: %s" % (f[1], f[2].sq))
        elif f[0] == 'a':
            if ARRAYS:
                lines.append("    %s: Array[%s, %d]" % (f[1], f[2].sq, f[3]))
                continue
            for k in range(f[3]):
                lines.append("    %s_%d: %s" % (f[1], k, f[2].sq))
        else:
            lines.append("    %s: %s" % (f[1], f[2].name))
    lines.append("}")
    return "\n".join(lines)


def sq_init(st, vals):
    idx = [0]

    def rec(s):
        parts = []
        for f in s.fields:
            if f[0] == 's':
                parts.append("%s: %s" % (f[1], lit_sq(f[2], vals[idx[0]])))
                idx[0] += 1
            elif f[0] == 'a':
                if ARRAYS:
                    items = []
                    for k in range(f[3]):
                        items.append(lit_sq(f[2], vals[idx[0]]))
                        idx[0] += 1
                    parts.append("%s: [%s]" % (f[1], ", ".join(items)))
                    continue
                for k in range(f[3]):
                    parts.append("%s_%d: %s" % (f[1], k, lit_sq(f[2], vals[idx[0]])))
                    idx[0] += 1
            else:
                parts.append("%s: %s" % (f[1], rec(f[2])))
        return "%s{%s}" % (s.name, ", ".join(parts))

    return rec(st)


def sq_params(c):
    ps = ["a%d: %s" % (j, sc.sq) for j, sc in enumerate(c.pre)]
    for k, (st, _) in enumerate(c.args):
        ps.append("s%d: %s" % (k, st.name))
    if c.tail:
        ps.append("t: %s" % c.tail[0].sq)
    return ps


def sq_ret(c):
    return "Int" if c.kind == "chk" else c.ret.name


def sq_d_expr(c):
    if not c.pre:
        return "0"
    terms = []
    for j, sc in enumerate(c.pre):
        if sc.flt:
            terms.append("%d * a%d.to[Int]()" % (j + 1, j) if sc.name == "F64" else "%d * a%d.to[Float]().to[Int]()" % (j + 1, j))
        elif sc.name == "Ptr":
            terms.append("%d * (a%d.addr().to[Int]() / 8)" % (j + 1, j))
        elif sc.name == "Bool":
            terms.append("%d * (if a%d { 1 } else { 0 })" % (j + 1, j))
        else:
            terms.append("%d * a%d.to[Int]()" % (j + 1, j))
    return "((" + " + ".join(terms) + ") % 7)"


def sq_fold_stmts(st, var, ind="    "):
    out = []
    for sc, _, spath in st.leaves():
        out.append("%sacc = fold(acc, %s)" % (ind, fold_sq(sc, "%s.%s" % (var, spath))))
    return out


def uses_ptr(c):
    scs = list(c.pre) + [sc for st, _ in c.args for sc, _, _ in st.leaves()] + ([c.tail[0]] if c.tail else [])
    if c.kind != "chk":
        scs += [sc for sc, _, _ in c.ret.leaves()]
    return any(sc.name == "Ptr" for sc in scs)


def sq_impl(c):
    """The Siqod function `cbN` (the callback C calls; also what a Siqod caller could use)."""
    lines = ["@export(c)", "fn cb%d(%s) -> %s%s {" % (c.i, ", ".join(sq_params(c)), sq_ret(c), " !unsafe" if c.kind == "make" and any(sc.name == "Ptr" for sc, _, _ in c.ret.leaves()) else "")]
    if c.kind == "chk":
        lines.append("    var acc = 0")
        for j, sc in enumerate(c.pre):
            lines.append("    acc = fold(acc, %s)" % fold_sq(sc, "a%d" % j))
        for k, (st, _) in enumerate(c.args):
            lines += sq_fold_stmts(st, "s%d" % k)
        if c.tail:
            lines.append("    acc = fold(acc, %s)" % fold_sq(c.tail[0], "t"))
        lines.append("    acc")
    else:
        lines.append("    let d = %s" % sq_d_expr(c))
        parts = []
        if c.kind == "make":
            leafv = iter(c.make_vals)
            parts = None
            idx = [0]

            def rec(s):
                ps = []
                for f in s.fields:
                    if f[0] == 's':
                        ps.append("%s: %s" % (f[1], add_sq(f[2], lit_sq(f[2], c.make_vals[idx[0]]), "d")))
                        idx[0] += 1
                    elif f[0] == 'a':
                        if ARRAYS:
                            items = []
                            for k in range(f[3]):
                                items.append(add_sq(f[2], lit_sq(f[2], c.make_vals[idx[0]]), "d"))
                                idx[0] += 1
                            ps.append("%s: [%s]" % (f[1], ", ".join(items)))
                            continue
                        for k in range(f[3]):
                            ps.append("%s_%d: %s" % (f[1], k, add_sq(f[2], lit_sq(f[2], c.make_vals[idx[0]]), "d")))
                            idx[0] += 1
                    else:
                        ps.append("%s: %s" % (f[1], rec(f[2])))
                return "%s{%s}" % (s.name, ", ".join(ps))

            lines.append("    " + rec(c.ret))
        else:
            def rec2(s, path):
                ps = []
                for f in s.fields:
                    if f[0] == 's':
                        ps.append("%s: %s" % (f[1], add_sq(f[2], "s0.%s%s" % (path, f[1]), "d")))
                    elif f[0] == 'a':
                        if ARRAYS:
                            ps.append("%s: [%s]" % (f[1], ", ".join(add_sq(f[2], "s0.%s%s[%d]" % (path, f[1], k), "d") for k in range(f[3]))))
                            continue
                        for k in range(f[3]):
                            ps.append("%s_%d: %s" % (f[1], k, add_sq(f[2], "s0.%s%s_%d" % (path, f[1], k), "d")))
                    else:
                        ps.append("%s: %s" % (f[1], rec2(f[2], path + f[1] + ".")))
                return "%s{%s}" % (s.name, ", ".join(ps))

            lines.append("    " + rec2(c.ret, ""))
    lines.append("}")
    return "\n".join(lines)


def sq_fold_fn(st):
    lines = ["fn fold_%s(acc0: Int, s: %s) -> Int%s {" % (st.name.lower(), st.name, ""), "    var acc = acc0"]
    lines += sq_fold_stmts(st, "s")
    lines += ["    acc", "}"]
    return "\n".join(lines)


def sq_test(c):
    """Statements of one test: Siqod calls the C function; C calls the Siqod one."""
    out = []
    args = [lit_sq(sc, v) for sc, v in zip(c.pre, c.pre_vals)]
    for st, vals in c.args:
        args.append(sq_init(st, vals))
    if c.tail:
        args.append(lit_sq(c.tail[0], c.tail[1]))
    for mode in (["fp"] + (["dx"] if c.direct else [])):
        call = "%s_f%d(%s)" % (mode, c.i, ", ".join(["sym%d" % c.i] + args)) if mode == "fp" else "x_f%d(%s)" % (c.i, ", ".join(args))
        if c.kind == "chk":
            out.append("    let r%s%d = %s" % (mode, c.i, call))
            out.append("    bad += check(\"f%d %s\", r%s%d, %d)" % (c.i, mode, mode, c.i, c.expect))
        else:
            out.append("    let r%s%d = %s" % (mode, c.i, call))
            out.append("    bad += check(\"f%d %s\", fold_%s(0, r%s%d), %d)" % (c.i, mode, c.ret.name.lower(), mode, c.i, c.expect))
    out.append("    bad += check(\"cb%d\", fp_call(call%d, Ptr.of(cb%d)), %d)" % (c.i, c.i, c.i, c.expect))
    return out


def gen_sq(g, cases, osname, libpath=None):
    out = ["use std.io", "use std.env", ""]
    for st in g.structs:
        out.append(sq_struct_decl(st))
    out.append("")
    if osname == "win":
        out.append("@link(\"kernel32\")")
    out.append("extern \"c\" {")
    if osname == "win":
        out.append("    fn LoadLibraryA(path: Ptr[U8]) -> Ptr[U8]")
        out.append("    fn GetProcAddress(lib: Ptr[U8], name: Ptr[U8]) -> Ptr[U8]")
    else:
        out.append("    fn dlopen(path: Ptr[U8], flags: I32) -> Ptr[U8]")
        out.append("    fn dlsym(lib: Ptr[U8], name: Ptr[U8]) -> Ptr[U8]")
    out.append("    @fnptr")
    out.append("    fn fp_call(f: Ptr[U8], cb: Ptr[U8]) -> Int")
    for c in cases:
        out.append("    @fnptr")
        out.append("    fn fp_f%d(%s) -> %s" % (c.i, ", ".join(["f: Ptr[U8]"] + sq_params(c)), sq_ret(c) if c.kind == "chk" else c.ret.name))
    out.append("}")
    if cases and cases[0].direct:
        if osname == "win":
            out.append("@link(\"abi\")")
        out.append("extern \"c\" {")
        for c in cases:
            out.append("    @symbol(\"f%d\")" % c.i)
            out.append("    fn x_f%d(%s) -> %s" % (c.i, ", ".join(sq_params(c)), sq_ret(c) if c.kind == "chk" else c.ret.name))
        out.append("}")
    out.append("")
    out.append("fn fold(acc: Int, x: Int) -> Int {\n    (acc * 31 + x + 4398046511104) % 1000000007\n}")
    out.append("")
    for st in g.structs:
        out.append(sq_fold_fn(st))
    out.append("")
    for c in cases:
        out.append(sq_impl(c))
    out.append("")
    out.append("fn check(name: Str, got: Int, want: Int) -> Int !io {\n    if got == want {\n        return 0\n    }\n    io.print(\"FAIL {name}: got {got}, want {want}\")\n    1\n}")
    out.append("")
    out.append("fn sym(lib: Ptr[U8], name: Str) -> Ptr[U8] !unsafe !ffi {")
    fnname = "GetProcAddress" if osname == "win" else "dlsym"
    out.append("    unsafe {")
    out.append("        let c = name.to_c()")
    out.append("        let p = %s(lib, c)" % fnname)
    out.append("        c.free()")
    out.append("        p")
    out.append("    }")
    out.append("}")
    out.append("")
    chunks = [cases[k:k + 8] for k in range(0, len(cases), 8)]
    for n, chunk in enumerate(chunks):
        out.append("fn run%d(lib: Ptr[U8]) -> Int !io !unsafe !ffi {" % n)
        out.append("    var bad = 0")
        out.append("    unsafe {")
        for c in chunk:
            out.append("    let sym%d = sym(lib, \"f%d\")" % (c.i, c.i))
            out.append("    let call%d = sym(lib, \"call_cb%d\")" % (c.i, c.i))
            out += sq_test(c)
        out.append("    }")
        out.append("    bad")
        out.append("}")
        out.append("")
    if libpath:
        out.append("pub fn main() !io !unsafe !ffi {")
        out.append("    let path = \"%s\"" % libpath)
    else:
        out.append("pub fn main() !io !env !unsafe !ffi {")
        out.append("    let path = env.get(\"SIQ_ABI_LIB\").unwrap_or(\"\")")
    out.append("    unsafe {")
    if osname == "win":
        out.append("        let cpath = path.to_c()")
        out.append("        let lib = LoadLibraryA(cpath)")
    else:
        out.append("        let cpath = path.to_c()")
        out.append("        let lib = dlopen(cpath, 2)")
    out.append("        cpath.free()")
    out.append("        if lib.is_null() {")
    out.append("            io.print(\"no library: {path}\")")
    out.append("            return")
    out.append("        }")
    out.append("        var bad = 0")
    for n in range(len(chunks)):
        out.append("        bad += run%d(lib)" % n)
    out.append("        if bad == 0 {")
    out.append("            io.print(\"ok %d\")" % len(cases))
    out.append("        } else {")
    out.append("            io.print(\"failures {bad}\")")
    out.append("        }")
    out.append("    }")
    out.append("}")
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--count", type=int, default=100)
    ap.add_argument("--os", default="posix", choices=["win", "posix"])
    ap.add_argument("--out", required=True)
    ap.add_argument("--libpath", default=None, help="the path of the library as a literal (the program then reads no environment variable)")
    ap.add_argument("--arrays", action="store_true", help="C arrays are Array[T, n] fields in Siqod (5.6c5f), not n fields")
    ap.add_argument("--direct", action="store_true", help="also declare the functions as plain extern functions (Windows: @link, Linux: LD_PRELOAD)")
    a = ap.parse_args()
    global ARRAYS
    ARRAYS = a.arrays
    g = Gen(a.seed, a.direct, a.os)
    cases = []
    for i in range(a.count):
        c = make_case(g, i)
        c.direct = a.direct
        cases.append(c)
    os.makedirs(a.out, exist_ok=True)
    with open(os.path.join(a.out, "abi.c"), "w", newline="\n") as f:
        f.write(gen_c(g, cases))
    with open(os.path.join(a.out, "abi.sq"), "w", newline="\n") as f:
        f.write(gen_sq(g, cases, a.os, a.libpath))


if __name__ == "__main__":
    main()
