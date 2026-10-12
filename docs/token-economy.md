# Token economy

Measured with `bench/gen/tokens.py` (a byte-pair model; see its header) on the 25 tasks that have both a Siqod and a Python reference (`bench/gen/reference`), 2026-10.

| | tokens per task | punctuation | names | layout | keywords |
|---|---|---|---|---|---|
| Siqod | 102 | 44% | 30% | 12% | 9% |
| Python | 47 | 47% | 27% | 7% | 9% |

All 100 Siqod references average 132 tokens.

## Where the extra tokens go

1. **Fixed boilerplate, 21 tokens against 2.** `use std.io`, `use std.env`, `pub fn main() !io !env {` and the closing brace. Imports, `pub` and the effect list of the entry point say nothing the compiler cannot infer.
2. **Reaching the environment.** `io.print`, `env.args()`, `.parse_int().unwrap_or(0)`: `io`, `env`, `std`, `args`, `parse_int`, `print` are six of the ten heaviest names (about 12% of all tokens).
3. **Missing library helpers.** The largest ratios (3.4x to 4.8x) are tasks Python answers with one call: `sum`, `max`, `bin`, `dict.fromkeys`, `s[::-1]`. The Siqod versions write the loop. Tasks that really need an algorithm (Roman numerals, FizzBuzz) are only 1.3x to 1.4x.
4. **Braces.** `{` and `}` are 15% of punctuation tokens and each closing brace sits on its own line.
5. **Effect marks.** `!` is 5% of punctuation; each function pays for `!io !env !panic`.

Keywords are 9% in both languages: renaming them would gain little, since each is already one token.

## Candidate changes (to be measured and decided in T.2)

- Entry point: `main` needs no `pub`; its effects are inferred and shown by `siq check --effects`.
- `io`, `env` and a few more modules in scope without `use`; `print`, `args` as bare names.
- Whole-collection helpers: `sum`, `min`, `max`, `product`, `unique`, `reversed`, `bin`/`hex`, `Str.rev`, `count`, `any`, `all`.
- `parse_int` shortened or inferred from the expected type (`let n: Int = a.parse()`), `unwrap_or` shortened.
- Block syntax without closing braces (layout-based), or a one-line form for short bodies.
- Effects inferred for private functions already; extend to exported ones with a lockfile-style signature check.

Each change is judged by tokens saved over the 100 references and by the risk it adds to first-try correctness.

## Simulated savings

Rewriting the 100 references by script (tokens per task, from 132):

| change | fewer tokens | per task |
|---|---|---|
| A. no `use std.io/env`, `fn main` without `pub` and effects | 12% | 115 |
| B. A, and `print(..)`, `args()` as bare names | 15% | 111 |
| C. layout blocks: no braces | 8% | 122 |
| D. `a.parse_int().unwrap_or(0)` as a short form | 3% | 128 |
| A+B+C+D | 26% | 98 |

Library helpers (`sum`, `max`, `unique`, ...) are not in this table; they matter for the short tasks (up to 4x) and are measured when added.

## Result of A, B and D

Implemented (T.3). The 100 references went from 132 to 110 tokens per task (17% fewer; simulated 18%); the 25-task subset from 102 to 81 against Python's 47. What remains is mostly braces (C), library helpers and the remaining names.

## Below Python

After the library helpers (E.1), the shorter references (E.2), `print` of any value and top-level statements (E.3):

| | tokens per task |
|---|---|
| 100 references, at the start | 132 |
| after A, B, D | 110 |
| after helpers and rewrites | 95 |
| scripts and generic `print` | 88 |
| 25-task subset, Siqod | 45.5 |
| 25-task subset, Python | 46.8 |

What is left is mostly punctuation (56%): calls, closures, string quotes. Layout blocks (E.4) would remove most braces and are still open.

## A real tokenizer

`tokens.py` uses `tiktoken` (`cl100k_base`) when it is installed; the model is the fallback. The real vocabulary changed three conclusions:

- **Exotic symbols cost more, not less.** `λ` and `→` are one token, but `∀`, `≠`, `≤` are two and `⊕` three. Plain ASCII punctuation pairs (`){`, `})`, `")`, `=>`, `->`, `()`) are one token each. Keywords are already one token, so renaming them gains nothing.
- **Whitespace is the waste.** A line break with four spaces of indentation is two tokens, a bare line break one. Spaces around operators are separate tokens. Removing indentation saves 6%, tight operators 5.6%, no space after commas 1.3%, closing braces on their own lines only 3.5%.
- **So the layout is canonical and compact.** `siq fmt` writes no indentation, no blank lines, and a space only where two tokens would otherwise lex differently (`a+b==c`, `f(x,y)`, `if x{`, `}else{`, `let x`). The library, examples, references and the spec are in that layout. The 100 references went from 73 to 61 tokens on the real tokenizer; the 25-task subset is 31.5 against Python's 36.3.

The compact layout costs readability that nobody needs and keeps every token of meaning. Whether models write it as reliably as the usual layout is a question for the generation benchmark with real models (1.15f).

## Library tranche (T.1)

Measured with `tiktoken` (`cl100k_base`), 100 references: 60.6 tokens per task before, 52.5 after (13% fewer); the 25-task subset 31.5 before, 25.5 after, against Python's 36.3.

| Added | Replaces | Tokens |
|---|---|---|
| `arg(i).int()` | `args()[i].int_or(0)` | 9 to 6 |
| `args().ints()`, `s.split(",").ints()` | `.map(\|a\|a.int_or(0))` | 12 to 3 |
| `min`, `max`, `abs`, `gcd`, `pow` in the prelude (no `use std.math`) | `use std.math` and `math.max(` | 7 per program |
| `n.digits().sum()` | `n.digits(10).chars().map(\|c\|c.code()-48).sum()` | 22 to 8 |
| `c.digit()`, `c.is_upper()`, `c.lower()` | `c.code()-48`, `c>='A'and c<='Z'`, `"{c}".lower()` | about 6 each |
| `max_by(f)`, `runs()`, `prod()`, `drop(n)`, `flat_map(f)`, `windows(n)` | hand-written loops | 30 to 100 per task |
| `var xs = []`, `Map.new()` without annotations | `var xs: List[Str] = []` | 6 each |

The worst tasks (tokens before to after): most frequent word 68 to 20, run-length 64 to 25, look-and-say 102 to 44, digital root 40 to 25, factorial 25 to 13, power 21 to 14, digit sum 18 to 11, Luhn 62 to 52, snake case 49 to 31, max subarray 64 to 43, Pascal 75 to 55, edit distance 135 to 108, knapsack 117 to 87, Roman numerals 95 to 93, FizzBuzz 58 to 55 (nothing in the library helps these two). `digits(base) -> Str` is now `radix(base)`. The library names were chosen to be one or two tokens (`.int`, `.prod`, `.take`, `.drop`, `.concat`); `ints`, `runs` and `max_by` cost three. What is left is algorithmic code (graphs, grids, dates), where the shortcuts of T.2 to T.5 (operators, destructuring, map indexing, `_` closures) apply.

## Python operators (T.2)

`Str + Str` and `+=`, `List + List`, `Str * n`, `List * n` (either order), `a ** n`. They join the language as fixed rules of the checker, lowered to library functions (`concat`, `List.plus`, `List.times`, `Str.repeat`, `Int.pow`, `Float.powi`), so no backend changed. Measured on the 100 references with `tiktoken`: 52.5 to 52.1 tokens per task (25-task subset 25.5 to 25.4, Python 36.3). The gain is small because the 100 tasks rarely join strings or repeat lists; the change pays where models write them out of habit: before, `"a" + "b"`, `[0] * n` and `x ** 2` were compile errors, each costing a repair round. Rewritten: `out+=s` for `out="{out}{s}"` (roman, interleave, camel case), `[0]*(cap+1)` for `(0..=cap).map(|_|0)` (knapsack, coin ways, grid paths), `a**b` for `pow(a,b)` (power, armstrong), and `xs[i]+=v` for `xs.set(i,xs[i]+v)` (edit distance, islands and the three above, which `xs[i]=v` made possible after T.0).

## Destructuring (T.3)

`|(i, x)| ...` and `|acc, (a, b)| ...` in closures (nested tuples too), and `(a, b) = (b, a + b)` as a statement; `for (i, x) in ...` already existed and stays the only loop form (`for i, x in` is an error with the corrected spelling in the Common mistakes table). A closure pattern parameter is a hidden parameter `_p<offset>` followed by `let (a, b) = _p<offset>` at the top of the body, done by the parser in both compilers (the formatter works on tokens, so source round-trips unchanged). Tuple assignment is a real AST form: any tuple of places is a target (`(xs[i], xs[j]) = (xs[j], xs[i])`), the right side is evaluated first, then each element is stored. 100 references: 52.1 to 51.9 tokens per task (25-task subset 25.4 to 25.1). Rewritten: fibonacci (38 to 33 tokens), word frequency, run length, look-and-say, luhn, hamming, zip lists, most frequent (`e.0`/`p.1` became names). Only rewrites that cost fewer real tokens were kept.

## `_` closures (T.5)

`xs.map(_ * 2)`, `xs.filter(_ > 3)`, `xs.sort_by(_.len())`, `xs.fold(0, _ + _)`, `xs.map(add(_, 1))`: a call argument containing `_` is a closure over its `_`s (Scala's rule, see `docs/design.md`). It is a parser expansion with hidden parameter names `_u<offset>`; E0113 explains misuse (`_` outside a call argument or inside a written closure). A rewrite script applied it to every reference closure whose parameters are used once, in order, and kept it where the real-token count fell and `siq check` still accepted the file: 100 references 51.9 to 51.5 tokens per task, 25-task subset 25.1 to 25.0 (Python 36.3). Savings per closure are 2 to 4 tokens (`|w|w.len()` is 6, `_.len()` is 4).

## Summary of T.2 to T.5

| step | 100 references | 25-task subset (Python 36.3) |
|---|---|---|
| after T.1 (library) | 52.5 | 25.5 |
| T.2 Python operators | 52.1 | 25.4 |
| T.3 destructuring | 51.9 | 25.1 |
| T.5 `_` closures | 51.5 | 25.0 |

The references are algorithmic and short, so each construct touches few of them; the measured effect of T.2 to T.5 together is 2%, against 13% for the library tranche. Their value is in first-try correctness: each one removes a Python habit that failed to compile (`"a" + b`, `x ** 2`, `[0] * n`, `a, b = b, a`-style swaps, `|(i, x)|`, `map(_ * 2)`), which T.6 measures with real models.

## Map indexing (T.4)

`m[k]`, `m[k] = v`, `m[k] += d` (a missing key starts from `Default`, one lookup), see `docs/design.md`. Measured with `tiktoken` on the 100 references: 51.5 before, 51.1 after tokens per task; the 25-task subset stays at 25.0 (Python 36.3), since none of its tasks index a map. Rewritten: inventory (`totals.insert(parts[0],totals.get(parts[0]).unwrap_or(0)+n)` 19 tokens, `totals[parts[0]]+=n` 9), shortest path (`dist[v]=d+1`, `dist[u]`) and topological order (`indegree[t]+=1`, `indegree[t]-=1` with `if indegree[t]==0{`). As with T.2 to T.5 the value is first-try correctness: `m[k]` and `m[k] += 1` are what models write out of habit, and before this change each was a compile error and a repair round.

| step | 100 references | 25-task subset (Python 36.3) |
|---|---|---|
| after T.5 `_` closures | 51.5 | 25.0 |
| T.4 map indexing | 51.1 | 25.0 |

## Pilot with a real model (T.6b, 2026-10-12, 25 tasks)

Protocol of `bench/gen/eval.md`, reduced: one fresh `sonnet` agent per task, whose only input was `spec/siqod.llms.md` plus the task text; first attempt, repairs available (none needed). Tasks: the 15 worst by token ratio plus 10 spread over the range (001, 004, 010, 013, 016, 019, 022, 023, 024, 030, 036, 040, 044, 048, 050, 060, 070, 073, 080, 083, 085, 087, 090, 095, 100). Answers and `results.json` are in `bench/gen/results/pilot25-2026-10-12/`.

| measure | result |
|---|---|
| compiled by `siq run`, first try | 25 of 25 |
| every test case passed, first try | 25 of 25 |
| repairs needed | 0 |
| tokens per task (tiktoken cl100k), model answers | 65.0 |
| same tasks, hand-tuned references | 54.9 (the model is 18% longer) |
| 9 tasks that also have a Python reference: model / Python | 347 / 377 (8% fewer than Python) |

Caveats: one model, one sample per task, short algorithmic tasks, the reader of the spec is the same family as the author of the language, 25 of 100 tasks. The result shows that the spec plus the library tranche and the Python-natural forms (`m[k] += 1`, `_`, `[0] * n`, `abs`, `min`/`max`, `runs`, `enumerate`, `drop`, `ints`, tuple patterns in `for` and closures) let a model write correct Siqod on the first attempt; it does not show the rate on harder or longer programs.

Where the model spends more tokens than the references (the library gaps to close, T.7): case swap 61 vs 27 (no `swapcase`; hand-written `code()` ranges), most frequent 39 vs 19 and min/max 43 vs 20 (loops where `max_by` and `min()`/`max()` exist: the spec does not make them visible enough), word lengths 21 vs 10 (`map(_.len())` and `join`), islands 244 vs 164 (grids encoded as integers and a manual stack; `Set` of tuples and a neighbours idiom would be shorter), factorial 27 vs 13 (`prod`).

## Pilot again after the library tranche (T.7, 2026-10-12, same 25 tasks)

Same protocol and tasks, fresh `sonnet` agents given only the new spec (5108 tokens, 5103 before) and the task text; answers in `bench/gen/results/pilot25-2026-10-12-t7/`.

| measure | T.6b | T.7 |
|---|---|---|
| compiled by `siq run`, first try | 25 of 25 | 25 of 25 |
| every case passed, first try | 25 of 25 | 25 of 25 |
| tokens per task, model answers | 65.0 | 58.8 (9.5% fewer) |
| hand-tuned references (100 tasks) | 51.1 | 50.9 |

What moved: case swap 61 to 8 tokens (`swapcase`), min/max 43 to 20 and word lengths 21 to 10 (the model now writes `xs.min().unwrap()` and `args().map(_.len())`), islands 244 to 206 (a `Set` of tuples instead of integers packed into one number). Worse, by sampling noise or because the model still does not reach for the helper: most frequent 39 to 55 (a `Map` and a loop instead of `counts().entries().max_by(..)`) and factorial 27 to 37 (a loop; `prod` is in the spec but was not used). The one-line list of helpers is not enough for those two; a worked example in the spec is the next thing to try.

Library changes behind it: `swapcase`, `Float` `prod`, native ordering of tuples, structs, enums and lists (generated `cmp` functions, so `Set[(Int, Int)]`, `sort` and `keys()` on such types work in native code), and `Order.Less` as a value, which makes a user `impl Ord` run. A flood fill of 490 000 cells over a `Set[(Int, Int)]` takes 0.29 s natively, so the grid idiom needs no helper. One sample per task, one model: differences of a few tokens on a single task are noise.
