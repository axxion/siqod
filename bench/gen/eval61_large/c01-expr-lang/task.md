# Calculator language

`PROGRAM SCRIPT_PATH` interprets a line-based script and prints to standard output. Standard library only.

One statement per line; blank lines skipped; `#` starts a comment to end of line.
- `let NAME = EXPR`: stores a value (re-`let` replaces); prints nothing.
- `def NAME(P1, P2) = EXPR`: defines a function (0+ parameters; the body sees its parameters, then the variables as they are at call time); prints nothing. Builtins `min(a,b)`, `max(a,b)`, `abs(x)`, `sqrt(x)` cannot be redefined: `'min' is a builtin` (column of the name).
- otherwise an expression; its value is printed.

Expressions: integers `42`, floats `3.5`, names, calls, parentheses, unary `-`, binary operators loosest to tightest: `+ -` (left), `* / %` (left), unary `-`, `**` (right; its right operand may be a unary minus), so `-2 ** 2` is `-4`.

Values are 64-bit integers or floats; an operation with a float gives a float. Integer `/` truncates toward zero; `%` takes integers only, sign of the left operand. `**` needs an integer exponent; a negative one gives a float. `min`/`max` return the winning argument unchanged, `abs` keeps the type, `sqrt` gives a float.

Printing a float: round `|x|*1000000` half up to an integer, print integer part, `.`, six fraction digits with trailing zeros removed (at least one digit left): `2.0`, `0.333333`; `-` only if the rounded value is nonzero.

Errors print `error: LINE:COL MESSAGE` (1-based; COL counts characters; the operator for arithmetic, the name for names and calls) and the run goes on. Messages: `unexpected character 'c'`, `unexpected 'TOKEN'`, `unexpected end of line` (column just past the line), `undefined name 'x'`, `undefined function 'f'`, `function 'f' expects N arguments, got M`, `division by zero` (also `0 ** -1`), `'%' needs integers`, `exponent must be an integer`, `sqrt of a negative number`. An error in a function body is reported at its position in the `def` line: the line number is the `def`'s, not that of the call (`def f(a) = a + b` on line 1, `f(1)` on line 2, `b` undefined: `error: 1:16 undefined name 'b'`).
