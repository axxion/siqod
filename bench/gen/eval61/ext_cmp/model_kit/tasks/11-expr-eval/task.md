# Task 11: Integer Expression Evaluator

Read commands from standard input, one per non-empty line:
- `LET <name> = <expr>`: evaluate `<expr>` and bind `<name>` to the resulting 64-bit integer. If evaluation fails, do not update `<name>` and print the error.
- `EVAL <expr>`: evaluate `<expr>` and print the integer result or the error.

Expression grammar (standard precedence):
- Parentheses `( <expr> )`
- Unary `-` and `+` (highest precedence, right-associative, e.g. `--3` is `3`)
- Multiplicative `*`, `/`, `%` (left-associative; `/` truncates toward zero and `a % b == a - (a / b) * b`)
- Additive `+`, `-` (left-associative)
- Atoms: non-negative integer literals or variable names (`[a-zA-Z_][a-zA-Z0-9_]*`).

Errors (evaluate left-to-right; report the first error encountered):
- `ERR:UNDEF` if a referenced variable is not defined
- `ERR:DIV0` if `/` or `%` has a zero divisor

An operator evaluates its left operand, then its right operand, and then applies itself (this is when `ERR:DIV0` is found).

`LET` prints nothing on success; it prints the error if evaluation fails.

Expressions are always well formed, and `LET` and `EVAL` are followed by a space. Every literal, value and intermediate result fits in a signed 64-bit integer.
