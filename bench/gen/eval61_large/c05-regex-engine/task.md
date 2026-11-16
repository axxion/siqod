# Regex grep

Write a small regular-expression engine and a grep around it. No regex library in any language; standard library otherwise.

`PROGRAM [-o] FILE PATTERN...` searches the lines of FILE (UTF-8; `\n` or `\r\n` ends; a missing final newline is fine; a final empty piece after the last `\n` is not a line). For each PATTERN, in order, print `== PATTERN`, then:
- without `-o`: `LINENO:line` (1-based) for every line the pattern matches anywhere;
- with `-o`: `LINENO:match` for each non-empty match in each line, in order. Search from position 0; after a non-empty match ending at e continue the search from e; after an empty match at s continue from s+1 (empty matches are not printed). `^` and `$` always mean the real line start and end.
- an invalid pattern prints `error: invalid pattern: MESSAGE` under its header and the rest go on.

Syntax (characters are Unicode code points): literals; `.` any character; `[abc]` `[a-z0-9]` `[^...]` (a `]` first, and a `-` first or last, are literal; inside a class `\d \w \s` expand, any other `\c` is the literal `c`); `^` `$`; `|`; groups `( )` (no capture); `*` `+` `?` greedy, with a trailing `?` lazy (`*?` `+?` `??`); outside a class `\d \w \s` and their negations `\D \W \S` (ASCII: digits, `[A-Za-z0-9_]`, space and `\t\n\v\f\r`), and `\c` for any other `c` is the literal `c`. Empty alternatives and empty groups are fine (`a|`, `()`).

Matching is Perl-style: the leftmost start wins; from there the first successful path when trying alternatives left to right and greedy/lazy choices in order. Matching must take time about line length × pattern size: `(x+x+)+y` against 30 `x` must not hang, and `(a*)*b` must terminate. Patterns whose repeated group can match the empty string are only tested where all sensible engines agree.

Errors: `unmatched '('`, `unmatched ')'`, `nothing to repeat` (a quantifier with nothing before it in its sequence, after `^`/`$`, or after another quantifier other than the lazy `?`), `unterminated class`, `bad range` (`[z-a]`), `trailing backslash`.
