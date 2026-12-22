# Topic: bigint

`std.bigint`: whole numbers of any size, `bigint.Big` (`use std.bigint`; `std.decimal`, `siq topic decimal`, is built on it). Pure Siqod, deterministic: the same digits on the interpreter, every native target and `wasm`. `Int` stays 64-bit and traps on overflow; use `Big` when a value may not fit (factorials, exact sums, keys, hashes of big moduli, exact money in cents over a long time).

```siqod run
use std.bigint

fn fact(n: Int) -> bigint.Big {
    var r = bigint.one()
    for i in 2..=n {
        r = r * bigint.of(i)
    }
    r
}

fn main() {
    let f = fact(30)
    print(f)
    print(f.hex())
    let p = bigint.parse("1000000000000000000000000000057").unwrap()
    print(f / p)
    print(f % p)
    let (q, r) = bigint.of(-7).divmod(bigint.of(2))
    print("{q} {r}")
    let (fq, fr) = bigint.of(-7).divmod_floor(bigint.of(2))
    print("{fq} {fr}")
    print(bigint.of(3).modpow(bigint.of(10).pow(20), bigint.of(1000000007)))
    print(bigint.of(48).gcd(bigint.of(-18)))
    print(bigint.of(-5).shr(1))
    print(bigint.of(-6).bit_and(bigint.of(255)))
    print(bigint.of(10).pow(40).isqrt())
    print(bigint.of(3).modinv(bigint.of(11)).unwrap())
    print(bigint.parse("12x").is_none())
    print(f.to_int().is_none())
    print(f > p)
}
```

```output
265252859812191058636308480000000
d13f6370f96865df5dd54000000
265
252859812191058636308479984895
-3 -1
-4 1
139421235
6
-3
250
100000000000000000000
4
true
true
true
```

## Making and reading

```
bigint.of(n)  Big.from(n)   bigint.zero() one()   bigint.from_bytes(b)   (big-endian, no sign)
bigint.parse(s)             -> Opt[Big]   optional + or -, then digits; no spaces, no _, nothing else
bigint.parse_hex(s)         -> Opt[Big]   optional sign, optional 0x, hex digits
bigint.parse_radix(s, b)    -> Opt[Big]   b from 2 to 36, letters of either case
"{x}"  x.show()  x.hex()  x.radix(b)      lower case, `-` for a negative, no prefix; Show of Big is base 10
x.to_int() -> Opt[Int]   (none when it does not fit 64 bits; -2^63 fits)   x.to_bytes()  (|x|, big-endian, none for 0)
```

## Arithmetic

```
operators   + - * / %  -x  == != < <= > >=      (a Big with a Big; wrap an Int with bigint.of)
divmod(d)         -> (q, r)  q rounds toward zero, r has the sign of self: the `/` and `%` of Int
divmod_floor(d)   -> (q, r)  q rounds down, r has the sign of d (or is 0)      mod_floor(m) -> r
pow(e: Int)       e >= 0               modpow(e: Big, m: Big) -> 0 .. m-1, e >= 0, m > 0
gcd(o)  lcm(o)    never negative       modinv(m) -> Opt[Big], 1 .. m-1, m >= 2   isqrt()  floor of the root, self >= 0
abs() sign() is_zero() is_neg() is_even() cmp(o) -> Order
```

- Division by zero panics (`/`, `%`) or breaks the contract (`divmod`, `mod_floor`, ...). `x.pow(e)` takes an `Int` exponent; `modpow` a `Big` one, so exponents of hundreds of bits work.
- `a == b` compares values (the zero has one form and no sign); a `Big` is `Hash` and `Ord`, so it is a `Map` key and sorts.

## Bits

```
shl(n)  shr(n)              n >= 0; shr rounds down (-5 >> 1 is -3), as the shift of an Int
bit_and(o) bit_or(o) bit_xor(o) bit_not()     two's complement with endless sign bits: -1 is all ones, bit_not = -x - 1
bit(i) -> Bool   bits() length of |x| in bits   trailing_zeros() zero bits below the lowest 1   count_ones()    (the last three of |x|)
```

(`and`, `or`, `not` are keywords, so the methods are `bit_and`, `bit_or`, `bit_not`.)

## How it works, and what it costs

A `Big` is a sign and the magnitude as little-endian limbs of 30 bits (each an `Int`, so a product of two limbs and the carries stay below 2^63 and nothing is ever checked for overflow). Add, subtract and compare are linear; multiply is schoolbook below 40 limbs (1,200 bits) and Karatsuba above (an unbalanced product is cut into pieces first); divide is Knuth's algorithm D (about as slow as a multiply of the same sizes); `modpow` squares and reduces by division, not Montgomery. Text in base 10 (and any other base) is converted a chunk of about 9 digits at a time, which is quadratic: measured natively on Windows, `3^200000` (317,000 bits) takes 20 ms, its square 36 ms, the 190,849 digits of that square 3 s to write and 0.7 s to read back, a division of the square by the root 0.6 s, a 1,279-bit `modpow` with a 1,000-bit exponent 47 ms. The interpreter is about 20 times slower than native code on this (the repository's 470 test lines: 1.5 s native, 31 s interpreted).

Not here: floating-point conversion (`to_float`), a random `Big`, primality tests (build them on `modpow`), Montgomery or constant-time arithmetic (for secret keys use `std.crypto`, which has its own fixed-size code). In JSON (`@derive(Json)`) a `Big` is the string of its digits (a JSON integer is read too, never a float).
