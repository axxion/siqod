# DAG job scheduler

Write a program that runs jobs with dependencies on a pool of concurrent workers.

Start: `PROGRAM JOBS_FILE WORKERS` (absolute path; `WORKERS` >= 1). Standard library only.

Each non-blank line of the file is `ID COST DEPS`: `ID` is a word without spaces, `COST` a number of milliseconds, `DEPS` is `-` or a comma-separated list of IDs without spaces (`a,b`). A repeated ID is ignored (the first line wins).

Running a job means waiting `COST` ms (a real wait that lets other jobs run). A job may start only when all its dependencies are finished and a worker is free; it should start as soon as that is true. At most `WORKERS` jobs run at once. The tests time the program (the critical path of the graph against the serial sum of costs, and the worker limit).

Before running anything, check the file:
- a dependency that is not a job: print `error: unknown dependency DEP for job ID` (first such job in file order, first such dependency in its list) and stop;
- jobs that can never start because of a cycle (including those depending on one): print `error: cycle: ` and their IDs sorted ascending, space-separated, and stop.

Otherwise, after all jobs are done, print the jobs ordered by level then ID (ascending, byte order), one `ID level=L` line each, where the level is 0 for a job without dependencies and else 1 + the highest level among its dependencies; then `jobs=N levels=M` (`M` is the highest level + 1; 0 with no jobs).

Files: one program (entry point `main`).
