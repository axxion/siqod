# Worker pool

Write a program that runs a list of jobs with a fixed number of concurrent workers.

Start: `PROGRAM JOBS_FILE WORKERS` (`JOBS_FILE` is an absolute path, `WORKERS` an integer >= 1). Use only the standard library.

Each non-blank line of the file is `ID KIND ARG`, three words separated by spaces; `ID` and `ARG` are non-negative integers, IDs are unique but in no particular order.

| KIND | work | result text |
|---|---|---|
| `sleep` | wait `ARG` milliseconds (a real wait that lets other jobs run: not a busy loop) | `slept ARG` |
| `collatz` | number of steps of the Collatz sequence from `ARG` to 1 (`ARG` >= 1; 1 has 0 steps; even: halve, odd: 3n+1) | the number |
| `sumsq` | 1² + 2² + ... + ARG² (0 for ARG 0) | the number |
| anything else | nothing | `error: unknown kind KIND` |

At most `WORKERS` jobs run at the same time, and the jobs must really run concurrently (tasks, threads, goroutines or async): the tests time the program, e.g. 8 jobs of 200 ms must take far less with 4 workers than with 1, and no less than 0.8 s with 2 workers.

Output: after all jobs are done, one line `ID RESULT` per job on standard output, ordered by numeric `ID` ascending, whatever the order in which the jobs finished. An empty file prints nothing.

Files: one program (entry point `main`).
