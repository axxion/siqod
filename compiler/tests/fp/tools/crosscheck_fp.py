"""Cross-checks the oracle (`fporacle.py`, hence the golden files) against the libraries that happen to be installed:
numpy's float16, torch's bfloat16, float8_e4m3fn, float8_e5m2 and float8_e8m0fnu, and ml_dtypes.  Nothing is installed by this script and
a missing library is only reported.  torch's e4m3fn conversion saturates (480 and infinity give 448), so it is compared with the
saturating mode; the others are compared with the native overflow.  FP6 and FP4 have no library on the machines this was written on
(torch's float4_e2m1fn_x2 has no conversion kernel on the CPU).

    python crosscheck_fp.py            prints what was compared and exits 1 on any difference
"""
import sys

import fporacle as o

LIBS = []


def try_import(name):
    try:
        return __import__(name)
    except Exception:
        return None


np = try_import('numpy')
torch = try_import('torch')
mld = try_import('ml_dtypes')


def inputs(fmt, n_random=60000):
    ins = list(o.structured_inputs(fmt))
    rng = o.Lcg(0xC0FFEE + fmt.width)
    ins += [o.random_f32(fmt, rng, i) for i in range(n_random)]
    return ins


def f32_array(bits):
    return np.array(bits, dtype=np.uint32).view(np.float32)


def expect_codes(fmt, ins, sat):
    return [o.convert(fmt, o.bits_to_input_special(b), 0, sat) for b in ins]


def is_nan_bits(b):
    return (b & 0x7F800000) == 0x7F800000 and (b & 0x7FFFFF) != 0


def compare(label, fmt, ins, got_codes, sat, nan_mask):
    want = expect_codes(fmt, ins, sat)
    bad = 0
    for b, w, g in zip(ins, want, got_codes):
        if is_nan_bits(b):
            ok = fmt.classify(g)[0] == 'nan' if fmt.nanc is not None else True
        else:
            ok = (w == g) or (fmt.classify(w)[0] == 'nan' and fmt.classify(g)[0] == 'nan')
        if not ok:
            bad += 1
            if bad <= 5:
                print('  %s: input %08x oracle %#x library %#x' % (label, b, w, g))
    print('%s: %d inputs, %d differ' % (label, len(ins), bad))
    return bad


def decode_compare(label, fmt, values):
    """values: the library's value of each code as float32 bits (or None for a NaN)."""
    bad = 0
    for code, got in enumerate(values):
        c = fmt.classify(code)
        if c[0] == 'nan':
            ok = got is None
        else:
            want = 0x7F800000 if c[0] == 'inf' and not c[1] else 0xFF800000 if c[0] == 'inf' else o.f32_bits(c[1], neg_zero=bool(c[2]))
            ok = got == want
        if not ok:
            bad += 1
            if bad <= 5:
                print('  %s: code %#x oracle %s library %s' % (label, code, c, got))
    print('%s: %d codes decoded, %d differ' % (label, len(values), bad))
    return bad


def bits_of(t):
    return t.numpy().view(np.uint32).tolist()


def main():
    bad = 0
    print('available: numpy %s, torch %s, ml_dtypes %s' % (np.__version__ if np else 'no', torch.__version__ if torch else 'no', mld.__version__ if mld else 'no'))
    if np:
        f = o.FP16
        codes = np.arange(65536, dtype=np.uint16)
        dec = codes.view(np.float16).astype(np.float32).view(np.uint32).tolist()
        dec = [None if np.isnan(codes.view(np.float16)[i]) else dec[i] for i in range(65536)]
        bad += decode_compare('numpy float16 decode', f, dec)
        ins = inputs(f)
        with np.errstate(all='ignore'):
            got = f32_array(ins).astype(np.float16).view(np.uint16).tolist()
        bad += compare('numpy float16 convert (rne, native overflow)', f, ins, got, False, True)
    if torch and np:
        for name, dt, fmt, sat in [('bfloat16', torch.bfloat16, o.BF16, False), ('float8_e4m3fn', torch.float8_e4m3fn, o.E4M3, True),
                                   ('float8_e5m2', torch.float8_e5m2, o.E5M2, False), ('float16', torch.float16, o.FP16, False)]:
            codes = torch.arange(1 << fmt.width, dtype=torch.int32)
            if fmt.width == 16:
                raw = codes.to(torch.int16) if False else torch.tensor(np.arange(65536, dtype=np.uint16).view(np.int16))
            else:
                raw = codes.to(torch.uint8)
            vals = raw.view(dt).to(torch.float32)
            vb = bits_of(vals)
            nan = torch.isnan(vals).tolist()
            bad += decode_compare('torch %s decode' % name, fmt, [None if n else b for b, n in zip(vb, nan)])
            ins = inputs(fmt)
            x = torch.tensor(f32_array(ins))
            y = x.to(dt)
            if fmt.width == 16:
                got = y.view(torch.int16).numpy().astype(np.uint16).tolist()
            else:
                got = y.view(torch.uint8).numpy().tolist()
            bad += compare('torch %s convert (rne, %s)' % (name, 'saturating' if sat else 'native overflow'), fmt, ins, got, sat, True)
        # E8M0: the codes 0..254 are 2^(c-127), 255 is NaN
        b = torch.arange(256, dtype=torch.uint8).view(torch.float8_e8m0fnu).to(torch.float32)
        bits = bits_of(b)
        diff = 0
        for c in range(256):
            want = o.f32_bits(o.e8_value(c))
            ok = (c == 255 and bool(torch.isnan(b[c]))) or bits[c] == want
            diff += 0 if ok else 1
        print('torch float8_e8m0fnu decode: 256 codes, %d differ' % diff)
        bad += diff
        ins = [i for i in o.structured_inputs(o.E4M3) + o.structured_inputs(o.FP16)]
        x = torch.tensor(f32_array(ins))
        got = x.to(torch.float8_e8m0fnu).view(torch.uint8).numpy().tolist()
        diff = 0
        n = 0
        ties = 0
        for b_, g in zip(ins, got):
            v = o.bits_to_input_special(b_)
            if v == 'nan' or v == 'inf' or v == '-inf' or (not isinstance(v, tuple) and v < 0):
                continue                      # what torch makes of a negative number or an infinity is not the OCP rule (see design.md)
            if (b_ & 0x7FFFFF) == 0x400000:
                ties += 1                     # 1.5 * 2^k: torch rounds the tie up, this library to the even code (OCP says nothing about E8M0)
                continue
            n += 1
            w = o.e8_convert(v, 0, False)
            if w != g:
                diff += 1
                if diff <= 5:
                    print('  e8m0 input %08x oracle %d torch %d' % (b_, w, g))
        print('torch float8_e8m0fnu convert (rne, positive finite, %d exact ties left out): %d inputs, %d differ' % (ties, n, diff))
        bad += diff
    if mld:
        print('ml_dtypes is installed: not compared here (add a loop like the torch one)')
    else:
        print('ml_dtypes: not installed (not compared)')
    print('FP6 and FP4: no library to compare with')
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
