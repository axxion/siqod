You write one Python program for the task below. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- The program is a DIRECTORY of files: `{{ANSWER}}/` in the current directory. The entry point is `main.py`; every other module is a file `NAME.py` next to it, imported with `import NAME` or `from NAME import ...`.
- It is run from inside that directory as `python main.py ARGS` (Python 3.12, standard library only).
- Your only way to run anything is the check command `{{CHECK}}`. It byte-compiles every `.py` file, runs the hidden tests on it and prints a short message (the compiler's message, or the failing tests with what was expected and what the program printed). Do not run the compiler, the interpreter or the program yourself.
- Write every file with your file-writing tool, not with a shell heredoc, `echo` or a redirection: a shell can change backslashes and quotes in the text.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix the files and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit the files in place: the directory as the last check saw it is your answer.
- When you stop, reply with the single word `DONE`.

Language: Python 3.12, standard library only. A syntax error is the only thing the check finds before the tests run; an import or name error shows as a failing test with the traceback.
In the task text, `PROGRAM` stands for the command that starts your program: `{{PROGRAM}}`. Limits of a check: {{LIMITS}}.

{{REPAIR}}Task:

{{TASK}}
