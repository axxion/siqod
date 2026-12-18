"""Writes the golden files of `std.fp` (8.2) from the independent oracle `fporacle.py`.

    python gen_fp.py DIR              write DIR/expected_fp.txt (the digests the Siqod program prints) and DIR/golden/*.txt.gz
    python gen_fp.py --check DIR      write nothing, say whether the files in DIR are the ones the oracle makes
    python gen_fp.py --dump conv NAME CONFIG struct|random     the raw lines (input bits, code) of one section, to diff against
                                                                  `siq run src/main.sq -- dump conv NAME CONFIG struct|random`
    python gen_fp.py --dump decode NAME                         code, F32 bits of every code

Nothing here reads the library: every number is made from the formulas of the OCP specifications and IEEE 754 with Fractions.
"""
import gzip
import os
import sys

import fporacle as o
import fpmx
import fpexact
import fpint8
import fppair

RANDOM_N = 200000


def decode_lines():
    """One line `name code f32hex` for every code of every format (the golden table of the full decode test)."""
    lines = []
    for f in o.FORMATS:
        for code in range(f.ncodes):
            c = f.classify(code)
            if c[0] == 'nan':
                b = 0x7FC00000
            elif c[0] == 'inf':
                b = 0xFF800000 if c[1] else 0x7F800000
            else:
                b = o.f32_bits(c[1], neg_zero=bool(c[2]))
            lines.append('%s %d %08x' % (f.name, code, b))
    for code in range(256):
        v = o.e8_value(code)
        lines.append('e8m0 %d %08x' % (code, o.f32_bits(v)))
    return lines


def decode_digest(lines):
    out = {}
    for ln in lines:
        name, code, hx = ln.split()
        out.setdefault(name, o.Digest()).add(int(hx, 16) & 0x7FFFFFFF)
        out[name].add(int(hx, 16) >> 31)
    return out


def conv_section(fmt, conf, inputs):
    tag, rm, sat, v10, rk = conf
    d = o.Digest()
    rows = []
    for i, b in enumerate(inputs):
        code = o.convert(fmt, o.bits_to_input_special(b), rm, sat, o.rand_of(rk, i), v10)
        d.add(code)
        rows.append((b, code))
    return d, rows


def inputs_for(fmt, kind):
    if kind == 'struct':
        return o.structured_inputs(fmt)
    rng = o.Lcg(0x5EED + fmt.width * 7919 + fmt.m)
    return [o.random_f32(fmt, rng, i) for i in range(RANDOM_N)]


def convert_bits(fmt, b, rm, sat, rand, v10):
    return o.convert(fmt, o.bits_to_input_special(b), rm, sat, rand, v10)


def conv_lines(fmt):
    lines = []
    confs = o.configs(fmt)
    s_in = inputs_for(fmt, 'struct')
    for conf in confs:
        d = o.Digest()
        tag, rm, sat, v10, rk = conf
        for i, b in enumerate(s_in):
            d.add(convert_bits(fmt, b, rm, sat, o.rand_of(rk, i), v10))
        lines.append('conv %s %s struct %s' % (fmt.name, tag, d.text()))
    r_in = inputs_for(fmt, 'random')
    d = o.Digest()
    for i, b in enumerate(r_in):
        tag, rm, sat, v10, rk = confs[i % len(confs)]
        d.add(convert_bits(fmt, b, rm, sat, o.rand_of(rk, i), v10))
    lines.append('conv %s mixed random %s' % (fmt.name, d.text()))
    return lines


def e8_lines():
    """The scale E8M0: structured inputs are the powers of two, their midpoints and neighbours."""
    lines = []
    # the powers of two as F32 bits (code 0 is the subnormal 2^-127), the midpoints 1.5 * 2^k, their neighbours, and the edges
    ins = []
    for c in range(0, 255):
        v = o.e8_value(c)
        ins.append(o.f32_bits(v))
        if c < 254:
            mid = v * o.Fraction(3, 2)
            b = o.f32_bits(mid)
            ins += [b, b + 1, b - 1]
    ins += [0, 0x80000000, 0x80400000, 0x3F800000 | 0x80000000, 0x7F7FFFFF, 0x00000001, 0x00000002, 0x00200000, 0x7F800000, 0xFF800000, 0x7FC00000]
    confs = []
    for otag, sat in (('nat', False), ('sat', True)):
        for rtag, rm in (('rne', 0), ('rz', 1), ('ru', 2), ('rd', 3)):
            confs.append(('%s-%s' % (rtag, otag), rm, sat, None))
        confs.append(('sr0-%s' % otag, 4, sat, 'zero'))
        confs.append(('srF-%s' % otag, 4, sat, 'ones'))
        confs.append(('srH-%s' % otag, 4, sat, 'hash'))
    for tag, rm, sat, rk in confs:
        d = o.Digest()
        for i, b in enumerate(ins):
            d.add(o.e8_convert(o.bits_to_input_special(b), rm, sat, o.rand_of(rk, i)))
        lines.append('conv e8m0 %s struct %s' % (tag, d.text()))
    rng = o.Lcg(0xE8)
    d = o.Digest()
    for i in range(RANDOM_N):
        x = rng.draw()
        if i % 2:
            x = (x & 0x80000000) | (((x >> 24) & 0xFF) << 23) | (rng.draw() & 0x7FFFFF)
        tag, rm, sat, rk = confs[i % len(confs)]
        d.add(o.e8_convert(o.bits_to_input_special(x), rm, sat, o.rand_of(rk, i)))
    lines.append('conv e8m0 mixed random %s' % d.text())
    return lines


def section_lines(name, dl=None, dig=None):
    if dl is None:
        dl = decode_lines()
        dig = decode_digest(dl)
    lines = ['decode %s %s' % (name, dig[name].text())]
    if name == 'e8m0':
        lines += e8_lines()
    else:
        lines += conv_lines(o.BY_NAME[name])
    return lines


def all_lines():
    lines = []
    dl = decode_lines()
    dig = decode_digest(dl)
    for name in ['fp16', 'bf16', 'e4m3', 'e5m2', 'e2m3', 'e3m2', 'e2m1', 'e8m0']:
        lines += section_lines(name, dl, dig)
    lines += fpmx.mx_lines()
    lines += fpmx.nvfp4_lines()
    lines += fppair.pair_lines()
    lines += fpexact.exact_lines() + fpexact.exactdot_lines()
    lines += fpint8.int8_lines()
    return lines, dl


def main(argv):
    if len(argv) >= 2 and argv[0] == '--only':
        for name in argv[1:]:
            if name == 'mx':
                print(chr(10).join(fpmx.mx_lines()))
            elif name == 'nvfp4':
                print(chr(10).join(fpmx.nvfp4_lines()))
            elif name == 'pairs':
                print(chr(10).join(fppair.pair_lines()))
            elif name == 'int8':
                print(chr(10).join(fpint8.int8_lines()))
            elif name == 'exact':
                print(chr(10).join(fpexact.exact_lines() + fpexact.exactdot_lines()))
            else:
                for ln in section_lines(name):
                    print(ln)
        return 0
    if len(argv) >= 2 and argv[0] == '--dump':
        if argv[1] == 'decode':
            f = o.BY_NAME[argv[2]]
            for ln in decode_lines():
                if ln.startswith(f.name + ' '):
                    print(ln)
            return 0
        if argv[1] == 'conv':
            name, tag, kind = argv[2], argv[3], argv[4]
            f = o.BY_NAME[name]
            confs = {c[0]: c for c in o.configs(f)}
            conf = confs[tag]
            ins = inputs_for(f, kind)
            _, rm, sat, v10, rk = conf
            for i, b in enumerate(ins):
                print('%08x %d' % (b, convert_bits(f, b, rm, sat, o.rand_of(rk, i), v10)))
            return 0
        if argv[1] == 'mx':
            return fpmx.dump(argv[2:])
        return 2
    check = False
    if argv and argv[0] == '--check':
        check = True
        argv = argv[1:]
    out = argv[0]
    lines, dl = all_lines()
    exp = '\n'.join(lines) + '\n'
    dec = '\n'.join(dl) + '\n'
    vec = fpmx.vector_text()
    p_exp = os.path.join(out, 'expected_fp.txt')
    p_dec = os.path.join(out, 'golden', 'decode.txt.gz')
    p_vec = os.path.join(out, 'golden', 'vectors.txt.gz')
    if check:
        ok = True
        if open(p_exp, newline='').read().replace('\r\n', '\n') != exp:
            print('expected_fp.txt differs')
            ok = False
        for p, text in ((p_dec, dec), (p_vec, vec)):
            if gzip.open(p, 'rt', newline='').read().replace('\r\n', '\n') != text:
                print(p, 'differs')
                ok = False
        print('golden files are current' if ok else 'golden files are NOT current')
        return 0 if ok else 1
    os.makedirs(os.path.join(out, 'golden'), exist_ok=True)
    with open(p_exp, 'w', newline='\n') as fh:
        fh.write(exp)
    for p, text in ((p_dec, dec), (p_vec, vec)):
        with open(p, 'wb') as raw:
            with gzip.GzipFile(filename='', mode='wb', fileobj=raw, compresslevel=9, mtime=0) as gz:
                gz.write(text.encode('ascii'))
    print('wrote', p_exp, p_dec, p_vec)
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
