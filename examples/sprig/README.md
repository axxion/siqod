# sprig

An interpreter for a tiny scripting language: a lexer, a parser that compiles to instructions for a stack machine, and a REPL. Values and instructions are enums, so a `match` that misses a case does not compile.

    siq test                     # table-driven tests, properties and the fuzz block
    siq fuzz --runs 500          # random source text into the compiler
    siq run -- demo.sp           # prints "factorial = 720"
    siq run -- demo.sp --dump    # the instructions
    siq run                      # REPL, one submission per line

In the REPL `:vars` lists variables, `:reset` clears them and `:quit` leaves. A submission that fails changes no variable and prints nothing.

## The language

A bare expression prints its value. `let` defines a variable and `set` gives it a new value of the same type. `while` and `if`/`else` take boolean conditions, blocks share the variables, `#` starts a comment and double quoted text has no escapes. Operators from the loosest: `or`, `and`, equality, comparison, `+ -`, `* / %`, unary `-` and `not`; both sides of `and` and `or` are evaluated. The functions `str kind abs int upper lower trim reverse len` take one argument.

Integers lie between -10^9 and 10^9. A submission may have 4096 tokens, nesting depth 48, 50000 executed instructions, 256 variables, 8192 characters per text and 65536 characters of output.
