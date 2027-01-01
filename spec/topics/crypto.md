# Topic: crypto

`std.crypto` (`use std.crypto`): SHA-256/384/512 (`crypto.sha256(bytes)`, `crypto.digest(alg, bytes)`, `crypto.hasher(alg)` with `update`/`digest`), `crypto.hmac(alg, key, data)`, HKDF, `crypto.equal(a, b)` (constant time for equal lengths), BLAKE2b, X25519, Ed25519 (below), `crypto.aead(Cipher.ChaCha20Poly1305 | Aes128Gcm | Aes256Gcm, key)` with `seal`/`open`, ECDSA and ECDH on P-256 and P-384 (`ecdsa_sign`: nonces of RFC 6979; `ecdsa_public`, `ecdh`, `ecdsa_verify`), RSA verification (`rsa_verify`: modulus 64 to 2,048 bytes, odd exponent of 3 or more in 8 bytes, else `false`); and passwords, below. Contracts (a wrong size panics naming the range): `aead` takes a key of `alg.key_size()` bytes, `seal`/`open` a 12-byte nonce, `seal` at most `alg.max_plain()` bytes (2^36 - 32 GCM, 2^38 - 64 ChaCha20-Poly1305), `chacha20` a 32-byte key, a 12-byte nonce and a counter 0 to 2^32 - 1 that the data does not carry past it, `x25519` and `x25519_base` 32-byte values (a low-order point gives 32 zeros: refuse it), `hkdf_expand` 0 to 255 digests, an ECDSA key 32 or 48 bytes (0 < key < order). `siq api std.crypto` lists all. Random bytes: `siq topic rand`.

## Ed25519 signatures (RFC 8032)

```siqod run
use std.crypto

fn main() {
    let seed = Bytes.of([7] * 32)
    let public = crypto.ed25519_public(seed)
    let msg = "hello".to_bytes()
    let sig = crypto.ed25519_sign(seed, msg)
    print(crypto.ed25519_verify(public, msg, sig))
    print(crypto.ed25519_verify(public, "hellp".to_bytes(), sig))
}
```

```output
true
false
```

- `ed25519_public(seed)` (32 bytes) and `ed25519_sign(seed, msg)` (64 bytes, `R` then `S`, deterministic) take the 32-byte private seed and nothing else, so a signature cannot be made under a key that is not the seed's; another seed length is a panic.
- `ed25519_verify(public, msg, sig) -> Bool` never panics: a wrong length is false. It is strict: `S` below the group order, canonical encodings of the key and of `R` (RFC 8032 5.1.3), a public key of small order refused (OpenSSL takes it), the cofactorless equation `[S]B = R + [k]A`. A key of mixed order is accepted when the equation holds. Pure Ed25519 only (no context, no prehash).
- Signing and the public key are constant time (masked swaps, no branch or index on the seed); verification is on public data and is not. About 2.5 ms to sign and 1.1 ms to verify natively; 0.8 s and 0.3 s on the interpreter.

## Passwords: store `password_hash`, check `password_verify`

```siqod run
use std.crypto

fn main() {
    let params = crypto.PasswordParams.Argon2id { memory_kib: 32, passes: 1, lanes: 1 }
    let stored = crypto.password_hash("correct horse", params)
    print(stored.starts_with("$argon2id$v=19$m=32,t=1,p=1$"))
    print(crypto.password_verify("correct horse", stored))
    print(crypto.password_verify("wrong", stored))
    print(crypto.password_needs_rehash(stored, crypto.password_defaults()))
}
```

```output
true
true
false
true
```

- `crypto.password_hash(pw, params) -> Str !rand` writes a PHC string with a fresh 16-byte salt from `std.rand` and 32 bytes of hash (64 for PBKDF2-SHA512): `$argon2id$v=19$m=65536,t=3,p=1$salt$hash`, `$scrypt$ln=15,r=8,p=1$salt$hash`, `$pbkdf2-sha256$i=600000,l=32$salt$hash` (standard base64, no padding). Store the string whole; it carries algorithm, cost and salt. `crypto.password_hash_with_salt(pw, params, salt)` is the same with your salt (at least 8 bytes), no effect. The password is its UTF-8 bytes.
- `crypto.PasswordParams`: `Argon2id { memory_kib, passes, lanes }`, `Scrypt { log_n, r, p }`, `Pbkdf2 { hash, iterations }` (`Sha256` or `Sha512`). `crypto.password_defaults()` is Argon2id with 64 MiB, 3 passes, 1 lane (RFC 9106's second choice; about 0.4 s natively, over a minute on the interpreter: in a `test` use `crypto.password_params_for_tests()`, Argon2id with 32 KiB and 1 pass, milliseconds, never for a stored password). OWASP also lists scrypt `log_n: 17, r: 8, p: 1` and PBKDF2-SHA256 with 600,000 iterations (only where a FIPS algorithm is required).
- `crypto.password_verify(pw, phc) -> Bool`: true only for the password the string was made from. It is false for a text that is not a hash (no trap, whatever the bytes) and for a hash that asks for more than the limits. It reads `argon2id`, `argon2i`, `argon2d` (version 19), `scrypt`, `pbkdf2-sha256` and `pbkdf2-sha512` strings, so hashes written by other libraries in these forms work. The derived hash is compared with `crypto.equal`.
- `crypto.password_check(pw, phc, limits) -> Res[Bool, crypto.PasswordErr]` tells `Malformed`, `Unsupported` (`$2b$`, another version) and `TooCostly` apart. **Limits** (`crypto.password_limits()`, a `crypto.PasswordLimits` you can change): 1 GiB of memory (for scrypt `128 * 2^log_n * r`), 10 passes, 16 lanes (and scrypt `p`), 10,000,000 PBKDF2 iterations, salt and hash up to 256 bytes, numbers of at most 9 digits with no sign and no leading zero. A hash from a database or a request can no longer make the server take a gigabyte.
- `crypto.password_needs_rehash(phc, params) -> Bool`: after a good login, make the hash again when this is true (another algorithm or cost, or not a hash this library reads).
- Never compare PHC strings or hashes with `==`: the salt differs on every call.

## The functions underneath

| Call | Notes |
|---|---|
| `crypto.pbkdf2(alg, password, salt, iterations, len)` | RFC 8018, HMAC over `Sha256`, `Sha384` or `Sha512`; a round costs two compressions |
| `crypto.scrypt(password, salt, n, r, p, len)` | RFC 7914, `n` a power of two; memory `128 * n * r` bytes |
| `crypto.argon2(kind, password, salt, memory_kib, passes, lanes, len)` | RFC 9106, `kind` is `crypto.Argon2Type.Argon2d \| Argon2i \| Argon2id`; `crypto.argon2_keyed(..)` adds the secret and associated data. Lanes run one after the other |
| `crypto.blake2b(data, len, key)` | RFC 7693, `len` 1 to 64, `key` empty or up to 64 bytes |

They panic on numbers out of range (a salt under 8 bytes for Argon2, `memory_kib < 8 * lanes`); `password_check` checks the numbers of an untrusted string before it calls them. Numbers and keys from outside go to `try_argon2`, `try_argon2_keyed`, `try_x25519`, `try_x25519_base`: `Err(crypto.ParamError{name, why})` (`mlkem` answers `Res`); the panics are for a program's own constants.

## Cost, and what is constant time

Natively on one core (x86-64): Argon2id 64 MiB, 3 passes about 0.4 s; scrypt `log_n: 15, r: 8` 32 MiB about 0.25 s, `log_n: 17` 128 MiB about 1 s; PBKDF2-SHA256 600,000 iterations about 0.4 s; PBKDF2-SHA512 210,000 about 0.2 s. The interpreter is about 200 times slower (Argon2id, 2 MiB, one pass: 0.9 s against 4 ms), so the defaults take over a minute there, and the memory is a list of `Int`s (8 bytes to the word, 64 MiB for 64 MiB).

Constant time (no branch or memory index depends on the secret): SHA-2, HMAC, BLAKE2b, PBKDF2, X25519, Ed25519 signing, ECDSA signing, `ecdsa_public` and `ecdh` (P-256 about 5.5 ms, P-384 about 11 ms; verification and decoding a peer's point are public data and are not), `crypto.equal` and the comparison in `password_verify` (it depends on the lengths only). **Not**, as in every implementation of these algorithms: scrypt and Argon2d, and Argon2id after its first half-pass, read memory at positions the data chooses (a cache-timing channel on the same machine); Argon2i and the first half of Argon2id do not. The password's length and the cost parameters show in the run time. Memory that held a password is freed, not wiped. The code is written here, not audited by others; it is checked against the vectors of RFC 7693, 7914 and 9106 and against OpenSSL (hashlib, `cryptography`) on 347 cases (interpreter, native, wasm).

## Speed

Natively on one core of x86-64 Linux, megabytes a second for a 64 KiB message (`bench/perf/crypto_speed.sq` prints 1 KiB, 64 KiB and 64 MiB):

| | portable code before | now | with the CPU's SHA instructions |
|---|---|---|---|
| SHA-256, HMAC-SHA256 | 149, 145 | 270, 274 | 2,400, 2,230 |
| SHA-512 | 147 | 344 | |
| BLAKE2b | 102 | 429 | |
| ChaCha20-Poly1305 `seal` | 72 | 84 | |
| AES-128-GCM `seal` | 22 | 22 | |

On x86-64, natively, SHA-256 uses the CPU's SHA instructions when `cpuid` reports them; `crypto.use_hardware(false)` switches them off (and the `popcnt` of `popcount` with them), `crypto.use_hardware(true)` allows them again, and both say whether they are in use: the bytes are the same; for tests and measuring. Other targets run portable code. `x.rotr32(n)` and `x.rotr64(n)` on an `Int` rotate right (the low 32 bits, or all 64; `n` modulo the width), one instruction natively (the rounds of SHA-2, BLAKE2b, ChaCha20, Argon2). AES-GCM is the table-free bit-plane code (constant time, about 20 MB/s) and with AES-NI and PCLMULQDQ (x86-64, natively) those instructions, also constant time, about 1,000 MB/s on 1 MiB (`use_hardware(false)` switches them off too). MD5 is not in the library, and SHA-1 only inside `std.ws` for the WebSocket handshake.
