# diff_patch

A line diff with Myers' shortest edit script, a unified-format writer (`---/+++/@@` with configurable context), and a patch applier that checks every context and removed line.
Text tracks whether it ends with a newline: the writer emits `\ No newline at end of file` and the applier reproduces it, including a newline-only change.
Run `siq run -- diff A B [OUT]` or `siq run -- patch PATCH A [OUT]`; without `OUT` the result goes to standard output (on Windows `io.write` turns `\n` into CRLF, so `OUT` is the byte-exact path).
Tests cover hand-worked diffs, identical files, insert/delete at the ends, empty files, merged hunks, a wrong context, an out-of-order hunk, files without a final newline, a newline-only change, the property `apply(diff(a,b),a) == b` with newline flags, seeded edits, and a fuzz block for the applier (278 edges, no crash).
