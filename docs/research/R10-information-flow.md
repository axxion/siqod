# R10: information flow for secrets and untrusted data

Status: audit, cross-check and plan of 2026-12-13. Source: a deep-research report (RESEARCH-R10, about 59,000 characters, sections 1 to 11 with a full source list) answering the R10 question of `docs/vision.md`. The report is not tracked (it is kept outside the repository); this document is what survives a check against primary sources and against the code. No compiler or library code was changed; the probes below used the shipped `siq` of 2026-12-13 (version 0.0.1) on the tree at commit 9d504b0f.

## 1. How the report was checked

52 claims that decide a recommendation were checked against the primary document where it could be opened (papers, standards, vendor pages, advisories, the repositories): 36 verified, 9 wrong or overstated, 7 not verifiable. Labels of the report ([Fact], [Inference], [Opinion]) were respected: a claim labelled [Inference] or [Opinion] is judged as a design argument, not as a fact, and the ones that are presented as facts but are inferences are listed in section 3.

URLs: about 30 of the cited pages were opened (arXiv 2604.14357, 2111.13662, 1607.03445, 2004.12885 and 2512.20705; the Jasmin, Pysa, Semgrep, Cycode, AppSec Santa, GitHits, MDPI, OWASP, CWE, docs.rs, RustSec, zeroize, zeroizing-alloc, coins issue 15 and Swift-evolution pages; the PDFs of Google's overview, TaintDroid, JFlow, Paragon, Carapace and Filament). About 15 were not opened (the Michigan bibliography, the ForaSoft, TVA, Konvu and Safeguard pages, the Reddit post, the ResearchGate pages, the SEI post, the Stack Overflow answer, the Sapper, SecVerilog, DroidInfer and timing-channel PDFs). No arXiv id is invented. Three citations carry the wrong title or authors and two real papers are cited for something they do not contain (section 3).

## 2. What is established

Systems and results (checked in the primary text):
- Filament (arXiv 2604.14357, April 2026, Ching, Zhou and Zhang): a library for Rust with `Labeled<T, L>`, `relabel!`, `pc_block!`, `fcall!` and `mcall!`; it needs no secret blocks, so it needs no unstable Rust features, and it removes the side-effect ban and most of the `unchecked_operation` escapes of Cocoon. Annotations are on declarations and signatures; locals come from Rust's inference. A preprint, one group, no independent replication.
- Flowistry (PLDI 2022, four authors): modular flows equal whole-program flows in 94 percent of the cases of its sample; it is an analysis with a soundness proof and an IFC prototype, not an enforced policy checker.
- Lifty (ICFP 2020): information flow as liquid types, and a repair engine that proposes a patch from a failed check. Carapace (OOPSLA 2025): Cocoon plus dynamic labels and integrity, on nightly Rust (auto traits, negative impls). LIO* (2020): LIO in F* with extraction to C.
- JFlow (POPL 1999): decentralized labels, label polymorphism, run-time labels and label inference. The Paragon paper lists why Jif "may" have stayed small (tied to one label model, no abstraction for new policies so the compiler has to be extended, feature creep): that is the evidence for the report's "policy rigidity" and it is a hypothesis of competitors, not a measurement.
- Jasmin (documentation 2026.03.2): internal functions need no annotation (polymorphic inference), exported ones do; `if`, `while`, `for` bounds, array indices and the address of a load or store must be public; the result of a load is secret; a separate speculative checker has a "transient" level.
- Google (overview of Secure by Design): no SQL injection over the past decade across hundreds of applications since 2013, because the query APIs of the shared database stack no longer take a general string but a type (`TrustedSqlString`) that only safe constructors can produce, enforced by the build, with unsafe lower-level APIs under security review; fewer than one XSS report a year over three years in hundreds of hardened applications, none ever in Photos, and a 90 percent drop in core products over a decade by backporting. Google's own reporting, not an audit.
- TaintDroid (OSDI 2010): 14 percent CPU on a microbenchmark, 4.4 percent memory, 68 instances of potential misuse across 20 of 30 applications (105 flagged, 37 legitimate), and a stated limit: implicit flows evade it. FlowDroid: 93 percent recall and 86 percent precision on a benchmark its authors wrote. Caisson 1.35 against 3.34 times the area of GLIFT; Sapper about 4 percent.
- Zeroizing limits (zeroize docs and a practitioner's post): `Drop` is skipped by `mem::forget`, abort and stack overflow; moves leave copies; `Vec` growth frees the old buffer unwiped; at `-O2` temporaries spill to unnamed slots no code can wipe; the crate states that clearing registers is outside what a crate can do and that microarchitectural leaks are out of scope. Apple's allocator zeroes on free from macOS 13.
- Typed sinks have limits: BatBadBut (CVE-2024-24576, Windows only, fixed in Rust 1.77.2 by failing closed with `InvalidInput`, rated critical, CVSS 10.0 in the NVD and the press) and a length-prefix truncation in `sqlx` (RUSTSEC-2024-0363, fixed in 0.8.1; only Postgres was shown exploitable). sqlx 0.9 has `SqlSafeStr`: a `&'static str` or an explicit `AssertSqlSafe(..)` wrapper.
- AI-written code is often unsafe (a single blog study: 522 snippets, 25.7 percent with a confirmed vulnerability; broken access control 65 findings, injection and bad error handling 22 each, tied). OWASP Top 10:2025 puts Injection at A05 and Mishandling of Exceptional Conditions at A10.

## 3. What is wrong in the report

1. "Explicit-flow noninterference" is not a property. Noninterference covers implicit flows by definition. The recognised name for what taint tracking gives is explicit secrecy (Schoepe, Balliu, Pierce and Sabelfeld, IEEE EuroS&P 2016), which is incomparable with noninterference. The honest-guarantee paragraph (sections 1, 6 and 9) must not use the word. See 6 below.
2. arXiv 2512.20705 is Anota, a human-annotated runtime sanitizer combined with a fuzzer (business-logic bugs), not an evaluation of Pysa and Semgrep. MDPI Electronics 15(20):4727 is a hybrid vulnerability-discovery study in which Pysa and CodeQL were not run on any package and accuracy was not measured. The report's sentence that Pysa and Semgrep have "high false-negative or false-positive rates on agentic Python code" rests on neither.
3. "Pysa's default models identify BaseException as a primary logging sink": the Pysa page shows `BaseException` only as an example of declaring a class a sink. Its statement that sanitizers should be sink-scoped (`Sanitize[TaintSink[SQL]]`) and that taint covers all attributes (even `__class__`) is right.
4. "XSS (CWE Top 25 number 2) and SQLi number 3": those are Google's ranks in the "stubborn weaknesses" list. The 2025 CWE Top 25 has XSS first and SQL injection second.
5. "Jasmin's checker must run after optimization": the documentation says the default check is at the source typing stage; running it after a pass (`--after`, after unrolling) is optional and can be more precise. The report's design (a check on the optimized SIR) is Siqod's own and matches 9.158, but Jasmin is not the authority for "must".
6. The AI reward-hacking claim has no evidence in the cited material. The only source for agents using the bypass is the GitHits post, and it says both runs produced the same safe patch and names `AssertSqlSafe` only to say it would not fix the fixture. Reward hacking of tests is documented elsewhere; hiding a flow behind a declassify call is a plausible prediction, not a finding. It stays a risk to measure (section 7, 9.517).
7. Citation hygiene: LIO* is "Low Level Information Flow Control in F*" (the report's list calls it "Verified IFC Library in F"); the report cites "Coarse-Grained vs. Fine-Grained IFC Expressiveness" by two authors, which is the MPI-SWS report "Type Systems for Information Flow Control: The Question of Granularity" (four authors); Flowistry has a fourth author. The sqlx truncation is cited through an unrelated repository's issue instead of the advisory, and "inject raw protocol commands" is shown for Postgres only and fixed in 0.8.1. Swift's SE-0414 (shipped in Swift 6.0) is about data races, so "removes annotations from short-lived buffers" is an analogy to confidentiality, not evidence for it.
8. "Register spills, memcpy moves, `Vec` growth and dead-store removal can all be solved in the compiler": a design argument labelled [Inference] in the body and presented as a result in the summary. It is untested here, the interpreters hold bytes as lists (outside any scrub), and 9.488 already says a wipe that takes the address of a register-resident secret spills it.
9. The Cycode figures (25.16 and 39.98 percent against 2.12) are a vendor's table over buckets it defines ("popular commercial" and "popular open source"), not 25 to 40 percent for "competing engines"; the Semgrep figures come from a Doyensec study hosted on the vendor's blog.

Not verifiable (kept out of the plan): a SecVerilog overhead of about 1 percent (the 1 percent found belongs to another design); the report's own 1.5 to 3.0 percent token estimate (replaced by section 6); its thresholds (more than 1 `assert_trusted` or 2 `declassify` per 1,000 lines, more than 5 percent of fixes using a hatch), which are invented numbers to be measured here first; the claim that Siqod's SIR "infers polymorphic flow constraints" with no annotations on private functions (a design, plausible because private functions already have inferred effects); Lifty's trusted base of three primitives, the other clock and power figures of Caisson, FlowCaml and Fabric details, gosec rule ranges, and the February 2025 paper on newer compiler security features (not re-opened).

## 4. Reliability by section

| Section | Verdict |
|---|---|
| 1 Summary | Medium: facts hold, the guarantee wording and the SIR claim do not. |
| 2 Survey | High for the papers checked; medium for vendor and secondary sources; two misattributed citations (item 2 above). |
| 3 Low-annotation designs | Medium: Jasmin and Filament are accurate; the Swift and Flowistry analogies are weaker than stated. |
| 4 Injection | High for Google, BatBadBut and sqlx; medium-low for the single-blog LLM study. |
| 5 Secrets and memory | High on zeroize limits; low on "the compiler can close all four gaps" (untested) and on the replay-log argument (sound, but see 9.364). |
| 6 Honest guarantee | Low: wrong name for the property; the exclusion list is right. |
| 7 Design, tokens, tests | Low to medium: the token figure is an estimate, the test plan is sensible and mostly already available here. |
| 8 Failure modes | Medium: the modes are right (escape-hatch debt, optional sinks, parser mismatch); the thresholds are invented. |
| 9 Recommendations | Medium: priority 1 is right, 2 is premature, 4 conflicts with the effect design, 5 is right. |
| 10, 11 | Questions fine; sources mostly real (section 1). |

## 5. Cross-check with Siqod

What the code and the plan already have:
- Effects and ceilings. `!fs`, `!net`, `!proc` and the effect ceiling (9.119, 9.365 to 9.372) say which actions a program may do; private functions have inferred effects, public ones declared. A second, orthogonal "what data reaches the action" axis is a different check, not a duplicate; but the report's `!declassify` as an effect conflicts with the design: an effect names an action on the world and is a package capability (E0214, the lock file); declassifying changes no resource. If the release function is wanted as a capability, it is a manifest capability name checked by the existing grant check, not an effect atom of every signature (and a variable may not have an effect's name, E0525).
- Typed sinks that exist: `sqlite.sql(db, text, params)` takes `?` parameters; `proc.command(program).arg(..)` has no shell and refuses `.bat`, `.cmd` and `.com` on every system (so BatBadBut is closed by refusing, one step beyond Rust); `proc.command` and `proc.output` must name the program as a literal in a dependency (E0219); `fs.join_within` and `fs.join_within_real` (9.297) are the path-containment helper; `template.html` escapes by default and `[[raw x]]` is the visible hatch; header and request-line injection (9.286), log forging (9.291) and handle inheritance (9.292) are done; BatBadBut-style `cmd.exe` parsing needs no new work.
- Constant time: `siq selfcheck-ct` and `selfhost/src/ctcheck.sq` already are a taint pass on SIR after the optimizer (seeds, a `declassified` list, findings for branches, indices, divisions, variable shifts and checked arithmetic on a tainted value); 9.443 made ECDSA and ECDH clean; 9.486 plans the machine-code stage. So `SecretCt` as a type is redundant: the check works by seeds on a table, which is the report's own "boundary only" idea without a user-facing type. Its engine could audit flows (9.518).
- Memory: 9.487 measures what a secret leaves in memory before any design, 9.488 builds a `Secret` handle only if residue is found, 9.489 audits entropy. The report's priority 2 (a `Secret` type with SIR and backend scrubbing, 5 to 7 weeks) skips the measurement the project decided to make first.
- Replay: 9.364 says a record file holds every secret the program read, "a scrubbing type is a later item".
- Diagnostics: machine fixes carry a safe flag and 9.224, R24 and R27 already adopted honest tool annotations and bounded output. "Never offer a release as the quick fix" is a new invariant to test, cheap.

Probes with the shipped compiler (these decide what a library-only `Secret` can do today):
- A struct that does not derive `Show` is still printable: `print("{s}")` of a struct holding a string prints the field. Nothing is opaque by default.
- An `impl Show` that returns a fixed text is honoured by interpolation, inside a struct and inside a list (`key: <redacted>`). So printing, `log.*` and a panic text built by interpolation can be closed in the library.
- A struct with `@derive(Json)` that holds a field of a generic wrapper with no Json impl is accepted and `json.encode` writes the secret (`{"host":"h","key":{"v":"hunter2"}}`). This is a real hole for the report's central type, found by probing, and it is the first thing to verify and close (9.515, 9.516). Equality, hashing, CBOR and TOML were not probed.

Redundant with the existing design: SecretCt, a separate constant-time lattice level, post-optimization checking, boundary-only annotation for crypto, structured process arguments, path containment, header and log hygiene, effect ceilings.

Conflicts with decisions already taken: `!declassify` as an effect (above); priority 2's memory scrubbing before 9.487; "unannotated values default to Public and inference spreads Untrusted" needs a rule for generics, closures, struct fields and `Json` decoding that the report does not give; "CLI arguments and environment are Untrusted": for a command-line tool the operator is the trust root, and the corpus (section 6) shows file paths from arguments are the commonest sink use, so labelling arguments Untrusted would flag nearly every tool and train models to release; sources should be network request data and decoded external content, and arguments and environment only in a server profile.

New value: a compile-time rule that a sink's text is a literal or a value made by a constructor that cannot take untrusted text (Google's `TrustedSqlString`, sqlx's `SqlSafeStr`); an opaque `Secret` that no library formatter or encoder can print, with one grep-able release; counting releases; flow audit by the existing taint engine; canary tests over `--sim`.

## 6. Cost of the proposed labels on this repository's corpus

A script (regular expressions over function bodies, no parser; counts are upper bounds and a function that calls a source primitive is counted whether or not the value reaches a sink) counted, per directory, functions that call a source primitive (file or console read, `args()`, `env.get`, a `net` or `http` call, a socket read), and among them the functions that also call a sink that matters for untrusted data (SQL, process, file path, raw HTML).

| Directory | Functions | Call a source | Source and an untrusted sink in one function |
|---|---|---|---|
| `examples` | 588 | 38 (6.5 percent), 29 of them `pub` | 15 |
| `corpus` | 149 | 27 | 4 |
| model-written large tasks (`bench/gen/eval61_large`) | 350 | 38 (10.9 percent), no `pub` | 30 |
| `compiler/std` | 8,763 | 199 (2.3 percent) | 37 |
| `selfhost/src` | 4,144 | 100 | 38 |

Sink calls in `examples` and the large tasks: SQL 4 calls and 0, process 0 and 0, file path 24 and 37 (none with a literal path), so the corpus has almost no injection surface: the only SQL is a fuzz harness. The honest reading is that this corpus cannot show the benefit of typed sinks (there are no servers that take a request and query a database in it) and shows a cost: nearly every sink use is a path from an argument.

Token cost under the proposed rules (boundary labels on source-returning functions only, 2 to 4 tokens a label, 9 tokens a line as in the report; `bench/gen/tokens.py` gives a real count in 9.518): `examples` 38 labels, about 150 tokens on about 98,000, 0.15 percent; the large tasks 38 labels, 150 tokens on about 54,000, 0.3 percent, 0.7 percent if each of the 30 source-and-sink functions also needs a validator call of about 6 tokens. Below the report's 1.5 to 3 percent, but the figure measures labels and not the loop that matters (a model that gets the label wrong and repairs it): that cost needs a model run (9.517). If arguments and environment count as sources, the number of flagged functions is the count above, not a small number.

## 7. Recommendations that survive

Ordered by value per week. Items are in `docs/tasks.md` as 9.515 to 9.523.

| # | What | Why | Cost | Risk | How to test or measure |
|---|---|---|---|---|---|
| 1 | Probe what leaks a secret today (9.515) | The Json hole shows the report's opacity claim is false by default | 0.5 day | none | a canary through every formatter, encoder, log, panic, `--sim` trace; the table is the result |
| 2 | An opacity-only `Secret[T]` in the library (9.516): redacting `Show`, an encoder that refuses, no equality or hash, one `expose` | closes print, log, panic and serialise leaks without a compiler feature, no zeroisation promised | 1 week | conflicts with the gate of 9.488, a maintainer decision | the canary table has zero leaks; mutants (a derived Json, a `==`) are caught |
| 3 | Measure how often models write the unsafe sink (9.517) | the corpus has no server, so the benefit is unknown; no figure of the report is usable | 1 day and model runs | needs a budget | injection-prone tasks, the repair-loop harness; a rate per sink |
| 4 | Audit flows with the taint engine of `ctcheck.sq` (9.518) | measures how many flows exist and how many labels a rule would force, before a language change | 1 to 1.5 weeks | SIR loses names, string building hides flows | seeded flows all found, hand-checked sample of findings |
| 5 | Literal-only text for SQL and command arguments (9.519, a decision first) | the one mechanism with field evidence (Google, sqlx) | 2 weeks | breaks programs that build identifiers; a hatch that models learn | the sets of 9.517 and 9.518 decide; mutants; zero false rejects on std and examples |
| 6 | Releases are counted and never a machine fix (9.520) | the escape-hatch risk is real even without evidence | 2 days | none | a test over every fix producer; a count per package |
| 7 | What a record file may hold (9.521) and the wording of the guarantee (9.522) | honest claims | 1 day | none | canary in the record log; a wording review |
| 8 | Parked with triggers (9.523): an `Untrusted[T]` type, label inference like effects, `SecretCt`, `!declassify`, program-counter tracking, SIR scrubbing | not before the numbers | 0 | | trigger text in the item |

First slice to build: items 1 and 2 (the probe, then the opacity-only `Secret` with redaction in `Show`, in encoders and in the trace), because they need no compiler feature, close a leak that exists today and can be tested with canaries under `--sim`; in parallel the two measures (3 and 4) that decide whether typed sinks (5) are worth their cost. Typed sinks for SQL and command text are the second slice, only on those measures. In the library the redaction of `Show` for keys that `std.tls` and `std.crypto` hold falls out of 9.488.

What not to build (now): a two-axis lattice with `SecretCt` as a type; `!declassify` or `!assert_trusted` as effects; whole-language program-counter tracking; runtime label monitors; `Untrusted[T]` on every external read; backend scrubbing and SIR wipe barriers before 9.487 has numbers; a claim of noninterference; the report's thresholds.

How the existing machinery tests the plan: the fuzz and generation harnesses for the encoders and the sinks (a generated struct with a `Secret` field through every encoder); the mutation scripts of `compiler/tests/tools/check_mutants.py` for any new check (drop the redaction, drop the literal rule); `--sim` for canaries (fake `net`, `fs`, `rand` and `env` hold a seeded secret, the run output, the trace hash input and the record file are scanned); `selfcheck-ct` and its engine for the flow audit; the effect oracle of 9.166 for any capability name added.

## 8. What could make it a mistake

- Building the labels before knowing that models write unsafe sinks: the corpus has none; the measure may say the rate is already low for SQL and process (the existing parameter and argv APIs are the easy path) and high only for paths and HTML.
- A `Secret` that is printable through one forgotten route (Json was one, equality and hash may be others): the canary table must be a regression test, not a one-time check.
- A release hatch that is easy: models copy what compiles. The count (9.520) and the rule that no fix inserts it are the guard, and the measure of 9.517 includes how often a repair reaches for it.
- Claiming more than explicit secrecy: a `Secret` that stops printing does not stop `if secret > 5 { print("big") }`, a length that leaks, a panic caused by the secret, or timing.
- Spending weeks on scrubbing for a threat the measure of 9.487 may not find.

## 9. Claim table (checked claims)

Verified: Filament contents; Flowistry 94 percent; Lifty; LIO* in F*; Carapace; JFlow features; the Paragon list of Jif's shortcomings; Jasmin internal inference; Jasmin public conditions, indices and addresses; Jasmin speculative level; Google no SQL injection over a decade; Google XSS figures; Google `TrustedSqlString` and review of unsafe APIs; TaintDroid 14 and 4.4 percent; TaintDroid 68 across 20 of 30 and 105 with 37; TaintDroid implicit flows; FlowDroid 93 and 86 percent; Caisson 1.35 against 3.34; Sapper 4 percent; the zeroize post; the zeroize docs; zeroizing-alloc and Apple's allocator; the coins issue on moves; Pysa attribute taint; Pysa sink-scoped sanitizers; the Semgrep rates; the Cycode table (as a vendor's); OWASP A05 and A10; the AppSec Santa study figures (A10 tied); `SqlSafeStr` in sqlx 0.9; the GitHits numbers (single fixture, vendor); RUSTSEC-2024-0363; BatBadBut facts; SE-0414 exists; Swift 6.4 released on 15 September 2026; Paragon builds on Paralocks for Java; Cocoon's unchecked escape (Filament text).

Wrong or overstated: noninterference wording; Anota as a SAST study; the MDPI study as a Pysa and CodeQL evaluation; Pysa default BaseException sink; CWE ranks; Jasmin "must" post-optimization; reward-hacking evidence; wrong titles and authors, the sqlx citation and the SE-0414 analogy; the compiler-closes-all-gaps claim; the Cycode and Semgrep framing.

Not verifiable: SecVerilog 1 percent; the 1.5 to 3.0 percent estimate; the telemetry thresholds; polymorphic flow inference on SIR; Lifty's three-primitive trusted base and other numbers not re-opened; the February 2025 study.
