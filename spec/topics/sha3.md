# Topic: sha3

`std.sha3` (`use std.sha3`): SHA-3 and SHAKE of FIPS 202 in Siqod only: SHA3-224, SHA3-256, SHA3-384, SHA3-512 and the extendable-output functions SHAKE128 and SHAKE256, each as a function of the whole message and as an object that takes the message in pieces. A SHAKE gives as many output bytes as you ask for, and `squeeze` can be called again and again (ML-DSA, SLH-DSA and the samplers of ML-KEM need that). `std.mlkem`, `std.mldsa` and `std.slhdsa` are built on it.

```siqod run
use std.sha3

fn main() {
    let msg = "abc".to_bytes()
    print(sha3.sha3_256(msg).hex())
    var h = sha3.Hasher.new_512()
    h.update("a".to_bytes())
    h.update("bc".to_bytes())
    print(h.digest().hex().byte_slice(0, 32))
    var x = sha3.Xof.shake128()
    x.absorb(msg)
    let first = x.squeeze(10)
    let rest = x.squeeze(30)
    print(first.hex() + rest.hex())
    print(sha3.shake128(msg, 40).hex() == first.hex() + rest.hex())
}
```

```output
3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532
b751850b1a57168a5693cd924b6b096e
5881092dd818bf5cf8a3ddb793fbcba74097d5c526a6d35f97b83351940f2cc844c50af32acd3f2c
true
```

```
sha3_224(b) sha3_256(b) sha3_384(b) sha3_512(b)  -> Bytes (28 32 48 64 bytes)
shake128(b, n) shake256(b, n)                    -> the first n bytes (n < 0 is a panic)
Hasher.new_224() new_256() new_384() new_512()   update(data)   digest()->Bytes   size()
Xof.shake128() shake256()                        absorb(data)   squeeze(n)->Bytes   (any number of calls)
absorbed_state(rate, data, suffix)->List[Int]  keccak_f(mut st)   the sponge itself, for std.mlkem, std.mldsa and std.slhdsa
```

- **Pieces.** `update` and `absorb` take any split of the message, empty pieces included; the result is the same as for the message in one piece (tested for every split of every length around the rates 72, 104, 136, 144 and 168, and for one byte at a time). `digest` can be taken at any time and the hasher goes on. A copy of an object (`let h2 = h`) is an object of its own.
- **Squeezing.** The bytes of `squeeze` follow one another: 10 bytes and then 30 are the first 40 of `shake128(data, 40)`. The first `squeeze` ends the absorbing as in FIPS 202; a later `absorb` is a panic. `squeeze(0)` gives empty bytes and changes nothing.
- **Tests that were run.** The known answers of FIPS 202 (the empty message, `abc`, the 448-bit and 896-bit messages of the NIST examples), hashlib's SHA-3 and SHAKE for every message length from 0 to 400 bytes (all four rates and the bytes around them) and for outputs of 0 to 700 bytes, one million `a`, and the three-way agreement of one shot, in pieces and byte by byte, on the interpreter, natively and on wasm.
- **Constant time.** The permutation is one instruction sequence for every round (no branch, no index by data, no division, no remainder: a test reads the source for `/` and `%`) and the sponge moves bytes by position only; the taint check of the optimized SIR (`siq selfcheck-ct`, 9.158) finds nothing with the message as the secret. Not promised: the machine code below SIR, the interpreter (not constant time at all), and that the bytes of a message leave the memory (a `Bytes` cannot be overwritten; the lanes of the one-shot functions are zeroed before they return).
- **Speed.** About one Keccak permutation per 136 bytes of SHA3-256; natively on one core of an x86-64 Windows machine see `docs/performance.md`. It is portable code (no SHA-3 instruction of the CPU is used).
