# std.regex: findings of the cross-check

Status (item 9.800): F-001 to F-005 are fixed; `known_findings.json` is empty. What each one became: F-001 a loop with a count over a body that can be empty ends at the first iteration that matched the empty text, and the group holds that empty iteration (as Perl and Python); F-002 a count of seven or more digits is `bad repetition count`; F-003 a quantifier right after a quantifier (`a*+`, `a**`, `a{2}{2}`) is an error, as in Rust's `regex`, and not possessive; F-004 the head of `std.regex` and the topic sheet say `\w \d \s \b` are ASCII; F-005 `[[:alpha:]]` and the 13 other POSIX names are classes (ASCII), an unknown name or a negated one (`[[:^alpha:]]`) is an error. The text below is the record of the findings as they were found.

The base is in `bench/regex` (item 9.799): a reference backtracking matcher (`refmatch.py`), a seeded generator of patterns and texts, 73 hand-written tricky cases, and the resource tests. The reference was checked against Python's `re` on 79,000 random cases with no difference; that check leaves out the patterns with a loop over a body that can be empty (engines differ there) and an empty text with `\B` (Python never matches it), so those two are checked only against the documented rule. A run of `fuzz.py --cases 100000 --seed 1` printed:

```
tricky cases: 73, disagreements with the engine: 2, with the reference: 0
random cases: 100000 run, 99969 judged, 31 skipped (too hard for the reference), disagreements: {'group-nullable-loop': 8, 'contested': 16}
```

Every judged case agreed on whether the pattern compiles, on every match span (bytes) and on the text of every group, except those 8 (F-001) and 16 contested ones; the two tricky cases that disagree are F-001 and F-002. So the cross-check found two disagreements, F-001 and F-002; F-003 to F-005 are observations from probes of the syntax (the reference parses them as the engine does, so no random case could show them). The engine was not changed. Each item has a minimal repro, the answer expected, and what `std.regex` gives today. F-001 and F-002 are in `bench/regex/known_findings.json`, so the test does not fail on them and does fail on any other difference.

The semantics the reference follows are those of the head of `compiler/std/regex.sq`: the first match wins as in Perl (leftmost-first, not leftmost-longest), greedy and lazy quantifiers, an empty match moves the search on by one character, `^` and `$` are the start and end of the text (never of a line), `\w \d \s \b` look at ASCII only, `.` is any character but a line feed, offsets are bytes. An iteration of a loop that matched the empty text is the last one (the rule of `compiler/tests/regex_nullable.rs`).

## F-001: the group of a counted loop over a body that can be empty

A loop written with a count (`{m,n}`, `n` of 2 or more) whose body can match the empty text keeps the capture of the last non-empty iteration; Perl, Python and the reference give the empty text of the final, empty iteration. The spans are the same. On the probes `*` and `+` agree with Python.

| pattern | text | group 1, first match | `std.regex` |
|---|---|---|---|
| `(\|.){,2}$` | `b` | empty | `b` |
| `(b??){,2}\B` | `ba` | empty | `b` |
| `(.*?){,4}_` | `a_` | empty | `a` |

(In a Siqod string the brace is written `\{`.) In the 100,000-case run 8 cases differ from the reference where Python's `re` sides with the reference, and 16 more where Python sides with `std.regex`; those 16 are counted apart as contested, since what a loop over an empty body captures is not the same in every engine. Severity: low (the capture of an empty iteration, an unusual pattern).

## F-002: a count of seven or more digits is read as text

`a{1001}` and `a{100000}` are refused (`bad repetition count`), the limit being 1000; `a{99999999999}` and `a{1000000}` are not refused: the parser stops reading digits at 100,000, does not find `}`, and takes the brace as a literal, so the pattern is the text `a{99999999999}`. Expected: the same error as for `a{1001}` (Python 3.12 also refuses it: `the repetition number is too large`). Severity: low; a wrong pattern that is accepted and then matches nothing.

## Observations of the syntax (not found by the random run)

## F-003: `a*+`, `a++`, `a?+` are not refused and are not possessive

`a*+a` on `aaa` matches (`0 3`): the second quantifier is applied to the first loop, as in `(?:a*)+`. In Perl, PCRE, Java and Python 3.11 and later a `+` after a quantifier makes it possessive and the same pattern never matches (checked here on Python 3.12: `re.search('a*+a','aaa')` is `None`). A pattern ported from one of them silently changes meaning. Expected: an error (`nothing to repeat`) or the possessive meaning. `a**`, `a{2}{2}` are accepted the same way (stacked quantifiers nest). Severity: low to medium for a language whose patterns are written by models from other languages' habits.

## F-004: `\w`, `\d`, `\s`, `\b` are ASCII only and nothing says so

`\w+` on `café` matches `caf` (3 bytes), and `\b` sees a boundary between `é` and a following ASCII letter where Unicode word boundaries see none. The head of `std.regex` and `siq topic text` list the classes without saying they are ASCII, and there is no way to ask for the Unicode meaning (no `\p{L}`, no `(?u)`, no `(?i)`). Expected: a sentence in the head and the topic sheet, and an item for the Unicode classes (9.801). Not a code defect; found by the cases `word-mixed` and `boundary-words-mixed` of the benchmark and the tricky cases `\w is ASCII` and `\b between ASCII and accented`.

## F-005: `[[:alpha:]]` is a class of seven characters and a literal `]`

POSIX classes are not supported and are not refused: `[[:alpha:]]` is read as the class of the characters `[ : a l p h` closed by the first `]`, followed by a literal `]`. It matches `a]`, not `a`. Python reads it the same way but warns (`FutureWarning: Possible nested set`); Perl and PCRE take it as the letters. Expected: an error that names the unsupported syntax. Severity: medium (a model writes `[[:alpha:]]` often and the program silently finds nothing).

Note on F-001 (9.801): the rule reaches the iteration that makes the least count. `(a?){1,2}` and the like: when that iteration is empty, Perl ends the loop (its check is `count >= min` and nothing consumed) and so does the reference; Python's `re` tries another iteration, so on such patterns `std.regex` agrees with Perl and the reference and not with Python (the 16 'contested' cases of the 100,000 of seed 1 were of this kind, and the recorded group 2 of one line of `compiler/tests/lib/regex_fast.sq` changed from Python's answer to Perl's).

## F-006: the group of a loop inside a loop, both over bodies that can be empty (fixed, 9.810)

Fixed in 9.810: the marks of `Regex.add`, of the interpreter's matcher (`selfhost/src/hostregex.sq`) and of the DFA's closure (`close_f`) say which set of loops a thread had entered (`visit_loops`): the first thread at an op that has entered loops is kept as before, and a later one is dropped only when it entered the same set of loops (a thread that entered other loops is another thread, kept for the rest of the step). The sets are exact (a number for up to three loops, a log of the sets for more; no bit mask, so no limit on the loop heads), and a thread that has entered no loop takes the same path as before. Regression: `compiler/tests/regex_nullable.rs` (interpreter, native, wasm; the DFA too), and the 40,000 cases of seed 8 report no difference with and without `--dfa`; `known_findings.json` is empty. The text below is the finding as it was found.

Found by the 40,000-case run of seed 8 after 9.801 (3 cases; the 100,000 of seed 1 have none, and there were 8 and 16 in 100,000 before the rule of F-001 reached the last copy of a counted loop). `((?:a?){2,})*` on `a`: group 1 of the first match is `` in Perl, Python and the reference (the second iteration of the outer loop is the last and it is empty) and `a` in `std.regex`. The Pike VM drops a thread that reaches an op another thread reached in the same step, and tells two threads apart only by whether they entered a loop without a character since (`add`'s `entered`), not by which loops: the thread of the first iteration and the thread of the empty second iteration meet in the body of the counted loop with different sets of loops entered, and the second is dropped. The spans are never wrong (the harness compares them: 0 differences), only a group of such a pattern. Fix when it matters: key the marks by the set of entered loops (a bit mask when the program has at most 40 loop heads), in `add`, in `selfhost/src/hostregex.sq` and in the DFA's closure; it costs a hash lookup for each thread that is inside a loop body, so it needs measuring first. Severity: low. Recorded in `known_findings.json` as a class (`group-nullable-loop`); open as 9.810.

## What is not a finding

- Missing features, refused with a clear error as documented (`unsupported group syntax`, `unknown escape`): look-ahead and look-behind, back-references, `\Q..\E`, `\x{1F600}`, `\Z`, the flag `x`, negated POSIX classes. They stay out (the first two would end the linear time). The rest of this list is 9.801 and is done: `(?i)` (the simple case mappings of `std.unicode` plus the Kelvin sign and the long s), `(?m)`, `(?s)`, `(?u)` (Unicode `\d \w \s \b`), `\A` and `\z`, named groups (`(?P<name>..)`, `(?<name>..)`, `Match.named`, `Regex.names`, `Regex.group_index`, `${name}` in `replace`), `\p{L}`, `\p{Lu}`, `\pL`, `\P{..}` and scripts (`\p{Greek}`), inside classes too. The rows `case-insensitive-flag` and `property-letter-flag` of the benchmark are counted rows now (and `case-insensitive-words`, `unicode-word-flag`, `multiline-flag`, `named-group` are new).
- A group that took no part and a group that matched the empty text both read `""` (documented); the API cannot tell them apart.
- Invalid UTF-8 never reaches the engine: a `Str` is valid by construction, `Bytes.text()` is `none` for bytes that are not, and `fs.read_text` is an error for such a file (`limits.py` checks it).
- Empty matches are as in Python 3.7 and later: `a*` on `baaac` matches empty at 0, `aaa` at 1, empty at 4 (adjacent to the previous match) and empty at 5.
- Leftmost-first, not leftmost-longest: `a|ab` on `ab` is `a`; `(a|ab)(c|bcd)(d*)` on `abcd` is `a`, `bcd`, empty. Lazy and greedy quantifiers, nested groups, alternation order, anchors at the text only, a class with a multi-byte range, a multi-byte character as one `.`: all agree (tricky cases of `fuzz.py`).

## Resource safety (`limits.py`, 33 cases, Windows and Linux with a 2 GiB address-space cap)

The budget used by the test: a compile and a first match on a 4-byte text in at most 30 seconds and 1 GiB. Every case answers well inside it (the slowest, 100,000 classes `[ab]`, compiles in 0.2 s and 85 MiB). The limits that do the work: 100,000 ops (`the pattern is too large`: `(?:a{1000}){1000}`, 100,000 alternatives, a 1 MB literal, 100,000 groups), 200 nested groups and 600 nested quantifiers (`the pattern is nested too deeply`: 10,000 nested groups, `a` followed by 10,000 `*`), a count of at most 1000. Nothing hangs, crashes or grows memory past 100 MiB; a list of 10,000 keywords compiles in 21 to 40 ms and matches.

## Speed and memory the baseline shows

`bench/regex/baseline.json` (Windows, 24 logical CPUs, taken while other work kept the machine at full load, so an idle machine is faster: retake it with `bench.py --full --update-baseline` before judging a change by it). Minimum of three runs, matching only, MB/s on a 1 MB haystack unless noted:

| row | MB/s | peak MiB |
|---|---|---|
| `(?:ab?){300}c` on 1 MB of `a` (`counted-nested`) | 0.3 | 4.6 |
| `(x+x+)+y`, `a*a*a*a*b`, `(a+)+$` (catastrophic: linear, 10 times the text costs 9 to 12 times the time) | 1.2 to 2.0 | 4.4 |
| `[01]*1[01]{12}` | 2.1 | 4.4 |
| `\b\w+\b`, `[a-z]+ing`, `[a-z]+`, `\w+`, `\w` (a Pike VM that makes a thread a step) | 2.4 to 3.5 | 4.4 |
| `.` over 1 MB of CJK text | 14.8 | 4.4 |
| `[a-q][^u-z]{13}x` | 25 (1 MB), 47 (50 MB) | 4.4 (51 on 50 MB) |
| the nine regex-redux patterns | 53 to 75 | 4.4 |
| a literal, an alternation of literals, a digit class with no match | 340 to 1,300 | 4.4 |
| `find_all` of `\w` (1,000,000 matches) | 3.3 | 167 |
| `replace` of every word | 2.1 | 112 |
| `find_all` of words (about 200,000 matches) | 3.7 | 54 |

A 50 MB haystack costs its own size in memory and about 1 MiB more, whichever pattern. A `Match` costs about 160 bytes with its text and its list of spans. These are the numbers a change to the engine's memory (9.793) or speed (9.802) is judged by.

Since 9.802 the loop rows run at 69 to 85 MB/s (a lazy DFA on bytes), the nine regex-redux patterns at 640 to 680 MB/s and `replace` of every word peaks at 7.7 MiB; the table above is the engine before that change (`docs/performance.md` has both).
