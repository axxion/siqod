"""Writes the Siqod source of the soft F32 helpers of `selfhost/src/rv32.sq` (the `helper_f32*` functions) from the assembly in `f32src.py`:

    python -I gen_siqod.py [OUT]
"""
import sys
sys.path.insert(0, '.')
import rvasm, f32src
FN = {'pack': ('helper_f32pack', 'The shared end of the soft F32 operations (not called: jumped to): rounds and packs, then returns to the caller of the operation. a2 = the sign (bit 31 only), a3 = the exponent field minus one (it may be below 0, a denormal result, or above 253, an overflow), a4 = a 31-bit significand with the hidden bit at bit 30 and the sticky bit at bit 0; the rounding is to nearest, ties to even; the result is in a0.'),
      'add': ('helper_f32add', 'a0 + a1 and, from `__f32sub`, a0 - a1 (binary32 patterns); a0 = the result, a NaN is the canonical 0x7fc00000, an exact zero sum of two numbers of opposite signs is +0.'),
      'mul': ('helper_f32mul', 'a0 * a1.'),
      'div': ('helper_f32div', 'a0 / a1: the 24 by 24 bit division by the hardware divide in chunks of 8 bits, the remainder is the sticky bit.'),
      'sqrt': ('helper_f32sqrt', 'The square root of a0, rounded once: the root of the significand by the shift-and-subtract method (28 bits and the remainder as the sticky bit); the root of -0 is -0, of any other negative number a NaN.'),
      'cmp': ('helper_f32cmp', 'a2 = 0: a0 == a1, 1: a0 < a1, 2: a0 <= a1 (a0 = 0 or 1): false when either is a NaN, -0 == +0.'),
      'f2i': ('helper_f32toi', 'The truncation toward zero of a0 as a 64-bit signed integer in a0:a1; a2 = 1 when it has none (a NaN, an infinity, or a magnitude of 2^63 or more; -2^63 itself is a value).'),
      'i2f': ('helper_f32fromi', 'The nearest binary32 (ties to even) of the signed 64-bit integer a0:a1.')}
out = []
for name, text, ent, ext in f32src.HELPERS:
    items = rvasm.parse(text)
    fn, comment = FN[name]
    out.append(rvasm.siqod(items, ent, ext, fn, comment))
text = '\n'.join(out) + '\n'
if len(sys.argv) > 1:
    open(sys.argv[1], 'w', newline='\n').write(text)
else:
    sys.stdout.write(text)
