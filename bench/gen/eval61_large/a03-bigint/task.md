# Big-number RPN calculator

Write a program that evaluates reverse-Polish expressions on integers of any size.

Run: `PROGRAM FILE` (the path of an input file). Standard library only. Implement the arithmetic yourself on digit lists: the language's own big-integer type or library must not do the arithmetic.

Structure: three modules, each in its own file by the language's convention: `bigint` (signed arbitrary-size integers: parse from and print to decimal text, add, subtract, multiply, negate, compare), `calc` (evaluates one line) and `main`.

Each line of the file is one expression: tokens separated by blanks (spaces or tabs), evaluated left to right on a stack. Blank lines and lines starting with `#` are skipped. For every other line print one line: the result in decimal (`-` sign for negatives, no `+`, no leading zeros, `0` for zero), or `error: MESSAGE`.

Tokens:
- integer literal: digits with an optional leading `-` (`-12`, `007` is `7`); `+5` and `1.5` are not literals
- binary, popping `b` then `a`, pushing `a OP b`: `+`, `-`, `*`, `max`, and `pow` (a to the power b)
- unary: `neg`, `abs`, `fact` (factorial)

Errors, first one found while scanning left to right wins:
- `stack underflow`: an operator finds too few values
- `unknown token X`: anything else
- `bad exponent`: `pow` with a negative exponent or one above 10000
- `bad factorial`: `fact` of a negative number or one above 2000

After the last token the stack must hold exactly one value: otherwise `error: empty expression` (none) or `error: leftover values` (several).

Inputs reach hundreds of digits (for example `1000 fact`); each test file finishes in well under 10 seconds.

If FILE cannot be read print `cannot read PATH`. Exit status is not checked.
