You write one Rust program for the task below. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- The program is a DIRECTORY of files: `{{ANSWER}}/` in the current directory. The crate root is `main.rs`; every other module is a file `NAME.rs` next to it, declared in `main.rs` with `mod NAME;` (use `pub` for what other modules use). There is no cargo: one directory, no `Cargo.toml`, no external crates, no subdirectories of modules.
- It is built with `rustc -O --edition 2021 main.rs` in that directory and the executable is run as `./prog ARGS`.
- Your only way to run anything is the check command `{{CHECK}}`. It builds it with `rustc -O --edition 2021 main.rs`, runs the hidden tests on it and prints a short message (the compiler's message, or the failing tests with what was expected and what the program printed). Do not run the compiler, the interpreter or the program yourself.
- Write every file with your file-writing tool, not with a shell heredoc, `echo` or a redirection: a shell can change backslashes and quotes in the text.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix the files and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit the files in place: the directory as the last check saw it is your answer.
- When you stop, reply with the single word `DONE`.

Language: Rust (stable, edition 2021), standard library only. A program may be one file `main.rs` or several; a module split costs nothing extra in the check.
In the task text, `PROGRAM` stands for the command that starts your program: `{{PROGRAM}}`. Limits of a check: {{LIMITS}}.

{{REPAIR}}Task:

{{TASK}}
