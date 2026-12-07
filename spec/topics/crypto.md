# Topic: crypto

`std.crypto` (`use std.crypto`): SHA-256/384/512 (`crypto.sha256(bytes)`, `crypto.digest(alg, bytes)`, `crypto.hasher(alg)` with `update`/`digest`), `crypto.hmac(alg, key, data)`, HKDF, `crypto.equal(a, b)` (constant time for equal lengths), BLAKE2b, X25519, `crypto.aead(Cipher.ChaCha20Poly1305 | Aes128Gcm | Aes256Gcm, key)` with `seal`/`open`, ECDSA and RSA verification; and passwords, below. `siq api std.crypto` lists everything. Random bytes: `siq topic rand`.

## Passwords: store `password_hash`, check `password_verify`

```siqod run
use std.crypto
use std.rand

fn main() {
    with rand = rand.seeded(1) {
        let params = crypto.PasswordParams.Argon2id { memory_kib: 32, passes: 1, lanes: 1 }
        let stored = crypto.password_hash("correct horse", params)
        print(stored)
        print(crypto.password_verify("correct horse", stored))
        print(crypto.password_verify("wrong", stored))
        print(crypto.password_needs_rehash(stored, crypto.password_defaults()))
    }
}
```

```output
$argon2id$v=19$m=32,t=1,p=1$wVwCiewtCpFn7I5loY3rvg$C9PrZnpJi9bs01Ai6ED0L4/CJtV4ok8Q2mZd3LByE4E
true
false
true
```

- `crypto.password_hash(pw, params) -> Str !rand` writes a PHC string with a fresh 16-byte salt from `std.rand` and 32 bytes of hash (64 for PBKDF2-SHA512): `$argon2id$v=19$m=65536,t=3,p=1$salt$hash`, `$scrypt$ln=15,r=8,p=1$salt$hash`, `$pbkdf2-sha256$i=600000,l=32$salt$hash` (standard base64, no padding). Store the string whole; it carries algorithm, cost and salt. `crypto.password_hash_with_salt(pw, params, salt)` is the same with your salt (at least 8 bytes), no effect. The password is its UTF-8 bytes.
- `crypto.PasswordParams`: `Argon2id { memory_kib, passes, lanes }`, `Scrypt { log_n, r, p }`, `Pbkdf2 { hash, iterations }` (`Sha256` or `Sha512`). `crypto.password_defaults()` is Argon2id with 64 MiB, 3 passes, 1 lane (RFC 9106's second choice; about 0.4 s natively, over a minute on the interpreter: use small parameters in tests). Raise memory when the server can afford it; OWASP also lists scrypt `log_n: 17, r: 8, p: 1` and PBKDF2-SHA256 with 600,000 iterations (use it only where a FIPS algorithm is required).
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

They panic on numbers out of range (a salt under 8 bytes for Argon2, `memory_kib < 8 * lanes`); `password_check` checks the numbers of an untrusted string before it calls them.

## Cost, and what is constant time

Natively on one core (x86-64): Argon2id 64 MiB, 3 passes about 0.4 s (roughly 480 MiB/s of memory filled); scrypt `log_n: 15, r: 8` 32 MiB about 0.25 s, `log_n: 17` 128 MiB about 1 s; PBKDF2-SHA256 600,000 iterations about 0.7 s; PBKDF2-SHA512 210,000 about 0.4 s. The interpreter is about 200 times slower (Argon2id, 2 MiB, one pass: 0.9 s against 4 ms), so the defaults take over a minute there, and the memory is a list of `Int`s (8 bytes to the word, 64 MiB for 64 MiB).

Constant time (no branch or memory index depends on the secret): SHA-2, HMAC, BLAKE2b, PBKDF2, `crypto.equal` and the comparison in `password_verify` (it depends on the lengths only). **Not**, as in every implementation of these algorithms: scrypt and Argon2d, and Argon2id after its first half-pass, read memory at positions the data chooses (a cache-timing channel for an attacker on the same machine); Argon2i and the first half of Argon2id do not. The length of the password and the cost parameters show in the run time. Memory that held a password is freed, not wiped. The code is written here and not audited by anyone else; it is checked against the vectors of RFC 7693, 7914 and 9106 and against OpenSSL (hashlib, `cryptography`) on 347 cases on the interpreter, natively and on wasm.
