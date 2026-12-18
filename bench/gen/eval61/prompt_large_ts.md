You write one TypeScript program for the task below. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- The program is a DIRECTORY of files: `{{ANSWER}}/` in the current directory. The entry point is `main.ts`; every other module is a file `NAME.ts` next to it, imported WITH its extension: `import { f } from "./NAME.ts"` (ES module syntax).
- It is run from inside that directory as `node main.ts ARGS` (Node 24 strips the types; no build step, no npm packages; Node's built-in modules as `node:fs`, `node:http`, ...).
- Your only way to run anything is the check command `{{CHECK}}`. It type-checks every `.ts` file with `tsc --strict --erasableSyntaxOnly` (so no enums, namespaces or constructor parameter properties; `@types/node` is available), runs the hidden tests on it and prints a short message (the compiler's message, or the failing tests with what was expected and what the program printed). Do not run the compiler, the interpreter or the program yourself.
- Write every file with your file-writing tool, not with a shell heredoc, `echo` or a redirection: a shell can change backslashes and quotes in the text.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix the files and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit the files in place: the directory as the last check saw it is your answer.
- When you stop, reply with the single word `DONE`.

Language: TypeScript 5.9, Node 24, strict type check before the tests; Node's standard library only.
In the task text, `PROGRAM` stands for the command that starts your program: `{{PROGRAM}}`. Limits of a check: {{LIMITS}}.

{{REPAIR}}Task:

{{TASK}}
