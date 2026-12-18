# JSON path query

`PROGRAM FILE QUERY... [--pretty]` parses the JSON file and prints one result per QUERY (one line each, or an indented block with `--pretty`). Write the JSON parser yourself: no JSON library in any language. Standard library otherwise. Output is UTF-8.

Parsing: standard JSON (RFC 8259): whitespace is space, tab, `\n`, `\r`. Objects keep member order; duplicate keys are kept. Numbers keep their source text. A bad file prints only `error: byte OFFSET: MESSAGE` (0-based byte offset) and ends:
- `unexpected end of input` / `unexpected 'c'` (at the offending byte; a value, key, `:`, `,` or closer was expected)
- `trailing data` (after the top value)
- `invalid literal` (at the `t`/`f`/`n` of a misspelled `true`/`false`/`null`)
- `invalid number` (at its first byte: `-`, `1.`, `1e`, `1e+`; leading zeros stop the number, so `01` is trailing data)
- `unterminated string` (at the opening quote), `control character in string` (the byte < 0x20), `invalid escape` (at the backslash: unknown escape, bad `\u` hex, a lone or unpaired surrogate; pairs `😀` combine)

Query: `.` is the whole value; otherwise steps `.name` (letters, digits, `_`, `-`), `[N]` (digits) in any order, e.g. `.a.b[2].c`, `[0]`, and `.#` last, the number of members/elements of an object/array. `.name` finds the first member with that key. Failures: `error: no value at PREFIX` (the query up to and including the failing step), `error: bad query` (anything else). Errors go on the result line of that query; the other queries still run.

Output: compact has no spaces (`{"a":[1,2]}`); `--pretty` indents by 2 spaces, `"key": value`, one member or element per line, `[]` and `{}` for empty ones, no trailing newline issues. Strings print with `\"` `\\` `\b` `\f` `\n` `\r` `\t` escaped, other bytes below 0x20 as `\u00xx` (lowercase hex), everything else (including `/` and non-ASCII) as is.
