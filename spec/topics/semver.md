# Topic: semver (`std.semver`)

Semantic Versioning 2.0.0 (semver.org): versions, their precedence and requirements. `use std.semver`.

```siqod run
use std.semver

fn main() {
    let a = semver.parse("1.2.3-beta.2+build.7").unwrap()
    let b = semver.parse("1.2.3").unwrap()
    print(a < b)
    print(a.pre())
    print(a == semver.parse("1.2.3-beta.2+other").unwrap())
    let req = semver.parse_req("^1.2 || >=3.0.0 <3.1").unwrap()
    print(req.matches(b))
    print(req.matches(semver.parse("2.0.0").unwrap()))
    print(req.matches(semver.parse("3.0.5").unwrap()))
    let all = [semver.version(1, 2, 0), semver.version(1, 9, 1), semver.version(2, 0, 0)]
    print(semver.parse_req("~1.2").unwrap().best(all).unwrap())
    print(semver.parse("01.2.3").is_err())
}
```

```output
true
["beta", "2"]
true
true
false
true
1.2.0
true
```

- `semver.parse(text) -> Res[Version, Err]` is strict: `MAJOR.MINOR.PATCH` (no leading zeros, up to 18 digits), `-pre.release` (identifiers of letters, digits and hyphens, a number without a leading zero), `+build.metadata`; no space and no leading `v`. `v.major`, `v.minor`, `v.patch`, `v.pre()`, `v.build()` (lists of text), `v.is_pre()`, `v.text()` (also `show`). `semver.version(1, 2, 3)` builds one.
- Order (`<`, `cmp`, `sorted`): SemVer 11. The numbers in turn; a pre-release is below its release; identifiers one by one, numbers by value and below letters, letters by bytes, a shorter list below a longer one that begins the same. The build metadata is ignored, so `==` is precedence and `v.same(w)` also compares the build.
- `semver.parse_req(text) -> Res[Req, Err]`: comparators `=`, `>`, `>=`, `<`, `<=`, `^`, `~`, wildcards `*`, `x`, `1.x`, `1.2.*`, joined by spaces or commas (all must hold) and `||` (any). A short version stands for all that begin like it: `>=1.2` is `>=1.2.0`, `>1.2` is `>=1.3.0`, `<=1.2` is `<1.3.0`, `~1` is `>=1.0.0 <2.0.0`. `^1.2.3` is up to `2.0.0`, `^0.2.3` up to `0.3.0`, `^0.0.3` up to `0.0.4`. **A version with no operator is a caret requirement** (as in Cargo): `1.2.3` is `^1.2.3`; `=1.2.3` is exactly that one.
- `req.matches(v)`, `req.best(versions) -> Opt[Version]` (the highest that meets it), `req.text()`, `semver.satisfies(version_text, req_text) -> Res[Bool, Err]`. A pre-release meets an alternative only when one of its comparators names a pre-release of the same `MAJOR.MINOR.PATCH`: `^1.2` never picks `1.3.0-beta`, `>=1.3.0-alpha` may.
- `Err.Version(text, why)` and `Err.Requirement(text, why)`, `e.text()`; no input traps. `siq semver` (the API check of `siq lock --release`) keeps its own parser, since the compiler is built by a seed that has no `std.semver`.
