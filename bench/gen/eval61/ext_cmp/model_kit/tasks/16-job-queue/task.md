# Task 16: Priority Job Scheduler with Retries (Multi-Module)

Structure your solution into two modules in separate files according to the language's convention:
- `scheduler`: tracks job states, priorities, retries, and dependency cancellation.
- `main`: parses commands from standard input, calls `scheduler`, and writes output.

Job states: `QUEUED`, `RUNNING`, `DONE`, `DEAD`, `CANCELLED`.
Commands (one per non-empty line):
- `SUBMIT <id> <priority> <max_retries> <dep>`: register a new job with integer `priority` (higher runs first), non-negative `max_retries`, and optional dependency `<dep>` (`-` means none). Initial state is `QUEUED` (unless `<dep>` is already `DEAD` or `CANCELLED`, in which case initial state is immediately `CANCELLED`). Prints nothing.
- `NEXT`: pick the highest-priority `QUEUED` job whose dependency is either `-` or `DONE` (break ties by lexicographically smallest `<id>`). Transition it to `RUNNING` and print `<id>`. If no job is runnable, print `IDLE`.
- `COMPLETE <id>`: if `<id>` is `RUNNING`, mark it `DONE` and print `OK`; else (also for an unknown id) print `ERR:STATE`.
- `FAIL <id>`: if `<id>` is not `RUNNING`, print `ERR:STATE`. Otherwise increment its failure count:
  - If failure count <= `max_retries`: transition back to `QUEUED` and print `RETRY`.
  - Else: transition to `DEAD`, transitively mark all `QUEUED` jobs that depend (directly or indirectly) on it as `CANCELLED`, and print `DEAD`.
- `STATUS <id>`: print the job's current state, or `UNKNOWN`.

Each `SUBMIT` uses a new id. `<dep>` may name a job that is submitted later, or never. Until that job is submitted, the dependent job stays `QUEUED` and cannot run; afterwards the rules above apply. The input never submits a job that becomes `CANCELLED` at once while an earlier job already names it as its dependency.
