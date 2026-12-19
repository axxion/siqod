# Topic: regex

`std.regex` (no `use` needed) matches a pattern in time linear in the text: no back-references and no look-around (both are refused with a message). A pattern is a plain string: write each backslash twice (`"\\d"`) and a count with an escaped brace (`"\\d\{4}"`: an unescaped `{4}` is E0006). Offsets are bytes.

```siqod run
let re = regex.compile("(?P<y>\\d\{4})-(?P<m>\\d\{2})").unwrap()
let m = re.find("on 2024-05-17").unwrap()
print("{m.start} {m.end} {m.named("y")} {m.group(2)}")
print(regex.compile("(?i)caf\\p\{L}").unwrap().replace("CAFÉ café", "<$0>"))
for w in regex.compile("\\w+").unwrap().find_iter("a bc d") {
    print(w.text)
}
```

```output
3 10 2024 05
<CAFÉ> <café>
a
bc
d
```

```
regex.compile(p)->Res[Regex,Str]  (the error says what and where)
Regex: matches(t) find(t)->Opt[Match] find_iter(t) (one match at a time) find_all(t) count(t) replace(t, with) split(t)
       groups  names()  group_index(name)  with_cache_limit(bytes)  with_dfa_from(bytes)
Match: start end text group(i) (0 is all; "" for a group that took no part) named(name)
```

- **Syntax.** Literals, `.`, classes `[a-z_]` `[^0-9]` (`]` first is a literal) and `[[:alpha:]]` (alpha digit alnum upper lower space blank punct word xdigit cntrl graph print ascii; ASCII; `[:^x:]` is refused), `\d \w \s \D \W \S` (not `\D \W \S` inside `[]`), `\b \B`, `^ $`, `\A \z` (the ends of the text), groups `(..)` `(?:..)` `(?P<name>..)` `(?<name>..)`, `|`, quantifiers `* + ? {n} {n,} {n,m} {,m}` (counts up to 1000), lazy with a `?`. A quantifier right after a quantifier (`a*+` possessive, `a**`, `a{2}{2}`) is an error: write `(?:a*)+`. Escapes `\n \t \r \f \v \0 \xHH`; any other escaped letter or digit is an error (`\Z`, `\1`, `\Q` are not there).
- **The first match wins** as in Perl (leftmost-first, not longest): `a|ab` on `ab` is `a`. An empty match moves the search on one character. A loop whose body can be empty ends at the first iteration that matched the empty text once its least count is made, and the group keeps that empty iteration (Perl; Python goes on after an empty iteration that makes the least count itself).
- **Flags.** `(?i)` ignore case (the simple upper and lower mappings of Unicode, `k` also matches the Kelvin sign), `(?m)` `^` and `$` at every line, `(?s)` the dot takes a line feed, `(?u)` Unicode meaning of `\d \w \s \b`. `(?-i)` turns one off; `(?im)` sets two; `(?i:..)` scopes; a flag set inside a group ends with it. `\A` and `\z` are the text ends in every mode. Without `(?m)`, `^` and `$` are the ends of the text, never of a line.
- **ASCII or Unicode.** `\d \w \s \b` and the POSIX classes are ASCII until `(?u)`: `\w+` on `café` is `caf`. With `(?u)` `\d` is Nd, `\w` is letters, marks, Nd, Nl and Pc (`_`), `\s` is White_Space, `\b` the edge of such a word. `.` and classes always take whole characters (a character is one unit, not its bytes).
- **Properties.** `\p{L}` `\pL` `\p{Lu}` `\p{Nd}` (a general category: one letter for the group, two for one category), `\p{Greek}` `\p{Han}` `\p{Script=Latin}` (a script), `\P{..}` the complement, also inside `[]`; under `(?i)` the set is closed over case first and `\P` complements the closed set (`(?i)\P{Lu}` is no letter at all that has an upper case form). The classes of one pattern may hold two million ranges together, more is `the pattern is too large`. The tables are those of `std.unicode` (about 50 KB in a program); the compiler leaves them out when every pattern the program compiles is a string literal with no `\p`, no flag group and no interpolation (`regex.compile("[a-z]+")`): a pattern that is a name or a sum carries them.
- **Named groups.** `m.named("y")`, `re.names()`, `re.group_index("y")`; in `replace` the template has `$0` to `$9`, `$\{name}` and `$$`. A name is letters, digits and `_` and is used once.
- **Speed.** A search of a long text (96 bytes, 16,384 for a pattern with no loop) runs a lazy DFA over bytes: it finds where a match ends, a DFA over the reversed pattern finds where it begins, and the groups come from the slower matcher on that span alone. `[a-z]+` runs at about 110 MB/s, a literal prefix at GB/s, the nine regex-redux patterns at 620 MB/s. The DFA's cache is 2 MiB per `Regex` (`with_cache_limit(bytes)`, 1 MiB at least; it is emptied when full); a pattern whose states cost more than they pay (`[01]*1[01]\{12}`) is left to the slower matcher, which is still linear. `with_dfa_from(0)` forces the DFA (tests). The interpreter and `wasm` without the DFA use the slower matcher.
- **Lines.** A short text (a line of a log) is searched with no DFA at first: a pattern with loops, none of whose loops can match the empty text (`[^ ]+`, `[0-9]*`, `(?:ab)+`), is backtracked in the order of priority with a table of the states already left (never more than the splits of the pattern times the bytes of the text; a run of one class is one step), which keeps the groups of the first match and takes 0.1 to 1 microsecond a line for the patterns of a log; a pattern that has searched 64 short texts (32 bytes and more) then lets the DFA find the span first, so that a line that does not match costs about 0.1 microsecond. Measured on a 50 MB log (`bench/logscan`: three patterns, top ten addresses, percentiles), 29 s before and 1.4 s after, 5.8 times a hand-written Rust parser. Compile each pattern once, outside the loop; `find` with groups on each line is the cost to count, not the read or the map.
- **Memory.** `find_iter` holds one match at a time (a million matches peak at the size of the text); `find_all` is a list of `Match` records (about 120 bytes each); `count`, `replace` and `split` build no list of matches. One `Regex` serves any number of tasks (a call that finds the DFA taken makes its own).
- **Limits.** A pattern of more than 100,000 ops, 200 nested groups or 600 nested quantifiers is an error, not a hang; `siq topic text` lists the other text modules.
