# TOML-subset reader

`PROGRAM FILE` parses a config file and prints every value, flattened, one per line, sorted by full dotted key (byte order): `KEY = TYPE VALUE`. `PROGRAM FILE GET KEY...` prints one answer per KEY instead. Standard library only; no TOML library.

Syntax (a subset of TOML; CRLF line ends are fine):
- blank lines and `#` comments (to end of line, outside strings)
- `[a.b]` table header; keys are bare: letters, digits, `_`, `-`; spaces around the name inside the brackets are fine
- `key = value` and dotted `a.b = value` (relative to the current table), spaces/tabs around `=`
- values: `"basic"` strings with escapes `\"` `\\` `\n` `\t` `\r`; `'literal'` strings; integers (`-5`, `+7`, `1_000`: underscores only between digits, no leading zeros); floats (`3.14`, `1e3`, `6.02E+23`: fraction digits and exponent plain digits); `true`/`false`; arrays `[1, "a", [2]]`, nested, may span lines, hold comments and a trailing comma

Printing: `str "text"` where the text is written with `\` as `\\`, `"` as `\"`, a newline as `\n`, a TAB character as `\t` (two characters, never a raw tab) and a carriage return as `\r` (so `"a\tb"` in the file prints `str "a\tb"`), `int`/`float` as written without underscores and without a leading `+`, `bool true`, `array [1, "x", [2, 3]]` (elements as above, `, ` between, `[]` if empty). Tables themselves print nothing.

`GET KEY`: a value prints as its text alone (`"x"`, `8080`, `[1, 2]`); a table prints the lines of the keys below it (full keys); otherwise `error: no such key 'KEY'`.

The first error stops everything: print only `error: line N: MESSAGE` (N = line where the offending token starts; for an unterminated array the line of its `[`):
`invalid table header` (also anything but spaces, tabs or a comment after the `]`: `[t] extra`), `invalid key` (the text up to the first space, tab or `=` is not a bare or dotted key: `= 1`, `a"b = 1`), `expected '='` (a valid key not followed by `=`: `b 2`), `invalid value`, `trailing characters after value`, `unterminated string`, `invalid escape`, `expected ',' or ']'`, `unterminated array`, `duplicate key 'a.b'` (full key; also a key that names a table), `duplicate table 'a.b'` (a header given twice; `[a.b]` then `[a]` is fine), `'a' is not a table` (a header or dotted key goes through a value, or a header names one: `a = 1` then `[a]`).

After an `error:` line the program still ends with exit status 0 (the checker treats any other status as a crash).
