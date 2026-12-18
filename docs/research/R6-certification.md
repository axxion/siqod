# R6: certification, what a language and a compiler need for safety-critical use

Status: a first pass, written 2026-12-13. Input: one deep-research report (about 70,000 characters, 11 sections, an
appendix of about 100 source entries in the first capture), kept privately and not in this repository. This file is the audit of that report
against primary sources, what survives, and the plan that follows. Items are 9.463 to 9.469 in `docs/tasks.md`.

Capture note: complete text (export). The first pass used a browser capture cut inside the source list, partly rebuilt by hand, with no citation markers. The second pass read the full text (86,955 characters against 70,209), whose 129 numbered footnotes bind a claim to its source; section 2 notes each verdict that changed by it, and section 9 lists what the capture lacked.

Labels used here: VERIFIED (a primary or vendor page says it), WRONG (a primary source says otherwise), OVERSTATED
(true in part), UNVERIFIABLE (the source is paywalled or no public page was found; no guess is made). A claim the report marks
[Inference] or [Opinion] is judged as that, not as a fact.

## 1. What is established

- A standard qualifies a product and a process, not a language. What a language can do is make the evidence cheap:
  a small subset with defined meaning, bounded memory and time, and a compiler whose behaviour is written down and
  tested against that text.
- Tool qualification is the cost centre for a new compiler. The classification schemes are public in outline:
  DO-330 criteria 1 to 3 against the software level give TQL-1 to TQL-5 (verified); ISO 26262-8 combines tool impact
  (TI1, TI2) and error detection (TD1 to TD3) into TCL1 to TCL3, and a compiler is usually TI2 and TCL3 or TCL2;
  IEC 61508-4 classes off-line tools T1 to T3, and an optimizing compiler or linker is T3; IEC 62304 has no tool class.
- The cheapest path that a real product took is Ferrocene (Rust): the language reference written first and numbered, a
  public qualification plan, a traceability table from the reference to tests, a known-problems list, a safety manual,
  and an independent assessor (TUV SUD). Its documents are public. This is the model to copy at the level of method.
- A mechanised proof of a whole compiler is not required by any standard. CompCert shows the cost (the vendor states
  about 100,000 lines of Coq and six person-years) and also its limit: the front end, the assembler and the linker are
  outside the proof, so a validator and a test suite are still needed.
- The first market where a young language can plausibly be used is not avionics or ASIL D. It is software where the
  standard asks for a documented process and a stated coding rule set, not for structural coverage of a qualified tool
  chain: IEC 62304 class B (medical, Linux-class hardware), or IEC 61508 SIL 1 to 2 in industrial edge software.
  This is an opinion of the report; the audit found nothing against it, and the reasons are in section 5.

## 2. Audit of the report, claim by claim

The first pass could not match a claim to the entry the report meant (no markers). The second pass, with the footnotes, re-read the cited page for every row that was UNVERIFIABLE, WRONG or OVERSTATED; rows marked "(full text)" changed by it. A footnote number counts lines of the list at the end of the report; section 11.2 of the report uses another numbering. No package was downloaded or installed.

| # | Claim in the report | Result | Evidence or note |
|---|---|---|---|
| 1 | Ferrocene is qualified for ISO 26262 ASIL D, TCL3 | VERIFIED | Vendor home page and the qualification plan page |
| 2 | Ferrocene: IEC 61508 SIL 3, with support for customer claims to SIL 4 (the repository README says SIL 4) | VERIFIED | The web page and the README differ in wording; the report states both |
| 3 | Ferrocene: IEC 62304 class C | VERIFIED | Home page lists it; the plan lists no tool class for it |
| 4 | Ferrocene: EN 50716 class T3 | VERIFIED (as a plan) | The public qualification plan lists EN 50716 class T3; the page is an unsigned draft from a development branch, so this shows the plan, not a held certificate |
| 5 | A certified subset of the core library at ISO 26262 ASIL B and IEC 61508 SIL 2 | VERIFIED | Home page |
| 6 | Ferrocene sources are MIT or Apache-2.0 | VERIFIED | README |
| 7 | The traceability table has 349 reference sections and 54 CLI options at 100% | OVERSTATED (stale) (full text) | The matrix page is too large for the fetch tool; a search summary of the current page gives 331 of 352 sections linked and 21 informational, and 54 of 54 CLI options at 100%: the 54 is right, 349 is an older snapshot of a moving document |
| 8 | Individual Ferrocene seat for 25 euro a month (240 a year), 2024 | VERIFIED as a plan (full text) | The vendor post of November 2023 announces 25 euro a seat a month or 240 a year for early 2024 (organisations: ten seats minimum); whether it is the price today is unknown. Still no budget line on it |
| 9 | The Ferrocene Language Specification was donated to the Rust Project in March 2025 | VERIFIED | Rust Foundation announcement and the Rust blog of 2025-03-26 |
| 10 | Rust async runtimes are outside the current qualification | VERIFIED (secondary) (full text) | A consultancy page says the current qualification "does not cover" async runtimes (Tokio, Embassy) |
| 11 | SAE JA1020 (Rust in critical systems) was published March 2026 | VERIFIED | SAE listing; the report's URL uses a different host than the listing, the title and number match. The consortium site still calls it a members-only draft |
| 12 | The Safety-Critical Rust Consortium publishes coding guidelines with a deviation process | VERIFIED | The site exists; version 0.1; about 20 topic areas; has a compliance and deviation section |
| 13 | CompCert: 100,000 lines of Coq, 6 person-years | VERIFIED (vendor) | AbsInt page. Older papers give smaller numbers for smaller scopes (37,000 lines, 2 person-years for the back end), so the figures are not in conflict |
| 14 | Csmith found no wrong-code bug in CompCert's verified part in 6 CPU-years | VERIFIED | Csmith found bugs only in the unproved parts, as the report also says |
| 15 | CompCert current version 3.17, Feb 2026 | OVERSTATED (stale) | The project page now shows 3.18 (Aug 2026). Not a wrong claim, a dated one |
| 16 | AbsInt and Airbus qualified CompCert for DO-178C and ISO 26262 credit | OVERSTATED | The page names DO-178C, DO-333 and DO-330 credits for a flight computer (March 2026); ISO 26262 is not on that page |
| 17 | CakeML needs a garbage collector and has no qualification package | UNVERIFIABLE (qualification part) | The cited forum thread supports "high-level and garbage collected" (Pancake is the low-level offshoot); nothing on qualification, and the report itself says it found none |
| 18 | AdaCore tools certified to DAL A, ISO 26262 ASIL D, EN 50128 SIL 4, IEC 61508 SIL 4 | VERIFIED (with a note) | AdaCore's page says this of its products and toolchains in general, not of one product named GNAT Pro |
| 19 | GNAT Pro costs about 5,000 dollars a seat | UNVERIFIABLE | The vendor page shows no price ("request pricing"); a 2024 forum thread repeats a five-seat minimum at 5,000 dollars per seat per year, anecdotal, not the 2019 thread the report cites |
| 20 | Green Hills MULTI and compiler qualified to IEC 61508 SIL 4, EN 50128 SIL 4, ISO 26262 ASIL D | VERIFIED | Vendor page; it names the 2011 edition of ISO 26262 |
| 21 | Arm Compiler for Embedded FuSa 6.22 LTS: TUV SUD certificate, qualification kit, user-based licence only | VERIFIED | Arm pages. The exact SIL and ASIL wording for 6.22 was not on the pages that could be read |
| 22 | TI's compiler qualification kit is free, process-based for ASIL A/B and validation-based for ASIL C/D and SIL | VERIFIED | TI page: free for TI customers |
| 23 | aiT analyses Arm, PowerPC, TriCore and RISC-V binaries | WRONG (partly) | The aiT targets page (www.absint.com/ait/targets.htm) lists RISC-V only as "Prototype, not widely advertised for now", on request. StackAnalyzer does list RISC-V. TimeWeaver for RISC-V is a custom project version. This matters for Siqod's RISC-V plans |
| 24 | TimeWeaver combines static paths with hardware trace (ETM and others) | VERIFIED | AbsInt pages |
| 25 | OTAWA is open source, uses flow facts (FFX), works with oRange and SWEET | UNVERIFIABLE (licence) | The project page says open-source toolbox; LGPL is probable (a 2007 paper and a mirror), the licence file was not read |
| 26 | RapiTime facts "could not be verified" | Filled in | RapiTime is a hybrid, measurement-based tool with source instrumentation for C, C++ and Ada, sold with qualification kits and said to be usable at DAL A |
| 27 | DO-178C objective counts 71, 69, 62, 26 by level | VERIFIED | Several sources agree |
| 28 | Objectives with independence: 30, 18, 5, 2 | VERIFIED (full text) | The cited guide gives 71, 69, 62, 26 and 30, 18, 5, 2 (hedged "check against your copy"); the 33, 21, 8, 5 of the first pass came from a vendor table that the report does not cite |
| 29 | DO-178C Table A-7 rows 5 to 9 (MC/DC, decision, statement, coupling, object code not traceable to source) | UNVERIFIABLE | The cited guide describes the MC/DC, decision, statement and coupling requirements by level but never names Table A-7 or its rows |
| 30 | DO-330 TQL matrix (criterion 1: TQL-1 to 4; criterion 2: TQL-4 at A and B, TQL-5 at C and D; criterion 3: TQL-5) | VERIFIED | Vendor briefing reproducing the matrix |
| 31 | DO-330 has up to 76 objectives; TQL-5 needs tables T-1 to T-7 | UNVERIFIABLE | The marker is ambiguous (T-7 plus a footnote); the likely source is a PDF that does not decompress here; no objective count found |
| 32 | DO-332 (object-oriented technology) adds rules for type consistency (OO.6.7.2) and robust dynamic memory management; it applies only where those techniques are used | VERIFIED | TASKING guide. DO-333 is formal methods (the report has this right) |
| 33 | DO-333 FM.1.6.1: a formal model needs a defined syntax and semantics | UNVERIFIABLE (clause number) | The idea (unambiguous mathematical syntax and semantics) is public; the cited thesis host and guide do not contain the clause number |
| 34 | ISO 26262-8 clause 11: TI and TD give TCL; qualification methods 1a to 1d; 1d not highly recommended at TCL2 in 2018 | VERIFIED (full text) | Siemens, which the report cites, says method 1d is no longer highly recommended at TCL2 in 2018 and names clauses 11.4.5 (TI, TD, TCL) and 11.4.6 (the four methods); the other cited page (governancedocs) only says clause 11 |
| 35 | ISO 26262-6 clause 5.4.6, Table 1, 9.4.4 and Table 9 numbering | UNVERIFIABLE | LDRA (cited) supports 9.4.4 and Table 9 (MC/DC recommended at A to C, highly at D); 5.4.6 and Table 1 rest on copies of the standard, not read |
| 36 | MC/DC is highly recommended at ASIL D | VERIFIED | Consensus of the secondary sources |
| 37 | In section 5 and 9.4: structural coverage is "mandatory at ASIL B to D" and "required" for IEC 62304 class B and C | WRONG | ISO 26262 gives recommendation levels, and a deviation with a rationale is allowed; IEC 62304 asks for unit acceptance criteria, which for class B may be met by static analysis or review. The firm finding is the report's self-contradiction: sections 2.2 and 8.1 say recommended levels and no MC/DC for class B, sections 5 and 9.4 say mandatory or required. For ISO 26262 the secondary sources agree on recommendation levels; for IEC 62304 a search could not confirm what clause 5.5 says about coverage. The standards are paywalled, so treat the flat statement as probable, not proved |
| 38 | IEC 61508-4 tool classes T1, T2, T3 (T3: compilers, linkers) | VERIFIED | Part 4, 3.2.11 (several sources) |
| 39 | IEC 61508-3 clause 7.4.4 and Table A.3 for tools and languages | UNVERIFIABLE (likely) | The publisher's table of contents gives 7.4.4 as "support tools, including programming languages" and Table A.3 as support tools and languages; the text is not read |
| 40 | IEC 62304 Edition 2 is still a draft, with two rigor levels replacing classes | VERIFIED | The draft reached the final stage in 2026; publication is expected in 2027; Edition 1.1 stays the harmonised one |
| 41 | FDA recognises IEC 62304 as consensus standard 13-79 | VERIFIED | FDA database entry (Edition 1.1, 2015) |
| 42 | EN 50128 replaced by EN 50716:2023; EN 50657 merged | VERIFIED (substance; date secondary) (full text) | Cover of the standard; a consultancy says EN 50128 is withdrawn from 1 December 2023 |
| 43 | EN 50716 clause 7.3.4.25 and Table A.15 replace the list of named languages by properties | VERIFIED (full text) | A Swiss test-body page (cited in the report's table) says the table no longer lists languages (Ada, BASIC, C, PL/M) and now lists properties (modular programming, strict typing, testability); the clause number 7.3.4.25 is not on it |
| 44 | UNECE R155: new types from July 2022, all new vehicles from July 2024 | VERIFIED | UK VCA and others (small-series dates differ) |
| 45 | ISO/SAE 21434 clause layout (5, 6, 7, 8, 9, 10, 11, 15) | VERIFIED (layout) | Clause 5.2(h) is not on the page the report cites (it names clauses 7, 8, 10, 11, 13, 15; fuzzing is not tied to clause 11) |
| 46 | MISRA Dir 4.12 and Rule 21.3 ban dynamic allocation | VERIFIED | Tool maker rule pages |
| 47 | MISRA C:2023 has 221 guidelines; C:2025 about 225 | VERIFIED (hedged) | Vendors count 223, 224 or 225 for 2025; the report hedges |
| 48 | MISRA C++:2023 has 179 guidelines | VERIFIED (full text) | A cited vendor page says 179 rules and directives for MISRA C++:2023 (a search summary: 4 directives and 175 rules) |
| 49 | CERT FLP30-C: no floating-point loop counters | VERIFIED | SEI wiki. FLP02-C, FLP04-C, FLP34-C and MSC23-C were not retrieved |
| 50 | Ada Ravenscar and Jorvik profiles, a certifiable multicore runtime of about 11 KSLOC | VERIFIED (full text) | The cited paper says about 100 Ada packages, about 11 KSLOC, a Ravenscar and Jorvik runtime; note: it is the restricted-tasking part of the runtime |
| 51 | Phrack 73: seven CVEs for kernel soundness bugs in Lean 4 and Rocq | VERIFIED | The article lists 2 for Lean and 5 for Rocq (one of them dates from 2020) |
| 52 | Sonair's ultrasonic sensor is SIL 2 and built in Rust | VERIFIED | Vendor datasheet and press. That it used Ferrocene is not stated |
| 53 | Theiling and Wilhelm: 17 to 40 percent less overestimation | UNVERIFIABLE | The paper is on a host that refuses downloads; the footnote the report binds to the figure is a webinar video, not the paper |
| 54 | Cited URLs | See section 3 | |

Counts after the full text: 53 claims (row 54 is the citation check); 38 VERIFIED (including the hedged ones; first pass 32), 5 WRONG or OVERSTATED
(rows 7, 15, 16, 23, 37; first pass 4), 9 UNVERIFIABLE (rows 17, 19, 25, 29, 31, 33, 35, 39, 53; first pass 16), one filled in (row 26). No row was judged an invented citation, and no cited URL gave 404 (section 3).

Bindings found by the footnotes that matter: row 37 (below) cites one page that covers DO-178C only; the CompCert figures of row 13 are not on the page the report cites (they are on the vendor page of the first pass, so the claim stands); the GNAT Pro levels of row 18 are on the vendor safety page, not on the product page the report cites; the Ferrocene IEC 62304 class B claim for a Rust sensor firm rests on a consultancy page, not on the Ferrocene pages.

## 3. Citations

- Existence sweep: all 100 distinct URLs of the report's source list were requested once with a plain client (a header
  request, then a one-byte range request where that failed; no bodies kept), except 5 copies of paywalled standards
  (see below). Result: 87 answered 200; 11 answered 403 (hosts that refuse automated clients: ResearchGate, UNECE, NRC,
  Arm support, MathWorks and others), 1 answered 401 (a vendor page that did read in a browser-like fetch), 1 did not
  answer at all (a BusinessWire release of 2026-11-17, 403 also in the second tool). None answered 404, so no cited
  page is known not to exist. Second pass, all 138 distinct URLs of the full list (status only): 57 answered 200, 59 answered 206 (range request), 3 answered 401 and 12 answered 403 or 429 (hosts that refuse automated clients; three of them were read through another tool), 3 gave no answer to the sweep tool and two of those are alive; none was dead. Five entries of the report's section 11.2 carry a description that does not match the title of the page behind them (a Munich dissertation cited for DO-333 FM.1.6.1, a WCET paper, a landing-aid paper cited as a DLR certification overview, an NRC document, a ResearchGate paper on an operational design domain cited for EN 50716); the claims they carry stay unsupported by them. Existence is not support: the blogs (Kealu, Zyberum, Komainu, Safeguard and others) were
  not read, so the report's open question about agent-written code and the EASA paper rests on pages that were not
  checked.
- Pages that exist and match their title: the Ferrocene home page, the repository and the qualification plan, the
  Rust Foundation announcement, the Safety-Critical Rust guidelines site, the Phrack article, the CompCert page,
  the AdaCore, Green Hills and TASKING pages, the Arm pages, the TI kit page (the kit exists; the fetch returned no
  text), the Dagstuhl paper.
- One URL whose host differs from the real listing (SAE JA1020). Harmless.
- Sources of weak standing that carry weight in the report: Reddit and Hacker News threads, blogs of vendors and
  consultants, and educational guides. Where the report leans on them (price of a seat, CakeML, GNAT Pro cost), the claim
  stayed UNVERIFIABLE.
- Two sources are copies of paywalled standards on file-sharing or document-hosting sites (an ISO 26262 part 6 PDF on a
  private host, Scribd copies of EN 50716, EN 50128 and IEC 62304). Do not use them as evidence and do not store them
  in this repository; buy the standards or use the vendor summaries.
- Many entries say "date not stated"; those facts need the vendor's own page before they are quoted.

## 4. Reliability verdict by section of the report

| Section | Verdict |
|---|---|
| 1 Summary | Reliable in direction; repeats the coverage error of section 5 |
| 2 Standards | Mostly reliable on structure (tool classes, TQL matrix, TI/TD/TCL, R155); the full text confirms ISO 26262-8 11.4.5 and 11.4.6, the DO-178C objective counts and the EN 50716 property table; other clause and table numbers stay unchecked. Structural coverage is overstated for ISO 26262 and IEC 62304 |
| 3 Subsets | Reliable on MISRA and CERT in outline; counts vary by vendor; Rust items verified |
| 4 Compiler qualification | Reliable on Ferrocene, CompCert, Arm, Green Hills, TI. Cost data: the seat price is a 2023 announcement (full text), the GNAT Pro figure is anecdotal. Said honestly by the report itself where it found nothing |
| 5 Siqod audit | The mapping is a fair first reading but was written without the repository: it lists as missing some things that exist (section 6 below) and treats reference counting as a worry on every path |
| 6 WCET and stack | Method correct; the tool list is too optimistic for RISC-V (row 23) |
| 7 Formal semantics | Sound advice: do not mechanise the backend now; the Phrack point is real but small |
| 8 Plan and market | An opinion; consistent with the audit |
| 9 Priorities and costs | The costs are guesses, not measurements. The order is reasonable |
| 10 Open questions | Good; all five remain open |
| 11 Sources | Needs the cleaning in section 3 |

## 5. What is wrong or risky in the report, in short

1. Structural coverage is not mandatory at ASIL B to D (it is recommended, highly at D for MC/DC) and is not required by
   IEC 62304 class B. The consequence in the report ("without MC/DC, ASIL D is blocked") is too strong; it is a strong
   expectation of assessors, not a clause.
2. aiT does not yet cover RISC-V as a product. Only StackAnalyzer lists it. A WCET plan for Siqod's RISC-V targets has
   to start with stack bounds, not time bounds.
3. A seat price for Ferrocene (an announcement of 2023: 25 euro a month, 240 a year) and a price for GNAT Pro (anecdotes only) are not established today. No budget line should depend on them.
4. Some clause numbers (ISO 26262 5.4.6; DO-333 FM.1.6.1; EN 50716 7.3.4.25; ISO 21434 5.2(h); DO-178C Table A-7 rows; DO-330
   "76 objectives") are plausible but not confirmed. Buy the texts before any document of ours cites a clause.
5. The costs in weeks (section 9 of the report) are the model's guesses. The estimates below come from reading the
   code base and also need a first measurement.
6. DO-332 is a supplement for object-oriented technology and applies in an avionics project only where those techniques
   are used. The report's chain "reference counting means DO-332 Table A-7 verification" is true only for DO-178C work, and
   Siqod's own `!noalloc` already closes the question on the paths that matter.

## 6. What Siqod already has as evidence, and what is missing

Read from `docs/verification.md` and `docs/design.md`.

Already evidence (each is a measured property, not a claim):

- Reproducible output: the same program and input give the same bytes; checked by a corpus run twice on every backend,
  with mutants that must fail it (9.355). A reviewer can rerun it.
- Negative bounds `!noalloc` and `!nopanic`, checked transitively over the typed tree, with an oracle test suite
  (7.9, `bounds.sq`). This is close to what MISRA Dir 4.12 and a "no exceptions" rule ask for, and it is a compiler check,
  not an external lint.
- Contracts proved by a linear-arithmetic procedure with certificates that a small separate checker re-checks, and a
  written list of what a proof rests on (`docs/verification.md`, "What a proved claim rests on"). That is the shape of a
  tool qualification argument already: an untrusted prover, a small trusted checker, a stated trusted base.
- Optimizer rules checked exhaustively on small widths with mutants, an always-copy oracle, a register allocation
  checker, and an effect trace check. Differential fuzzing of the compiler.
- A constant-time check on the optimized IR for the cryptography (9.158). It is a security argument (ISO 21434 type
  evidence), not a safety one.
- A deterministic simulator with faults (`--sim`) and fuzzing. Useful evidence for robustness tests; it does not replace
  tests on the target.
- `siq test --coverage`: lines and branches (7.20). Branches are the outcomes of the SIR branch and switch terminators
  (a branch has no position of its own, so a marker carries the expression's position). It is the base for MC/DC, not
  MC/DC.
- Self-hosting with pinned seed hashes (`bootstrap/seeds.sha256`). Whether two stages of the compiler give identical
  bytes is not stated in the documents read for this pass; 9.468 first checks that and records it.

Missing, in the order of the evidence they unlock:

1. A numbered normative statement of the language. `spec/core.md` is a model-facing sheet of 73 lines and `design.md`
   is a decision record of 400 KB, neither is a reference with stable paragraph numbers.
2. A written subset definition for safety use, as a checkable profile. The pieces that exist are `!noalloc`, `!nopanic` and the
   effect ceilings. A check that every loop has a bound, and `decreases` for recursion (9.82), do not exist yet (9.32 and
   9.82 are open), so the termination part of a subset is new work. There is no document and no single switch.
3. Requirements traceability (requirement, code, test, result) with a file format and a checker.
4. Condition-level coverage, that is MC/DC, and a statement of how the instrumented and released code relate.
5. A stack-bound report from the backend for `!noalloc` non-recursive code. WCET exposure comes after it and needs a
   microcontroller target to be useful (R4 in `docs/vision.md`).
6. A written semantics of the subset. A mechanised one is parked (9.377 a); the prose one is the first step, and 9.27
   (an independent reference evaluator) is the executable form of it.
7. A tool qualification evidence folder: tool operational requirements, a machine-readable known-problems register,
   a configuration index per release, a safety manual of what the compiler does and does not promise.

## 7. The staged plan that survives the audit

Costs are engineering weeks of one person (the maintainer or an agent run under review). Each line has a risk and what
would make it a mistake. "Test or measure" is the acceptance in `docs/tasks.md`.

### Next 6 months: cheap, high evidence value

1. **A written subset, `docs/subset.md`, and a checkable profile (9.463).** What: a list of rules with stable IDs (no
   recursion without `decreases`, loops with a bound the compiler proves, `!noalloc !nopanic` on the marked functions,
   no float equality, no `!unsafe`, a closed list of library modules); one switch that fails the build on any rule.
   Why: coding-rule evidence is asked for by every standard in section 2 and is the first thing an assessor reads.
   Cost: 4 to 6 weeks. Risk: low; the checks exist. Test: a negative test per rule, a positive program that passes.
   Mistake if: the profile is wider than what the checker can enforce, or it is written without the maintainer's own
   decision on reference counting on non-`!noalloc` paths (stated as a policy, not hidden).
2. **Requirements traceability as a plain file (9.465).** What: a TOML file that maps requirement IDs to functions and
   tests, a checker for orphans in both directions, a JSON and CSV export. No new syntax in the first stage.
   Cost: 3 to 4 weeks. Risk: low. Test: one worked example (a small class B style module) with zero manual
   reconciliation. Mistake if: it invents a closed format; export something a requirements tool can read.
3. **Tool qualification evidence folder and known-problems register (9.468).** What: the folder layout, a register in a
   machine-readable file filled from the Log (affected versions, flags, workaround), a configuration index per release,
   a bootstrap determinism gate if one does not exist. Cost: 2 to 3 weeks. Risk: low. Test: the register is generated
   and a release produces the index. Mistake if: it is an informal issue list with no severity.
4. **Stack-bound report from the backend (9.466).** What: per-function frame size and a call-graph bound for non-recursive
   code on the three native architectures. Cost: 3 to 5 weeks. Risk: medium (frames change under the optimizer and the
   register allocator; the report must be computed from the final code). Test: a measured high-water mark on real runs
   never exceeds the bound, and the bound is within a stated ratio. Mistake if: it is built before the target with a few
   KiB of RAM exists and answers a question nobody asks; keep it small.
5. **Condition coverage (MC/DC) on top of 7.20 (9.464).** What: per decision, which conditions were shown to
   independently change the outcome, masking MC/DC, a JSON report, and a stated relation to the released code (the
   instrumentation is a test build option and changes no release bytes). Cost: 5 to 8 weeks. Risk: medium (short-circuit
   forms and the SIR lowering must keep the source condition identity). Test: a truth-table oracle for compound
   decisions and a mutant that breaks one pair. Mistake if: it is source-only and the claim reaches object code.
6. **Written semantics of the subset in prose (9.467).** What: numbered rules for the subset only, each cited by tests,
   linked to the reference evaluator of 9.27 when that exists. Cost: 6 to 10 weeks. Risk: medium (prose drifts; a CI
   check on citations stops that). Test: every rule ID is cited by at least one test and every test of the subset cites
   a rule. Mistake if: it tries to cover the whole language or the experimental surfaces.

Sum: 23 to 36 weeks if done one after the other; items 1, 2 and 3 can overlap. The first three are what to start with.

### Next 2 years

- A microcontroller target (Cortex-M, RV32), already tracked as R4 in 9.447. Safety work on it follows R4, not the other
  way round: it is the largest cost (the report's 16 to 24 weeks is a guess) and it widens the market, but it is
  independent of certification evidence on the existing targets.
- Export of loop bounds and control-flow facts for a binary WCET tool, after an evaluation of StackAnalyzer and aiT
  on a real Siqod ELF. Needs an evaluation licence from the vendor (maintainer action).
- An independent assessor review of the evidence folder (a pre-assessment, not a certificate) by a body that already
  assessed a compiler.
- Object-code level MC/DC and the relation between source and object coverage.

### What to postpone

- Mechanised proofs of a backend or of the language (9.377 a, with its triggers). The prose semantics and the reference
  evaluator give most of the value.
- DO-178C DAL A and B kits and anything needing TQL-1 to TQL-3.
- Multicore interference, async, GPU and NPU runtime certification.
- Any claim of "certified" or "qualified". Say "evidence for". No marketing line until an assessor writes one.

### First realistic segment

Software for medical devices (IEC 62304 class B) or industrial edge devices (IEC 61508 SIL 1 to 2) on Linux-class
hardware (AArch64 or x86-64), where the buyer's own process carries the certificate and the toolchain is documented
under a build-environment and coding-rule requirement. The reasons: the targets exist today; class B asks for
documented unit criteria, not MC/DC; the project's own strengths (reproducible builds, `!noalloc`, proofs with
certificates, simulation) answer the questions such an audit asks. A product claim in this segment still needs a
notified body or an assessor and the manufacturer's own risk file; the language does not remove that work. Automotive
(ASIL B and above) comes after the microcontroller target; avionics after that and only with a customer.

## 8. What needs the maintainer

- The standards texts. Priority: IEC 62304 (Edition 1.1), IEC 61508-3 and -4, ISO 26262-6 and -8, then EN 50716, then
  DO-178C and DO-330. Until then a clause number is not cited in any Siqod document.
- A decision on reference counting for non-`!noalloc` code under the profile (policy, written in `docs/subset.md`).
- A vendor evaluation licence for a stack and WCET tool, when item 9.466 is done.
- Deep-research follow-ups worth running (each a narrow question): (a) what an IEC 62304 class B assessor accepted as
  compiler evidence in a real Rust or Ada project; (b) the Ferrocene qualification report, read in full, as a template for
  our evidence folder; (c) assessor treatment of agent-written code and the human-review boundary (the report's open
  question); (d) MC/DC on short-circuit code after optimization, the published practice for object-code correspondence;
  (e) prices of qualification services, from vendors, as quotes.

## 9. What the full text added (second pass)

What the capture lacked: the 129 numbered footnotes (a title and URL each, binding every claim to its page), the complete source list in section 11.2 (138 distinct URLs against the 105 of the capture; 33 entries were missing, among them the pages the cited claims actually sit on), and the exact table cells. The common part, body and tables, is the same text; the hand-typed source part of the capture held the same URLs as the real list, in a different order, and none that the real list lacks.

Verdict changes by the full text: UNVERIFIABLE to VERIFIED for rows 8, 10, 28, 34 (sub-clauses), 43, 48 and 50; UNVERIFIABLE to OVERSTATED for row 7 (stale counts); row 37 (coverage "mandatory") is still WRONG and now also shown to be mis-bound: its footnote covers DO-178C only, and the LDRA page the report cites elsewhere says "recommended" for ASIL A to C and "highly recommended" for D. Row 23 stays WRONG (aiT lists RISC-V as an on-request prototype; StackAnalyzer lists it). Row 15 is more stale now (CompCert 3.18, August 2026). Plan items 9.463 to 9.469: no acceptance, premise or number changed; the header counts of the block in `docs/tasks.md` were updated.
