# Topic: rand

`std.rand`: random numbers for secrets (session ids, tokens, salts, nonces), from the operating system's generator, under the effect `!rand` (`use std.rand`). A package that holds `rand` and not `net` can make tokens: `[caps] allow = ["rand"]`. `!io` covers it too.

| Call | Result |
|---|---|
| `rand.bytes(n)` | `n` random `Bytes` (panics for `n < 0`) |
| `rand.int(lo, hi)` | `Int` with `lo <= x < hi` (half open, as `lo..hi`; panics if `lo >= hi`), unbiased: words that fall in the part that would favour small numbers are drawn again |
| `rand.below(n)` | `rand.int(0, n)` |
| `rand.float()` | `Float` in `[0, 1)` with 53 random bits |
| `rand.normal(mean, sd)` | `Float` from the normal distribution (Box and Muller; panics for `sd < 0`) |
| `rand.token(n)` | `n` random bytes as base64 text with `-` and `_`, no padding, `(n * 4 + 2) / 3` characters: `rand.token(16)` is a 128-bit id of 22 characters |
| `rand.hex(n)` | `n` random bytes as `2 * n` hex digits |
| `rand.shuffle(mut xs)` | the elements of a `List` in random order (Fisher and Yates, every order as likely as another) |
| `rand.choice(xs)` | `Opt` of an element (`none` for an empty list) |

A function that calls them needs `!rand` in its signature when it is `pub` or writes an effect list (E0440 otherwise: `pub fn session_id() -> Str !rand { rand.token(16) }`); `main` and private functions without an effect list infer it.

## Where the bytes come from

The kernel's CSPRNG, through one call on each target: `getrandom` on Linux (no file is opened), `getentropy` on macOS, `BCryptGenRandom` with the system's preferred generator on Windows, `random_get` of WASI on wasm (`crypto.getRandomValues` in a page: `web_host.js` provides it). The library has no weaker fallback. Nothing here is seeded from the clock.

## Tests: a source you choose

`with rand = rand.seeded(seed) { ... }` replaces the system's generator in everything the block calls, as `with time = time.fixed(ms)` replaces the clock: `rand.bytes`, `rand.int`, `rand.token`, `rand.shuffle` and the salt of `crypto.password_hash` then repeat for a seed, on every target and every run. The generator is SplitMix64 (the seed is the first state, eight bytes to a step, little-endian): fast and **not secure**, because its output tells the next; it is for tests, never for keys. Blocks nest; the outer source goes on where it stopped. The replacement is one word of the program, shared by its tasks: set it in a test, not in a server: `siq check` warns (W0015) for a `with rand = ..` outside a `test`, `prop`, `fuzz` or `bench` block.

```siqod
use std.rand

fn session_id() -> Str !rand {
    rand.token(12)
}

test "a seed repeats the numbers" {
    with rand = rand.seeded(7) {
        assert session_id() == "1w0yWeThy2McZjz0"
        assert rand.int(10, 20) == 18
        assert rand.hex(3) == "cb293e"
        var xs = [1, 2, 3, 4, 5]
        rand.shuffle(mut xs)
        assert xs.sorted() == [1, 2, 3, 4, 5]
    }
    with rand = rand.seeded(7) {
        assert session_id() == "1w0yWeThy2McZjz0"
    }
    assert rand.token(16).len() == 22
}
```

`rand.Seeded` has one method, `bytes(mut self, n)`, to draw from a generator you hold yourself.

`rand.at(seed, i)` is the `i`-th 64-bit number of that stream (SplitMix64: `rand.seeded(seed)` gives the same numbers, 8 bytes each, least significant first) computed from `seed` and `i` alone: no state, no effect, any `i` in any order, so threads and replays take their own places and agree. `rand.at_float(seed, i)` is in `[0, 1)` with 53 bits, `rand.at_int(seed, i, lo, hi)` and `rand.at_below(seed, i, n)` are unbiased (the draws for place `i` come from the stream of the seed `rand.at(seed, i)`, so another place is never disturbed). Not secure, like `rand.seeded`.

## Under `siq test --sim`

The system source comes from the simulation seed: a run repeats for a seed (`siq test --sim --seed N`), and another seed gives other bytes, so a failing run is found again from its seed. A `with rand = rand.seeded(n)` block inside the test wins over it. See `siq topic sim`.

## Rules

- Use `rand.token` or `rand.bytes` for anything an attacker must not guess; never `rand.seeded` outside tests.
- `rand.int(lo, hi)` excludes `hi`: a die is `rand.int(1, 7)`.
- `rand.int` asks the source for 8 bytes a number (a second time in less than one case out of two, only for ranges wider than 2^62); for many numbers `rand.bytes` once is cheaper.
- The effect is not `!net`: `net.sys_random` (the bytes behind TLS keys) is the same system call and still needs `!net`.
