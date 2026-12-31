# Topic: slhdsa

`std.slhdsa` (`use std.slhdsa`): SLH-DSA of FIPS 205, the stateless hash-based signature, for the six SHAKE parameter sets (`SLH-DSA-SHAKE-128s`, `-128f`, `-192s`, `-192f`, `-256s`, `-256f`), on the SHAKE256 of `std.sha3`, in Siqod only. Its security rests on a hash function and nothing else (no lattice, no number theory), which is why it is the hedge next to `std.mldsa` (`siq topic mldsa`) and the classical signatures: for a root key, a release, firmware, a registry. The price is size and time: a signature is 7,856 to 49,856 bytes and signing takes up to seconds (table below). **The set is an argument** (`p` first), not read from the key: `128s` and `128f` have keys of the same size. `s` is small (short signature, slow to sign), `f` is fast (a signature twice as long or more).

```siqod run
use std.slhdsa

fn main() {
    let p = slhdsa.Param.Shake128f
    let kp = slhdsa.keygen(p, Bytes.of([1] * 16), Bytes.of([2] * 16), Bytes.of([3] * 16)).unwrap()
    print("{p.name()}: pk {kp.pk.len()}, sk {kp.sk.len()}, signature {p.sig_size()}")
    print(kp.pk.hex())
    print(slhdsa.check_pk(p, kp.pk).show())
    print(slhdsa.check_sk(p, kp.pk).show())
    print(slhdsa.keygen(p, Bytes.of([1] * 15), Bytes.of([2] * 16), Bytes.of([3] * 16)).err().show())
}
```

```output
SLH-DSA-SHAKE-128f: pk 32, sk 64, signature 17088
0303030303030303030303030303030372e8a228409ff5093a981b1f4d45365f
ok(())
err(SkLength)
some(SeedLength)
```

```siqod
use std.slhdsa

fn release(msg: Bytes) -> Bytes !rand {
    let p = slhdsa.Param.Shake128s
    let kp = slhdsa.keygen_random(p)
    let sig = slhdsa.sign_hedged(p, kp.sk, msg, "siqod release".to_bytes()).unwrap()
    sig
}
```

```
slhdsa.Param: Shake128s Shake128f Shake192s Shake192f Shake256s Shake256f   name() from_name(s)->Opt n() h() d() hp() pk_size() sk_size() sig_size()
keygen(p, sk_seed, sk_prf, pk_seed)->Res[KeyPair, Err]   n bytes each (16, 24, 32), the same keys for the same seeds (the form of the NIST vectors)
keygen_random(p)->KeyPair !rand                  the three seeds from the system's generator
sign(p, sk, msg, ctx, addrnd)->Res[Bytes, Err]   addrnd: n bytes; sign_deterministic(p, sk, msg, ctx) uses PK.seed; sign_hedged(p, sk, msg, ctx) !rand
verify(p, pk, msg, sig, ctx)->Bool               false for every bad input (sizes, a context over 255 bytes), never a trap
sign_prehash(p, sk, msg, ctx, ph, addrnd)  sign_prehash_hedged(p, sk, msg, ctx, ph)  verify_prehash(p, pk, msg, sig, ctx, ph)   HashSLH-DSA, ph: mldsa.Prehash
sign_internal(p, sk, mp, addrnd)  verify_internal(p, pk, mp, sig)    the standard's internal functions (M' built by the caller)
check_pk(p, pk)->Res[(), Err]  check_sk(p, sk)  KeyPair { pk, sk }  (Show hides sk; no Eq; sk is plain Bytes: do not print it)   Err: SeedLength PkLength SkLength SigLength CtxLength
tweakable_hash(pk_seed, adrs, m)->Bytes          SHAKE256(PK.seed, ADRS, M) of n bytes, the function the signing code does on lanes: for tests
```

- **Which set.** Measured natively (table), a signature of `128s` takes about 1.2 seconds and has 7,856 bytes: that is the set for what is signed rarely and checked often (a release, a root, a registry entry, firmware); `128f` signs in 57 ms with 17,088 bytes, for where signing is frequent. `192` and `256` (categories 3 and 5) cost twice and three times as much and only a policy that asks for them should pay: they are the same code. Do not offer all six as equals.
- **Hedged or deterministic.** `sign_hedged` mixes n fresh bytes into the randomizer; `sign_deterministic` uses PK.seed (the standard's deterministic variant): the same bytes for the same key, message and context. Both verify the same way. Pass your own `addrnd` to `sign` for a seeded test.
- **Pure or pre-hash.** `sign` signs the message with the context in front; `sign_prehash` signs the digest of the message under `ph` (`mldsa.Prehash`: SHA-256, -384, -512, SHA3-224 to -512, SHAKE128, SHAKE256; SHA-224, SHA-512/224 and SHA-512/256 are not in `std.crypto`) with its object identifier in front. The two never verify as each other.
- **Not here.** The six SHA-2 sets of the standard (`SLH-DSA-SHA2-*`) and the `-24` sets of later NIST drafts. Keys are the standard's 2 n and 4 n bytes: the private key holds the seeds, so keep it as secret as the seed.
- **Tests that were run.** All of NIST ACVP for the six SHAKE sets: keyGen 60 and 60 (`tr1`), sigGen 276 and 276 (`tr1`), sigVer 230 and 231 (`tr1`), pure, pre-hash and internal, deterministic and hedged (the tests of the SHA-2 sets, the `-24` sets and the three missing hashes are counted as skipped, not passed); the files are not in the repository (`SIQ_ACVP_DIR`), a few vectors per set are in `compiler/tests/slhdsa` and signed natively on every run. The hash of the lanes is checked against SHAKE256 of the joined bytes, round trips with a changed byte in the randomizer, FORS, hypertree and the last byte, and key generation and verification run on the interpreter, natively and on wasm with the same lines. OpenSSL 3.5 and node 24 sign what Siqod verifies and the other way round for all six sets, deterministic and hedged, with and without a context, and the deterministic signatures are the same bytes.

## Constant time, and what is not promised

A secret (SK.seed, SK.prf and the values made from them) enters this scheme only as an input of SHAKE256: there is no arithmetic on it at all, no division, no remainder, no table index and no branch (a test reads the source for `/` and `%`, and `siq selfcheck-ct` finds nothing in the functions that make and hash the secret values). What branches and indexes is the numbers made from the message digest `H_msg(R, PK.seed, PK.root, M)`: the leaf and tree of the hypertree, the digits of a hash chain, the leaves of FORS. They are public by design (the signature shows each, and the verifier recomputes them from R and the message); the checker marks them tainted because R is made from `SK.prf`, and lists exactly those functions (the test pins the list); a branch on a seed byte, as a mutant, is reported. Not promised: the machine code below SIR, the interpreter (not constant time at all), another build of the compiler, an audit by anyone else. The seeds are lists of lanes overwritten with zeros before a function returns; `Bytes` cannot be, so the keys, the seeds and the randomizer in `Bytes` stay in memory until it is reused.

## Speed

Natively, one core of an x86-64 Windows machine with nothing else running (microseconds for `keygen` and `verify`, milliseconds for `sign`, least mean of a few rounds): `128s` keygen 155 ms, sign 1,229 ms, verify 1.2 ms; `128f` 2.4 ms, 57 ms, 3.4 ms; `192s` 243 ms, 2,130 ms, 1.7 ms; `192f` 3.6 ms, 95 ms, 4.9 ms; `256s` 228 ms, 3,034 ms, 3.5 ms; `256f` 17 ms, 301 ms, 7.6 ms. About 0.55 microseconds a hash (one Keccak permutation on lanes, nothing allocated). The interpreter is about a thousand times slower: do not sign on it.
