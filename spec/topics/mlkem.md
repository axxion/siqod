# Topic: mlkem

`std.mlkem` (`use std.mlkem`): ML-KEM of FIPS 203 (ML-KEM-512, -768, -1024), the post-quantum key encapsulation, on the SHA-3 functions of `std.sha3`, in Siqod only. A key encapsulation mechanism has no "send my key, you send yours": the receiver makes a key pair and sends the encapsulation key `ek`; the sender runs `encaps(ek)`, which gives a 32-byte shared secret and a ciphertext `ct`, and sends `ct`; the receiver runs `decaps(dk, ct)` and gets the same 32 bytes. Use it next to a classical exchange (a hybrid), never alone, until you have a reason; derive the keys you use from the secret with HKDF (`std.crypto`), never use it as a key unmixed in a protocol you invented.

```siqod run
use std.mlkem

fn main() {
    let p = mlkem.Param.Mlkem768
    let kp = mlkem.keygen_random(p)
    let sent = mlkem.encaps_random(kp.ek).unwrap()
    let got = mlkem.decaps(kp.dk, sent.ct).unwrap()
    print("{p.name()}: ek {kp.ek.len()}, dk {kp.dk.len()}, ct {sent.ct.len()}, secret {sent.secret.len()}")
    print(got.hex() == sent.secret.hex())
    var bad = sent.ct.to_list()
    bad[0] = bad[0] ^ 1
    let other = mlkem.decaps(kp.dk, Bytes.of(bad)).unwrap()
    print(other.hex() == sent.secret.hex())
    print(mlkem.decaps(kp.dk, Bytes.of([1, 2, 3])).show())
    print(mlkem.check_ek(Bytes.of([0] * 1184)).show())
}
```

```output
ML-KEM-768: ek 1184, dk 2400, ct 1088, secret 32
true
false
err(CtLength)
ok(Mlkem768)
```

```
mlkem.Param: Mlkem512 Mlkem768 Mlkem1024   name() from_name(s)->Opt k() ek_size() dk_size() ct_size()   (800 1184 1568, 1632 2400 3168, 768 1088 1568 bytes)
keygen(p, d, z)->Res[KeyPair, Err]      d and z: 32 bytes each, the same keys for the same seeds (the form of the NIST vectors)
keygen_random(p)->KeyPair !rand         d and z from the system's generator
encaps(ek, m)->Res[Encapsulated, Err]   m: 32 bytes, deterministic; the set comes from the size of ek
encaps_random(ek)->Res[Encapsulated, Err] !rand
decaps(dk, ct)->Res[Bytes, Err]         the set comes from the size of dk
check_ek(ek)->Res[Param, Err]  check_dk(dk)->Res[Param, Err]  param_for_ek(ek) param_for_dk(dk)->Opt[Param]
KeyPair { ek, dk }   Encapsulated { secret, ct }   (Show writes <redacted> for the secrets; no Eq; the fields are plain Bytes: do not print them)
Err: SeedLength EkLength EkModulus DkLength DkHash CtLength        (Show, Eq)
SHA-3 and SHAKE are `std.sha3` only (`siq topic sha3`); this module has no copy of them
ntt inv_ntt mul_ntt compress decompress reduce byte_encode byte_decode sample_ntt sample_cbd   the algorithms of FIPS 203 section 4, for tests
```

- **Checks, as errors and never traps.** `keygen` and `encaps` refuse a seed or message that is not 32 bytes (`SeedLength`). `encaps` runs the checks of FIPS 203 7.2 on the key: a size that is none of the three (`EkLength`), a number of 3329 or more among the 12-bit numbers of the vector (`EkModulus`). `decaps` runs 7.3: the size of `dk` (`DkLength`), the SHA3-256 of the encapsulation key inside `dk` against the hash stored in it (`DkHash`), the 7.2 modulus check on that key (`EkModulus`), the size of the ciphertext for that set (`CtLength`). A key of the wrong set for a ciphertext is `CtLength`. If your protocol fixes the set, compare `check_ek(ek)` with it (`ok(Mlkem768)`) before use: the size alone picks the set.
- **Implicit rejection.** A ciphertext of the right size that was not made for the key (damaged, or an attacker's) is not an error: `decaps` returns `SHAKE256(z, ct)`, a key that looks random and that the sender does not have, and the handshake fails later at the first message that uses it. Do not turn it into an error that tells the peer apart: that is the oracle the design removes. Both paths run all the same steps and compare the whole ciphertext with a mask.
- **`m` and the seeds are the secret.** `encaps(ek, m)` with a message you chose is for tests; a message used twice with one key gives the same secret. In a program use `encaps_random`. `keygen(p, d, z)` is the key: store `d` and `z` (64 bytes) and make `dk` again, or store `dk`.
- **Tests that were run.** All of NIST ACVP for ML-KEM (keyGen 75, encapsulation 75, decapsulation 30, the two key checks 60, and the `tr1` files: 126 decapsulations, 75 encapsulations, 60 key checks) and all of Wycheproof (`mlkem_*_test`, `_encaps_test`, `_keygen_seed_test`, `_semi_expanded_decaps_test`: 1,725 cases with ciphertexts and keys of the wrong size, keys that are not reduced, a changed hash and every modification of a ciphertext that must be rejected) pass; the files are not in the repository (`SIQ_ACVP_DIR`, `SIQ_WYCHEPROOF_DIR` name them, a test skips with a message without them), a few of each are in `compiler/tests/mlkem`. The transform, the product, the compression over every input and the samplers are checked against plain definitions, and round trips over many seeds on the three sets.

## Constant time, and what is not promised

The source has no branch and no index that depends on a secret, and no division or remainder at all (the "KyberSlash" class of timing attacks: a division by 3329 of a secret value): reduction modulo 3329, compression and decompression are a multiplication by a constant and a shift, exact for the whole range used (checked for every input); sums and differences are put back in range with a mask (`(x - 3329) >> 63`); the comparison of the ciphertext in `decaps` and the choice between the key and the key of the implicit rejection are masks over all 32 and all `ct` bytes; the arithmetic of the secret path uses `wrap_add`, `wrap_sub` and `wrap_mul`, so that no overflow check (a branch) is made on a secret. What depends on public data only: the sizes, the loops, the rejection sampling of the matrix (its seed is in the public key), the key checks. Checked: the machine code of a Linux build was read: no `div` or `idiv` in any function of the module, the compare and select of `decaps` are `xor`, `or` and `and` with no branch, the butterfly of the transform is multiplications, `sar` and `and` (every `jo` and bounds test in it and in the noise sampler follows arithmetic on loop counters and offsets only), and the test `the_module_has_no_division_and_no_remainder` reads the source. This is a reading of one build, not a proof for every build.

Not promised, and the reason: the language cannot yet guarantee that the compiler keeps a mask a mask and a multiplication a multiplication of the same time (`siq selfcheck-ct` of 9.158, the taint check of the optimized SIR, finds nothing in the secret path and is a test, but it does not see the machine code below SIR); the interpreter is not constant time at all (use a native build); the library has not been audited by anyone else. Memory: the lists that hold the secret vector, the noise and the intermediate values are overwritten with zeros before the function returns (the Linux build calls the zeroing function and does not inline it or drop it: 17 calls in key generation, encryption, decryption and `decaps`; an optimizer that learns to drop a store that is never read would drop them), but `Bytes` cannot be changed, so `d`, `z`, `dk`, `m`, the shared secret and the hashes made on the way stay in memory until it is reused, and a copy the runtime made is not reached.

## Speed

Natively, one core of an x86-64 Windows machine (microseconds, the least mean of 40 rounds of 20 calls; the machine was busy with other work): ML-KEM-512 `keygen` 39, `encaps` 47, `decaps` 68; ML-KEM-768 63, 74, 103; ML-KEM-1024 96, 109, 148. A plain C reference is of the order of tens of microseconds for ML-KEM-768 on such a core (from published figures that were not at hand here; no C was run), so this is a small factor behind it, and C with vector instructions is about an order of magnitude faster. SHA-3 of 1,000 bytes takes about 12 microseconds. The interpreter is about a thousand times slower (about 0.1 s for each of the three calls): use a native build.

## Hybrid with X25519 in TLS

`std.tls` has the group `X25519MLKEM768` (0x11EC, draft-ietf-tls-ecdhe-mlkem, item 9.445), offered first and taken first by default: `tls.Options.pq` and `tls.Identity.pq` are `tls.Pq.Prefer`, `Off` or `Require`, and `conn.group()` names the group agreed. The client share is the `ek` of 1184 bytes then the X25519 share of 32 (1216); the server share is the `ct` of 1088 then its X25519 share (1120); the secret is the ML-KEM secret then the X25519 secret (64 bytes), the (EC)DHE input of the key schedule. A wrong length, a key that fails the modulus check and an all-zero X25519 secret are `illegal_parameter`; any other ML-KEM failure is `internal_error`. A server that has the group first and a client that lists it without a share: a HelloRetryRequest asks for it. The seeds of the ML-KEM key are drawn apart from the X25519 key (a quantum computer finds the X25519 key from its share). Interop: node and OpenSSL 3.5 (`compiler/tests/tls_hybrid.rs`).
