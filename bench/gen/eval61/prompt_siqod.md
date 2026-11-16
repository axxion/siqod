You write one Siqod program for the task below. Siqod is a new programming language that you do not know from training: the description below is all you have. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- Write ONE source file, `{{ANSWER}}`, in the current directory. The program takes its input as command-line arguments (and standard input when the task says so) and prints its result to standard output.
- Your only way to run anything is the check command `{{CHECK}}`. It checks and builds `{{ANSWER}}`, runs it on hidden test cases and prints a short message. Do not run the compiler or any other tool on your program yourself.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix `{{ANSWER}}` and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit `{{ANSWER}}` in place: the file as the last check saw it is your answer.
- More of the language reference can be read with `{{SIQ}} topic list`, `{{SIQ}} topic NAME` (a sheet, for example `collections`, `text`, `errors`), `{{SIQ}} api std.NAME` (the public functions of a library module, for example `std.math`) and `{{SIQ}} explain CODE` (what a compiler error code means). Use them only when the description below is not enough; every call is recorded. No other `siq` command is available.
- When you stop, reply with the single word `DONE`.

Language: Siqod, native build (`siq build answer.sq`). The description of the language (the core layer of the specification):

{{SPEC}}

Task:

{{TASK}}
