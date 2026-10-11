# The compiler in Siqod

The long-term plan is a compiler written in Siqod. Each part is first checked against the Rust one:
on every source file of the repository, and on broken copies of them, the two must agree exactly.

| Part | Status |
|---|---|
| `lexer.sq` | Done. Prints what `siq lex` prints for the Rust lexer; `compiler/tests/selfhost.rs` compares them. |
| parser | Next: the same syntax tree as `compiler/src/parser.rs`. |
| formatter | After the parser. |
| resolver, type checker, SIR lowering, code generation | Later, in that order. |

Run it: `siq run selfhost/lexer.sq -- FILE`.
