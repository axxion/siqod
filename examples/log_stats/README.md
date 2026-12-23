# log_stats

Counts the `ERROR`, `WARN` and `INFO` lines of a log file of any size and writes a CSV. It streams the file through a buffered reader in batches and counts each batch in parallel with `par_map`.

    siq test
    siq run -- sample.txt counts.csv

A level is counted when it starts the line (spaces before it are allowed, case is ignored) and a space, a colon or the end of the line follows. Other lines count as `OTHER`.
