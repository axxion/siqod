"""Every PAIR of codes of the five narrow formats (E2M1, E2M3, E3M2, E4M3, E5M2) through `mul_with` and `add_with` of `std.fp`, from the oracle's point of view.

The definition under test (it is the library's, not a hardware adder's): both operands are decoded exactly to single precision, the operation is ONE
single-precision operation (round to nearest even, IEEE 754 binary32: `fporacle.f32_round` of the exact Fraction result), and the single is then
converted to the format by ONE rounding of the conversion `Conv` (`fporacle.convert`).  The rules are those of IEEE 754 for the operation on the decoded
values: an infinity times zero and an infinity minus an infinity are NaN; the sum of two zeros is minus zero only when both are minus zero; an exact zero
sum of two non-zeros is plus zero; the sign of a zero product is the xor of the signs.  A NaN result is the format's quiet NaN code whatever its sign
(the sign and payload of a NaN are not visible in the library).

The pair order is `a * ncodes + b` for the code `a` of the first operand and `b` of the second; the random word of the stochastic rounding of the pair is
`rand_of('hash', index)`.  A digest line is `pair NAME OP CONFIG COUNT H1 H2` over the codes of all `ncodes^2` results, in that order.

Nothing here reads the library.
"""
from fractions import Fraction

import fporacle as o

ELEMS = [o.E2M1, o.E2M3, o.E3M2, o.E4M3, o.E5M2]
# nearest even, toward zero, up, down and stochastic with the word of the pair index; each with native and with saturating overflow
CONFS = []
for _otag, _sat in (('nat', False), ('sat', True)):
    for _rtag, _rm in (('rne', 0), ('rz', 1), ('ru', 2), ('rd', 3), ('srH', 4)):
        CONFS.append(('%s-%s' % (_rtag, _otag), _rm, _sat))


def f32_result(op, x, y):
    """The single result of x op y for decoded operands (`Fmt.classify`): 'nan', 'inf', '-inf', ('-0',) or an exact Fraction."""
    if x[0] == 'nan' or y[0] == 'nan':
        return 'nan'
    if x[0] == 'inf' or y[0] == 'inf':
        if op == '*':
            other = y if x[0] == 'inf' else x
            if other[0] == 'fin' and other[1] == 0:
                return 'nan'
            sx = x[1] if x[0] == 'inf' else x[2]
            sy = y[1] if y[0] == 'inf' else y[2]
            return '-inf' if (sx ^ sy) else 'inf'
        if x[0] == 'inf' and y[0] == 'inf':
            return 'nan' if x[1] != y[1] else ('-inf' if x[1] else 'inf')
        s = x[1] if x[0] == 'inf' else y[1]
        return '-inf' if s else 'inf'
    a, b = x[1], y[1]
    if op == '*':
        exact = a * b
        zero_neg = bool(x[2] ^ y[2])
    else:
        exact = a + b
        zero_neg = bool(x[2] and y[2]) if (a == 0 and b == 0) else False
    if exact == 0:
        return ('-0',) if zero_neg else Fraction(0)
    r = o.f32_round(exact)
    assert r not in ('inf', '-inf') and r != 0, 'a narrow format neither overflows nor underflows a single'
    return r


def pair_lines(names=None):
    lines = []
    for fmt in ELEMS:
        if names and fmt.name not in names:
            continue
        n = fmt.ncodes
        ops = [fmt.classify(c) for c in range(n)]
        for opname, op in (('mul', '*'), ('add', '+')):
            res = [None] * (n * n)
            for a in range(n):
                for b in range(a, n):
                    r = f32_result(op, ops[a], ops[b])
                    res[a * n + b] = r
                    res[b * n + a] = r
            for tag, rm, sat in CONFS:
                d = o.Digest()
                cache = {}
                for i in range(n * n):
                    r = res[i]
                    if rm == 4:
                        code = o.convert(fmt, r, rm, sat, o.rand_of('hash', i), False)
                    else:
                        code = cache.get(r)
                        if code is None:
                            code = cache[r] = o.convert(fmt, r, rm, sat, 0, False)
                    d.add(code)
                lines.append('pair %s %s %s %s' % (fmt.name, opname, tag, d.text()))
    return lines


if __name__ == '__main__':
    import sys
    print('\n'.join(pair_lines(sys.argv[1:] or None)))
