# Topic: lowfp

`std.fp`: the low-precision floats of AI hardware as a bit-exact golden model, in pure Siqod on integers: FP16 (`fp.Fp16`), BF16 (`Bf16`), OFP8 `Fp8E4M3` and `Fp8E5M2`, OCP MX `Fp6E2M3`, `Fp6E3M2`, `Fp4E2M1`, the scale `E8M0`, MXINT8 (`MxInt8`), the blocks MXFP8, MXFP6, MXFP4, MXINT8 (`MxBlock`) and NVFP4 (`Nvfp4`). A value is a struct with one field, `code`, the bits of the format in an `Int` (sign on top, then exponent, then mantissa). Every finite code is exactly a `Float` and an `F32`; a number goes in by ONE rounding of its exact value (never `Float` to `F32` to the format). Results are the same on every target; none depends on a float operation but the exact `F32` to `Float` widening. Choices of the specifications: `docs/design.md`, "Low-precision floats".

```siqod run
let a=fp.Fp8E4M3.from_f32(0.3)
print(a.bits())
print(a.to_f32())
print(fp.Fp8E4M3.from_f32(480.0).is_nan())
print(fp.Fp8E4M3.convert(480.0,fp.Conv.rne().saturating()).to_float())
print(fp.Fp4E2M1.convert(1.25,fp.Conv.stochastic(0x80000000)).to_float())
let xs:List[F32]=(0..32).map(|i|(i.to[Float]()*0.7-5.0).to[F32]())
let b=fp.MxBlock.quantize(fp.Elem.E2M1,xs,fp.MxOpts.new())
print(b.scale.exponent().unwrap())
print(b.dequantize()[31])
print(b.dot(b))
```

```output
42
0.3125
true
448.0
1.5
2
16.0
2372.0
```

## Formats

```
Fp16 Bf16        IEEE-like: infinity and NaNs on the all-ones exponent (bias 15 and 127; 10 and 7 mantissa bits)
Fp8E5M2          the same, bias 15, 2 mantissa bits, largest 57344
Fp8E4M3          no infinity; S.1111.111 is NaN; largest 448 (the all-ones exponent holds numbers)
Fp6E2M3 Fp6E3M2  no infinity, no NaN; largest 7.5 and 28   Fp4E2M1  likewise, largest 6: 0 .5 1 1.5 2 3 4 6
E8M0             unsigned, 2^(code-127) for 0..254 (no zero), 255 is NaN
MxInt8           MX INT8: two's complement code c (0..255 as -128..127) is c/64, from -2 to 1 63/64; no Inf, NaN or -0
```

## Every value type (`trait Fmt`; E8M0 has the first four of the next list, `to_bits`, `exponent`)

```
make      T.from_bits(b) (0 up to 2^width-1)  T.from_f32(x)  T.from_float(x)  T.convert(x, conv)  T.convert_float(x, conv)  T.nan() zero() max_finite() min_normal() min_subnormal() infinity()->Opt  T.width() exponent_bits() mantissa_bits() exponent_bias()
read      x.bits() x.to_bits()  x.to_f32() x.to_float()  is_nan is_inf is_zero is_finite is_subnormal is_normal is_negative  x.neg() abs()
compare   total_key() total_cmp(o) (IEEE totalOrder: -NaN, -inf, ..., -0, +0, ..., +inf, +NaN)  equals(o) lt(o) le(o) (numbers: -0 equals 0, a NaN nothing)  ==  is bit equality
helpers   add sub mul div (+ _with(o, conv)): computed in F32 and rounded back (not a hardware operation of the format)
no struct T.encode(x, mode, rand)->Int  T.encode_float  T.decode(code)->F32  T.decode_float   (mode = fp.RNE|RZ|RU|RD|STOCHASTIC, + fp.SAT, + fp.V1_0; checked !noalloc)
```

- `Conv`: `rne() rz() ru() rd() stochastic(rand)`, then `.saturating()`, `.native()`, `.with_spec(fp.Spec.V1_0)`, `.with_rand(w)`. `from_f32` is `rne()` with the native overflow. Stochastic rounding takes the random word as an argument (its low 32 bits): it rounds up when `f + rand >= 2^32`, `f` the discarded fraction as a truncated 32-bit number, so a representable value never moves and the same inputs give the same code (no generator, no state).
- Overflow (the rounded value exceeds the largest finite one): `Saturate` gives the largest value with the sign; `Native` is IEEE's rule for FP16, BF16, E5M2 (infinity; toward zero gives the largest; `ru` of a negative likewise), NaN for E4M3 (OFP8 NONSAT), the largest value for FP6 and FP4. E4M3: 448 up to and including 464 is 448, above 464 is NaN or 448; E5M2: 61440 overflows.
- A NaN becomes the format's quiet NaN code (FP16 0x7E00, BF16 0x7FC0, E5M2 0x7E, E4M3 0x7F; FP6 and FP4 have none: code 0, E8M0: 255); a NaN keeps no sign or payload in `F32`. An infinity: native overflow, or the largest value when saturating. `-0.0` stays `-0.0`, and a small negative number that rounds to zero is `-0.0`. Subnormals are exact.
- `Spec.V1_0`: the literal order of OFP8 1.0 and MX 1.0 (round to the mantissa width with an unbounded exponent, then flush to zero below the least subnormal); `V1_1` (the default) is one rounding of the exact value. They differ only below the smallest normal number of an 8, 6 or 4-bit format.
- `E8M0.convert(x, conv)`: a power of two by the mode (ties of nearest to the even code); 0 and tiny numbers are code 0, a negative number or NaN is 255, beyond 2^127 254 (saturating) or 255.

## Blocks

```
MxBlock.quantize(elem, xs, opts)  32 values; elem fp.Elem.E5M2 E4M3 E3M2 E2M3 E2M1 Int8; MxOpts.new() .with_round(r) .with_rand(w) .with_spec(s) .with_exp_adj(b)
          .scale (E8M0) .codes .elem  .value(i) .dequantize()  .dot(other)->F32     fp.mx_quantize(elem, xs, opts)->List  fp.mx_dot(as, bs)  MxBlock.quantize_words(elem, xs, words, opts)
Nvfp4.quantize(xs)  .dec_scale .len .blocks[.scale (Fp8E4M3), .codes] .dequantize() .dot(o)   Nvfp4.quantize_with(xs, enc_scale)  Nvfp4.encode_scale(amax)
```

- MX scale (OCP MX 1.1 section 6.3): `2^(floor(log2 max|x|) - emax of the element)` (emax 15, 8, 4, 2, 2) clamped to `2^-127 .. 2^127`; elements are `x / scale` converted with the saturating rule (`MxOpts` rounding); a NaN or infinity in the block makes the scale NaN (codes 0); an all-zero block has scale 1. `exp_adj` is the optional `expAdj` of equation 4.
- `dot`: products exact, summed in `F32` in index order from +0.0, the two scales applied once at the end; `mx_dot` adds the blocks' dots in order.
- NVFP4 (NVIDIA's paper, appendix B; not an OCP text): 16 elements and an E4M3 scale per block, one `F32` per tensor: `s_enc = 2688 / amax`, `s_dec = 1 / s_enc`, scale `= e4m3(amax_b / 6 * s_enc)`, `x * (1 / (scale * s_dec))` rounded to E2M1; each step is one `F32` operation. Not checked against hardware.

## One rounding of an exact value, and an exact dot product

```
fp.round_exact[T](neg, mant: Big, exp2, conv)->T   mant * 2^exp2 (any size) rounded ONCE to any Fmt; round_exact_f32 round_exact_float
fp.round_ratio[T](num, den, conv)->T               num / den (Big, den > 0; a Rat is r.num(), r.den()); round_ratio_f32
fp.FixAcc.new(width, frac)  FixAcc.exact_for(elemA, elemB, k)   .add_product(ea, x, eb, y, scale_exp)  .add_block(a, b)
          .to_f32(conv) .to_float(conv) .to_fmt[T](conv)   .sum (units of 2^-frac) .overflow .inexact .invalid
fp.mx_dot_exact(as, bs, conv)->F32                 every product and scale exact, ONE rounding at the end
```

- `Conv` works as for `convert` (five modes, `saturating()`, `with_spec`). `x.add_with(y, c)` is one `F32` sum of the decoded values and then one rounding, so it can differ from the exact sum rounded once; `round_exact` is that second form.
- `FixAcc` is the model of a matrix engine's fixed-point register: two's complement of `width` bits (a wrap sets `overflow`), a term below the unit is cut toward minus infinity (`inexact`), an infinity, NaN element or NaN scale sets `invalid` (the result is NaN). `exact_for` gives the width and fraction that hold every dot product of `k` terms with any two scales (E4M3 x E4M3, 32 terms: 550 bits, unit 2^-272).
- Overflow (MX 5.3.1: an implementation MUST support both): `convert` offers `Saturate` (SAT: the largest value, E4M3 +-448, E5M2 +-57344) and `Native` (OVF: NaN for E4M3, infinity for E5M2) for every element format; FP6 and FP4 have neither and clamp under both.
- MXINT8 (MX 1.0 5.3.4): `MxInt8.from_bits(b) .bits() .to_float() .to_f32() T.convert(x, conv) from_f32 encode decode min_value() max_finite()`. The code 0x80 (-2.0) may be left unused by an implementation: decoding reads it as -2.0; `Saturate` (and every block) clamps to +-1 63/64 and never makes it, `Native` clamps to 1 63/64 and -2.0. A NaN and a zero of either sign are the code 0. Block scale `2^floor(log2 max|V|)` (no `expAdj`); dot and `FixAcc` work as for the others.
