# Stack machine assembler and VM

`PROGRAM FILE` assembles a text program and runs it, printing to standard output. Standard library only. A trailing newline after the whole output is not significant.

Source: one instruction per line; `#` starts a comment; blank lines are skipped; a line holding one token that ends with `:` defines a label for the next instruction (it may point at the end of the program). Operands are separated by whitespace.

Values are signed 64-bit integers; `add sub mul neg` wrap around; `div` truncates toward zero and `mod` has the sign of its left operand (with `-9223372036854775808 / -1` wrapping and `mod -1` giving 0).

| Instruction | Effect |
|---|---|
| `push N` (decimal, optional `-`, must fit 64 bits) | push N |
| `pop` `dup` `swap` `over` | drop the top; duplicate it; swap the top two; push a copy of the second |
| `add sub mul div mod` | pop b, pop a, push a OP b |
| `eq lt gt` | pop b, pop a, push 1 or 0 for a==b, a<b, a>b |
| `neg` `not` | negate; push 1 if the top was 0, else 0 |
| `jmp L` `jz L` `jnz L` | jump; jump if the popped value is zero / nonzero |
| `call L` `ret` | push the return address on a separate stack and jump; return (at most 1000 nested calls) |
| `load N` `store N` | push / pop one of 16 memory slots 0..15 (initially 0) |
| `print` `printc` | pop and print as a decimal line; pop and print as one Unicode character, no newline |
| `halt` | stop |

Ending the program also stops it. At most 100000 instructions are executed.

Errors print `error: MESSAGE`. Assembly errors (nothing runs): the first bad line in file order, `line N: unknown instruction 'x'` (mnemonics are lowercase), `line N: missing operand`, `line N: too many operands`, `line N: bad operand 'x'`, `line N: duplicate label 'x'`; only if there is none, the first jump to an unknown label: `line N: undefined label 'x'`. Runtime errors come after the output so far (on a line of its own): `pc P (line N): MESSAGE`, P the instruction index counted from 0 (labels do not count; in `push 1`, `print`, `div` the `div` is pc 2), N its source line, MESSAGE one of `stack underflow` (checked before anything else, `store`'s operand included), `division by zero`, `bad slot`, `return stack empty`, `call stack overflow`, `bad character`, `step limit exceeded` (about to run the 100001st instruction).
