You write one Python program for the task below. You work in the current directory, which holds only what this message describes.

Rules (they are part of the measurement):
- Work only in the current directory. Do not read, list, search or open any other directory or file (not the parent directories, not the project this setup was copied from, not other tasks or answers). Do not use the web.
- Write ONE source file, `{{ANSWER}}`, in the current directory. The program takes its input as command-line arguments (and standard input when the task says so) and prints its result to standard output.
- Your only way to run anything is the check command `{{CHECK}}`. It compiles `{{ANSWER}}`, runs it on hidden test cases and prints a short message. Do not run Python or any other tool on your program yourself.
- You may call the check command at most {{MAX_CHECKS}} times. The first call is your first-try score. If it fails, read the message, fix `{{ANSWER}}` and call it again (up to {{MAX_REPAIRS}} repairs). Stop at the first `PASS`, or after the last call. Edit `{{ANSWER}}` in place: the file as the last check saw it is your answer.
- When you stop, reply with the single word `DONE`.

Language: Python 3.12, standard library only. The check byte-compiles the file with `py_compile` and runs `python answer.py ARGS`.

Task:

{{TASK}}
