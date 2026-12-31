# Topic: secret

`std.secret` (`use std.secret`): `Secret[T]` holds one value (a `Str`, `Bytes`, a list, a struct, anything) so that nothing of the library writes it by accident: not `"{x}"`, `print`, `log.*`, a panic or trap text, the failure text of `siq test`, `json.encode`, CBOR, TOML, a save slot or a network write. The only way to the value is `reveal()`, a plain function that is counted and easy to find with grep. Use it for keys, tokens, passwords and anything a log must never show.

```siqod run
use std.secret

@derive(Show)
struct Login {
    user: Str
    key: secret.Secret[Str]
}

fn main() {
    let key = secret.Secret.new("hunter2")
    let login = Login { user: "ana", key: key }
    print(login)
    print("{[key, key]}")
    print(key.equal_text(secret.Secret.new("hunter2")))
    print(secret.releases())
    let text = key.reveal()
    print("{text.byte_len()} {secret.releases()}")
}
```

```output
Login { user: "ana", key: <redacted> }
[<redacted>, <redacted>]
true
0
7 1
```

```
secret.Secret.new(x) -> Secret[T]      any T: Str, Bytes, List[Int], a struct ...
s.reveal() -> T                        the one release: counted, never a machine fix
a.equal(b) -> Bool                     Secret[Bytes], constant time (crypto.equal); no release
a.equal_text(b) -> Bool                Secret[Str], the same
secret.releases() -> Int               how many reveal calls so far (one counter per program)
secret.REDACTED                        "<redacted>", what Show writes
```

## What it closes

| Channel | A `Secret` |
|---|---|
| `"{s}"`, `s.show()`, `s.to_str()`, `print(s)`, inside a struct, list, `Map`, `Opt`, `Res`, error value or closure result | writes `<redacted>` (a type of yours without `Show` still prints its fields, and the field prints the marker) |
| `log.info("{s}")`, `panic("..{s}")`, `main` returning `err(e)`, `siq test` failure text (`assert a == b` with an `Eq` of yours), `siq bench`, the trace of `siq test --sim` | the marker, or nothing: those texts are made by `Show` |
| `json.encode`, `@derive(Json)`, `json.to_value`, `cbor.from_json(json.to_value(x))`, `save_json` | compile error `E0428`: a struct that holds a `Secret` has no JSON form, so the derive names the field |
| `==`, `<`, `@derive(Eq)`, `@derive(Ord)`, `@derive(Hash)` | compile error `E0428`: compare with `a.equal(b)` |
| `log.info(s)`, `fs.write_text(p, s)`, `c.write(s)`, `toml.Value.Text(s)`, `"a" + s` | type error: a `Secret` is not a `Str` |

Built in the same way: the value sits behind a closure, which has no JSON form, no equality and no order, so the compiler's own rules refuse what a library function would otherwise have to remember to refuse. `siq fix` never offers `reveal` (no fix of any diagnostic writes a name of the table of releases in `selfhost/src/releases.sq`, tested); the fix of a refusal is to leave the value in its wrapper.

The library's own values that hold a key, a password or a session secret (the key pairs of `mlkem`, `mldsa` and `slhdsa`, `crypto.Aead`, the hashers, `tls.Identity`, `pg.Core`, `netplay`, `save.Format`, `proc.Command`, the hpack and h2 state) have a `Show` of their own that writes `<redacted>`; `http`, `ws` and `web` write it for the values of the authorization, cookie and API key headers. A field that is plain `Bytes` or `Str` (`kp.dk`, a header list, a URL with a token in its query) prints as any other.

## `reveal`, the count, `--sim`

`reveal` is the one release. Every call adds one to `secret.releases()`. Under `siq test --sim` it also draws one number (bound 2) from the seed's stream, so a release shows as `draw 2 -> n` in the `--trace` file and changes the trace hash: a test can pin the number of releases. `equal` and `equal_text` read both values without counting a release (only the one bit of the answer leaves; see the oracle below). The counter is one word per program, added to with one atomic step: exact on every thread, `par_map` and `task.pool` included (9.749; before, a load and a store lost about a fifth of the releases of 1000 parallel calls).

```
siq test --sim --seed 1 --trace run.txt     # a release is a line `draw 2 -> 0`
siq check --json                             # `"releases":{"count":N,"files":[..],"sites":[..]}`: every `reveal` and `[[raw x]]` of the program, by file and line
grep -n "reveal(" src/*.sq                   # the same by text
```

## What it does not promise

- **Explicit secrecy only.** The library's formatters, encoders and logs never write the value (the canary table in `compiler/tests/secret` proves each channel, on the interpreter and natively). It is not noninterference: a branch on the revealed value, its length, a trap it causes and timing are not covered, and a program may write `reveal()` into a log itself.
- **`equal` is an oracle.** It counts no release and is not noninterference: one bit leaves per call, so a program that can call `equal` or `equal_text` with guesses of its own finds a short value by trying candidates, with `secret.releases()` still 0 (9.749 pins it in `compiler/tests/secret.rs`). Do not give a caller a way to compare a `Secret` with input it chooses unless it may learn the value; the count of `reveal` is not a bound on what is learned.
- **No zeroisation.** The bytes stay in memory until the last owner is gone and are not overwritten, in a register, a copy or a closure. Memory scrubbing is a different feature (open item 9.488); constant time is `siq selfcheck-ct` (9.158).
- **A `Map` or `Set` key** of a type without an order is not checked by the compiler for any type, `Secret` included: do not use one as a key.
- **A record file.** What a record of the program's reads holds is decided (9.521, for `siq run --record`, `siq topic record`): the answers of host calls (`net` reads, `env`, `rand.bytes`, file reads) in the clear, in a private file, because a replay must serve the same bytes and a scrubbed record cannot repeat a failure that depends on them; a `Secret` is made after the answer, so the record holds what the host said, not the wrapper. Sampling is not a privacy control; do not share or commit a record. The journal is tested with a canary from `env` and a socket (`compiler/tests/record.rs`). The trace of `siq test --sim` is another file: it holds the order of decisions and the kinds of host calls, and for a call a 64-bit fingerprint of its answer, never the answer (tested for `env`, `net.fake` and `rand`); a fingerprint can confirm a guess of a short value, so the trace is not a place for a PIN either.
- **Errors.** A refusal (`E0428`) names the safe form: keep the value wrapped, compare with `equal` or `equal_text`, and `reveal` is the one counted release. No fix is offered for it.
