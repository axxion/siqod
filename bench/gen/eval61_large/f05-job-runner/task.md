# Repair: job runner

The program runs a file of jobs on a pool of workers and prints the results. Started as `PROGRAM JOBS WORKERS` (a file path and a worker count; a count that is not a positive integer means 1). Use the language's threads, tasks or async facilities; jobs of different workers must overlap in time, and no more than WORKERS jobs may run at once.

Job file: one job per line, `ID KIND ARGS...`, whitespace separated, ID an integer. Blank lines, lines starting with `#`, and lines whose ID is not an integer are ignored.

| Kind | Result |
|---|---|
| `sleep MS` | waits MS milliseconds, `slept MS` |
| `sum N` | the sum of 1..N |
| `fib N` | the Nth Fibonacci number (fib 0 is 0), for 0 <= N <= 90 |
| `upper WORDS...` | the words joined by single spaces, upper-cased |
| `fail WORDS...` | fails with the words as message |
| other | fails with `unknown job kind KIND` |

A kind that takes a number and gets anything else (none, two, text, out of range) fails with `bad argument`.

Output: a line `ID ok RESULT` or `ID error MESSAGE` per job, ordered by ID (numerically), then `done: A ok, B failed`. An unreadable file prints `error: cannot read PATH`.

Files (modules): `jobs` (parsing and running one job), `pool` (running a list on workers), `main`.

Symptom: with some worker counts jobs are missing from the output, with others every job is there but the lines are not in the order promised, and the sums come out too small.

Fix the program so that it passes all the tests; the failing test output is given. Change as little as needed.
