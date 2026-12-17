# What outside models got wrong at their first `check`

Items 9.657 to 9.660, 2026-12-17. The first-try success of the language is its main claim (`docs/eval-statistics.md`, 9.452, 9.512 to 9.514), and the cheapest way to improve it is to read the mistakes models made before the program first compiled. Five runs of three outside model families wrote 131 programs from the description alone (`spec/core.md` and the topic sheets); each kept `attempts.csv` (every compiler call with its exit status and error codes) and a `FRICTION.md` (class `slip`, `sheet`, `diag`). Nothing here called a model; the counts come from those files.

## Method

- A program's first call of `check`, `build`, `run` or `test` is its first check; the codes of that call are the first-check codes (a call that printed no code and exited 0 is a first-try success). The first row of a file is not always the first draft (a model sometimes probed first), so the rates are read as a trend, not as a measurement of 9.452's kind.
- E0001 (140 calls) is left out: it is a byte order mark that the probing tool of runs 3 and 4 wrote into 78 test files, not a mistake of a model.
- Every claim of a FRICTION entry was checked against the compiler before anything was built (rule: audit first). Of the eight known causes, three were already handled (see the table), so the work went where the audit found a gap.

## First-check codes (per run: programs, first check without a code)

| run | programs | first check clean | with an error code |
|---|---|---|---|
| 3 | 28 | 14 | 12 |
| 4 | 38 | 12 | 14 |
| 5 | 22 | 19 | 3 |
| 6b | 13 | 10 | 3 |
| 7 | 30 | 28 | 1 |

The trend is the result of the earlier rounds (9.390 to 9.399, 9.448 to 9.451, 9.512 to 9.514): the later the run, the fewer first checks fail. The codes at the first check, summed over the five runs (the last column: every call of the five runs):

| code | run 3 | run 4 | run 5 | run 6b | run 7 | first checks | all calls |
|---|---|---|---|---|---|---|---|
| E0425 unknown method or field | 5 | 3 | 1 | 0 | 0 | 9 | 21 |
| W0001 unused binding | 1 | 6 | 0 | 1 | 1 | 9 | 29 |
| E0400 mismatched types | 5 | 2 | 0 | 0 | 0 | 7 | 22 |
| W0003 `_` arm on an enum | 1 | 2 | 0 | 0 | 0 | 3 | 7 |
| W0012 `{` that opens no interpolation | 1 | 2 | 0 | 0 | 0 | 3 | 5 |
| E0102 / E0100 / E0005 syntax (statements before `fn main`, a stray `}`) | 3 | 0 | 0 | 3 | 0 | 6 | 66 |
| W0011 `\"` inside `{...}` | 1 | 1 | 0 | 0 | 0 | 2 | 4 |
| E0200 unknown name, E0201 duplicate, E0405 `mut` mode | 0 | 6 | 0 | 0 | 0 | 6 | 29 |
| E0109 pattern, E0209 module item, E0101 item, E0482 print of a `Res` | 0 | 0 | 1 | 2 | 1 | 4 | 25 |

## The causes, and what was decided

| cause (plain language) | audit today | decision | where |
|---|---|---|---|
| `match xs { [x] => .. }`: list patterns do not exist (E0109 "expected a pattern, found `[`") | true, no hint | E0109 says there are no list patterns and what to use (`xs.len()`, `xs[i]`, `xs.get(i)`, `xs.first()` as an `Opt`); no patch (no certain meaning) | 9.658, parser |
| `fn readExpr` (E0210) | the diagnostic and a patch that renames the declaration and every use by spelling exist (9.644 made a rename that meets another name a guess); the rule was missing from the core | one sentence in `spec/core.md` (`Names: snake_case, types PascalCase, unused _x`). A scope-aware rename is not needed: an identifier spelled like the camelCase function that is not the function is itself a naming error with the same target (a variable `readExpr` is W0009, a field is E0210), so the spelling rename gives the names the rule asks for everywhere, and a target that already exists makes it a guess | 9.657 |
| `print(r)` of a `Res` or `Opt` (E0482) | the message, a patch (`.unwrap()`) and a note that names `.show()` exist; the core did not say it | `print` needs `.show()` for an `Opt`/`Res`, in the library line of the core; the patch stays (the value is what is meant in most programs; `.show()` is in the note) | 9.657 |
| `math.ln(x)` (E0209) | true, no suggestion (`ln` is not near `log`) | a table of the names other languages use for an item of a library module (`math.ln`, `math.ceiling`, `math.fabs`, `fs.read_file`, `fs.mkdir`, `json.dumps`, `time.timestamp`, about 60 names), offered as a safe patch only when the module has the target; **no `ln` alias**: `math.log` is the natural logarithm and one name per meaning keeps the library small | 9.659, resolver |
| `math.abs(x)` and `math.pow(a, b)` of `Float`s (E0400) | true and worse than a hint: the patch was `.to[Int]()`, which drops the fraction | one E0400 for the call with the patch `abs_float` or `powf` (the `Float` functions) | 9.659, typeck |
| `x.length`, `xs.append(..)` | patched already (`len`, `push`), but the message showed `List[{integer}]` | the message shows the type a literal gets by default (`List[Int]`) | 9.659 |
| `with` as a statement at the top of a file (E0101) | true, and not only `with`: `unsafe`, `return` and a statement that starts with `(` (the swap `(a,b)=(b,a)`) failed the same way, although `let`, `for`, `if`, `match`, `while`, `loop`, `var`, `defer` worked | all of them are statements of `main` at file scope (the check is the set of tokens a script statement may start with); `break`, `continue` and a bare literal stay errors there | 9.658, parser |
| `siq run -- ARG` read as a path | not reproduced: the compiler takes everything after `--` for the program (`siq run -- x` in a package runs `src/main.sq`); run 5 noted that its PowerShell wrapper strips the `--` before it reaches `siq`, the likely cause, not confirmed | dropped; recorded here | 9.657 |
| `siq new --help`, `siq run --help` (a model asks before it uses) | true: `new` said "unknown option", `run`, `check`, `test`, `build` read `--help` as a file | `siq COMMAND --help` and `-h` print the lines of the usage that belong to the command, status 0 | 9.660, main |
| unused `for` variable and closure parameter (W0001) | the patch `_j` exists, is safe (one `siq fix` pass), and `siq fix` applies both | nothing to fix; the core now says `unused _x` (the most frequent first-check code) | 9.657 |
| `Map` keys need `Ord` although the sheets say "hashed" (E0428 on `[T: Hash]`) | true, the core said "ordered" for `Set` only | `Map` and `Set` named together in the type line of the core; the note of E0428 is exact already | 9.657 |
| `Int.min`, `Int.max` (E0425) | a note names `Int.min_value()` | none | already there |
| `function`, `def`, `import`, `Vec<Int>`, `let mut`, `x++`, `;`, `&&`, `null`, `range(3)` | handled (9.390 to 9.399, 9.415, 9.449) | none | already there |

What was not changed: the `W0003` warning (a `_` arm on an enum) stays, because its patch is exact and the warning is the design of 9.390 (a variant added later must not be swallowed); the `siq fmt` change of the same family is not touched.

## Regression corpus

Each wrong program of the table is a fixture of `compiler/tests/outsider/first_*.sq`, minimised, with the line that says what the diagnostic must contain (`note` fragments name the Siqod way) and, where a patch is promised, `fix`: `diag_hints.rs` applies the patch of the first diagnostic again and again and asks that the result checks. `compiler/tests/cli.rs` has the `--help` test. The 12 reference tasks (`compiler/tests/first_try.rs`) must stay green.

## Sheet cost

`spec/core.md` was 4,397 bytes of 4,400. The additions (the names sentence, the `.show()` clause, `Map` with `Set`) cost about 90 bytes; they were paid for by words nobody needed: the sentence "`var` can be reassigned" (implied by "a changed one is a `var`"), "Typed.", "More:", the second "no" of "no indentation, no blank lines", and four library names that none of the 100 reference programs call and `siq api` lists (`try_from_code`, `Float.bits`, `Str.zfill`, `List.index_of`; `Char.from_code` stays). The core is 4,393 bytes now.
