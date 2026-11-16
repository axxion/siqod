# Repair: calculator pipeline

The program below is meant to evaluate arithmetic expressions. It is given a file path as its only argument; for every line of the file, other than blank lines and lines starting with `#` (lines are trimmed first), it prints one line: the value, or `error: MESSAGE`.

Language: integers only; operators `+ - * / % ^`, unary `-`, parentheses, spaces and tabs ignored.

- `+ -` bind loosest and are left associative; then `* / %` (left associative); then unary `-`; `^` binds tightest to its left operand, is right associative, and its right operand may carry unary minus: `2^3^2` is 512, `-2^2` is -4.
- `/` and `%` truncate toward zero (`-7/2` is -3, `-7%3` is -1).
- Errors: `division by zero` (for `/` and `%`), `negative exponent`, `bad character 'C' at N`, `unexpected 'T' at N` (the token text and its 1-based column), `unexpected end of input`. An unreadable file prints `error: cannot read PATH`.

Files (one module each): `lexer`, `parser`, `eval`, `main`; the program is started with the path.

Symptom: the program works for simple expressions, but some results are wrong. Some chains of additions and subtractions give the wrong value, stacked minus signs are rejected, and one input makes the program stop with a crash instead of printing a line.

Fix the program so that it passes all the tests; the failing test output is given. Change as little as needed.
