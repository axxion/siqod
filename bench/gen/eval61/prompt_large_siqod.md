You write one Siqod program for the task below. Siqod is a new programming language that you do not know from training: the description below is all you have. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- The program is a DIRECTORY of files: `{{ANSWER}}/` in the current directory. It is a package: the entry point is `src/main.sq` (with `fn main()`), every other module is a file `src/NAME.sq`, imported with `use pkg.NAME` and used as `NAME.f()`; only `pub` items are visible to other modules. `siq.toml` (the manifest, all effects allowed) is provided by the harness: do not write it.
- It is built natively with `siq build` in that directory (a compile error is the message of `siq check --brief`) and the executable is run as `./prog ARGS`. Siqod has no standard input; the tasks give files and ports as arguments.
- Your only way to run anything is the check command `{{CHECK}}`. It checks it with `siq check --brief` and builds it with `siq build`, runs the hidden tests on it and prints a short message (the compiler's message, or the failing tests with what was expected and what the program printed). Do not run the compiler, the interpreter or the program yourself.
- Write every file with your file-writing tool, not with a shell heredoc, `echo` or a redirection: a shell can change backslashes and quotes in the text.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix the files and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit the files in place: the directory as the last check saw it is your answer.
- More of the language reference can be read with `{{SIQ}} topic list`, `{{SIQ}} topic NAME` (a sheet, for example `packages`, `collections`, `text`, `errors`, `net`, `tasks`), `{{SIQ}} api std.NAME` (the public functions of a library module, for example `std.math`, `std.json`, `std.http`, `std.fs`) and `{{SIQ}} explain CODE` (what a compiler error code means). Use them only when the description below is not enough; every call is recorded. No other `siq` command is available.
- When you stop, reply with the single word `DONE`.

Language: Siqod, native build. The description of the language (the core layer of the specification):
{{SPEC}}

In the task text, `PROGRAM` stands for the command that starts your program: `{{PROGRAM}}`. Limits of a check: {{LIMITS}}.

{{REPAIR}}Task:

{{TASK}}
