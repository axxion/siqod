# Parallel word count (map-reduce)

Write a program that counts words over several files with a pool of concurrent workers (map phase: one count per file, workers take files as they become free) and merges the counts (reduce phase).

Start: `PROGRAM WORKERS TOP_N FILE...` — `WORKERS` >= 1 workers (threads, tasks, goroutines or async), `TOP_N` >= 0, then any number of absolute file paths. Standard library only.

A word is a maximal run of ASCII letters and digits, lowercased (`Cat-cat!` is `cat`, `cat`). Count words over all files together.

Output on standard output, in this order:
1. For each unreadable file (missing, or any read error), in argument order: `error: cannot read PATH` (the path exactly as given). Such files are skipped.
2. The `TOP_N` most frequent words, one per line `WORD COUNT`, by count descending, ties broken alphabetically (byte order). Fewer lines if there are fewer distinct words; none if `TOP_N` is 0.
3. A last line `files=F words=W distinct=D`: readable files, total words, distinct words.

The output must be identical for any number of workers and any order in which files finish.

Files: one program (entry point `main`).
