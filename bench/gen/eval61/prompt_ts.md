You write one TypeScript program for the task below. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- Write ONE source file, `{{ANSWER}}`, in the current directory. The program takes its input as command-line arguments (and standard input when the task says so) and prints its result to standard output.
- Your only way to run anything is the check command `{{CHECK}}`. It compiles `{{ANSWER}}`, runs it on hidden test cases and prints a short message. Do not run node, tsc or any other tool on your program yourself.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix `{{ANSWER}}` and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit `{{ANSWER}}` in place: the file as the last check saw it is your answer.
- When you stop, reply with the single word `DONE`.

Language: TypeScript 5.9 run by Node.js 24, one file. The check type-checks it with `tsc --strict --erasableSyntaxOnly` (no enums, namespaces or parameter properties: Node only strips the types) and runs `node answer.ts ARGS`. Node's own modules (`node:fs`, ...) are available; there is no package manager and no other package.

Task:

{{TASK}}
