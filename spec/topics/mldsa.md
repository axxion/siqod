# Topic: mldsa

`std.mldsa` (`use std.mldsa`): ML-DSA of FIPS 204 (ML-DSA-44, -65, -87), the post-quantum digital signature, on the SHAKE of `std.sha3`, in Siqod only. A signer makes a key pair from a 32-byte seed, signs a message (with an optional context string of up to 255 bytes) with the private key `sk`, and anyone with the public key `pk` checks it. The set is picked by the key sizes (pk 1312, 1952, 2592 bytes; signature 2420, 3309, 4627): ML-DSA-65 is the usual choice (security category 3). Use it next to a classical signature (both must verify) while the world moves, and use `std.slhdsa` (`siq topic slhdsa`), whose security rests on a hash function only, for roots and releases you want to outlive a break of the lattices.

```siqod run
use std.mldsa

fn main() {
    let p = mldsa.Param.Mldsa65
    let kp = mldsa.keygen_random(p)
    let msg = "release 1.2.0".to_bytes()
    let ctx = "siqod release".to_bytes()
    let sig = mldsa.sign_hedged(kp.sk, msg, ctx).unwrap()
    print("{p.name()}: pk {kp.pk.len()}, sk {kp.sk.len()}, signature {sig.len()}")
    print(mldsa.verify(kp.pk, msg, sig, ctx))
    print(mldsa.verify(kp.pk, msg, sig, Bytes.of([])))
    print(mldsa.verify(kp.pk, "release 1.2.1".to_bytes(), sig, ctx))
    print(mldsa.sign(kp.sk, msg, Bytes.of([0] * 256), Bytes.of([0] * 32)).show())
    print(mldsa.check_pk(Bytes.of([0] * 1952)).show())
}
```

```output
ML-DSA-65: pk 1952, sk 4032, signature 3309
true
false
false
err(CtxLength)
ok(Mldsa65)
```

```
mldsa.Param: Mldsa44 Mldsa65 Mldsa87   name() from_name(s)->Opt k() l() pk_size() sk_size() sig_size()
keygen(p, xi)->Res[KeyPair, Err]        xi: 32 bytes, the same keys for the same seed (the form of the NIST vectors)
keygen_random(p)->KeyPair !rand         xi from the system's generator
sign(sk, msg, ctx, rnd)->Res[Bytes, Err]   rnd: 32 bytes; sign_deterministic(sk, msg, ctx) is rnd of zeros
sign_hedged(sk, msg, ctx)->Res[Bytes, Err] !rand      the default of the standard: rnd fresh from the system
verify(pk, msg, sig, ctx)->Bool         false for every bad input (sizes, a context over 255 bytes, a bad hint), never a trap
sign_prehash(sk, msg, ctx, ph, rnd)  sign_prehash_hedged(sk, msg, ctx, ph)  verify_prehash(pk, msg, sig, ctx, ph)   HashML-DSA
Prehash: Sha256 Sha384 Sha512 Sha3x224 Sha3x256 Sha3x384 Sha3x512 Shake128 Shake256   name() from_name(s) oid_last() digest(m)
sign_internal(sk, mp, rnd)  verify_internal(pk, mp, sig)  sign_mu(sk, mu, rnd)  verify_mu(pk, mu, sig)   the standard's internal functions, for protocols that build M' or mu
check_pk(pk)->Res[Param, Err]  check_sk(sk)->Res[Param, Err]  param_for_pk(pk) param_for_sk(sk)->Opt[Param]
KeyPair { pk, sk }   (Show writes <redacted> for the secrets; no Eq; the fields are plain Bytes: do not print them)
Err: SeedLength PkLength SkLength SkRange SigLength CtxLength MuLength Rounds        (Show, Eq, text())
ntt inv_ntt mul_ntt reduce power2round decompose make_hint use_hint rej_ntt_poly rej_bounded_poly sample_challenge expand_mask_for   the algorithms of FIPS 204, for tests
```

- **Hedged or deterministic.** Both verify the same way. `sign_hedged` mixes 32 fresh bytes into the signature randomness, so a fault or a timing attack that needs the same input twice gets none; `sign_deterministic` gives the same bytes for the same key, message and context, and leaks timing of the message (not of the key): use it only where there is no generator or a test needs it. Pass your own `rnd` to `sign` for a seeded test (`rand.seeded`).
- **Pure or pre-hash.** `sign` signs the message itself, with the context in front; the standard prefers it. `sign_prehash` signs the digest of the message under `ph` with its object identifier in front, for a message too large to hold: the verifier must name the same `ph`, and a pure signature never verifies as a pre-hash one or the other way round. `Prehash` has no SHA-224, SHA-512/224 and SHA-512/256 because `std.crypto` has no such function.
- **Context.** `ctx` binds a signature to a use ("siqod release"): a signature made with one does not verify with another. Empty is the default; more than 255 bytes is `CtxLength` (and `false` in `verify`).
- **Errors, never traps.** `keygen`, `sign*` refuse a seed or `rnd` that is not 32 bytes (`SeedLength`), a private key of a wrong size (`SkLength`) or with a coefficient of `s1` or `s2` outside -eta to eta (`SkRange`: a key key generation cannot make), a `mu` that is not 64 bytes (`MuLength`). `Rounds` is the 1,000-round limit of the signing loop that the standard allows (the chance for a valid key is below 2^-300). The set of `sk` and `pk` comes from the size: if your protocol fixes the set, compare `check_pk(pk)` with it first.
- **Tests that were run.** All of NIST ACVP for ML-DSA: keyGen 75, sigGen 360 and sigGen `tr1` 720 (seed and expanded keys; pure, pre-hash, internal and external mu; deterministic and hedged), sigVer 180, of which 1,258 run and 77 use SHA-224, SHA-512/224 or SHA-512/256 and are skipped; all of Wycheproof (`mldsa_*_sign_seed_test`, `_sign_noseed_test`, `_verify_test`: 1,138 cases with a changed signature, a non-canonical hint, a `z` over the bound, a context over 255 bytes, a key of the wrong size or range). The files are not in the repository (`SIQ_ACVP_DIR`, `SIQ_WYCHEPROOF_DIR`), a few of each are in `compiler/tests/mldsa`. Power2Round, Decompose and UseHint equal the definition (`/` and `%`) for every residue modulo q, the transform equals the school-book product, the samplers equal the bit-by-bit text. OpenSSL 3.5 and node 24 sign what Siqod verifies and the other way round, deterministic and hedged, with and without a context, and the deterministic signatures are the same bytes.

## Constant time, and what is not promised

No division or remainder at all (a test reads the source): the reduction modulo q = 8380417 is the identity 2^23 = 2^13 - 1 applied three times and a masked subtraction; Power2Round, Decompose and HighBits are masks, a multiplication by a constant and a shift (a plain division by 2 gamma2 would be the KyberSlash class of leak); no branch and no index depends on the key. Two things FIPS 204 leaves public, and they branch: **the rejection loop of signing** (the number of rounds, hence the time of a signature, is public; a rejected round is independent of the key by the standard's argument, and the norms are taken over every coefficient with masks, with no early exit) and **the rejection of half bytes when `s1` and `s2` are sampled** (a thrown-away half byte is independent of the kept ones). `siq selfcheck-ct` (9.158) reports exactly these, 11 findings in `check_sk`, `sign_core` (2), `rej_bounded_poly_at` (2), `rej_ntt_poly_at`, `sample_in_ball` (4: the challenge comes from the public hash) and `hint_pack`, and the test fails on any other; its mutants (a branch on a coefficient of `s1`, a remainder, an early exit on the first bad coordinate) are reported. The machine code of a Linux build was read: no `div` or `idiv`, the butterfly is `imul`, `sar`, `and` and adds. Not promised: any other build of the compiler, the machine's multiplier, the interpreter (not constant time at all: use a native build), and that the code was audited by anyone else. The secret lists are overwritten with zeros before a function returns; `Bytes` cannot be, so `xi`, `sk` and the hashes made on the way stay in memory until it is reused.

## Speed

Natively, one core of an x86-64 Windows machine, microseconds (least mean of 20 rounds of 10 calls): ML-DSA-44 `keygen` 177, `sign` 765, `verify` 148; ML-DSA-65 275, 909, 230; ML-DSA-87 390, 1027, 405. The interpreter is about a thousand times slower (seconds a signature).
