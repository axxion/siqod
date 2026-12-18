You write one Go program for the task below. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- The program is a DIRECTORY of files: `{{ANSWER}}/` in the current directory. Every `.go` file is in this directory and in `package main`; the entry point is `func main` in `main.go`, other modules are files `NAME.go` next to it. `go.mod` (module `answer`, Go 1.22) is provided by the harness: do not write it. Subpackages in subdirectories (import path `answer/NAME`) are allowed but not needed.
- It is built with `go build` of that directory (Go 1.22, standard library only, no network) and the executable is run as `./prog ARGS`.
- Your only way to run anything is the check command `{{CHECK}}`. It builds it with `go build`, runs the hidden tests on it and prints a short message (the compiler's message, or the failing tests with what was expected and what the program printed). Do not run the compiler, the interpreter or the program yourself.
- Write every file with your file-writing tool, not with a shell heredoc, `echo` or a redirection: a shell can change backslashes and quotes in the text.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix the files and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit the files in place: the directory as the last check saw it is your answer.
- When you stop, reply with the single word `DONE`.

Language: Go 1.22, standard library only.
In the task text, `PROGRAM` stands for the command that starts your program: `{{PROGRAM}}`. Limits of a check: {{LIMITS}}.

{{REPAIR}}Task:

{{TASK}}
