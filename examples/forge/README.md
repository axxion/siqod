# forge

A small incremental build tool. A project file lists targets with their inputs, output and command; forge orders them into stages, runs the stages on a pool of workers and rebuilds only what changed (SHA-256 over the recipe, the input bytes, the results of the prerequisites and the output).

The demo project `Forgefile` concatenates text files with the helper in `tools/concat.sq`. `Forgefile` runs the helper by the name `concat.exe` on every system:

    siq build tools/concat.sq -o concat.exe
    siq test
    siq run -- --plan                 # the stages
    siq run -- -j 2 bundle            # 3 built, 0 current
    siq run -- -j 2 bundle            # 0 built, 3 current
    siq run -- -f timeout.forge       # fails: the command is stopped after 50 ms
    siq run -- --help

`--list`, `--plan`, `--dot` and `--explain` run nothing. `--force` rebuilds everything.

## Project files

A `target NAME` line starts a target. Its lines are `run PROGRAM`, `output PATH`, any number of `input PATH` and `arg VALUE`, and optionally `needs NAME...` and `timeout MILLISECONDS` (1 to 3600000, default 30000). The value is the rest of the line, trimmed: no quoting and no shell expansion. Lines starting with `#` are comments. Paths are relative, with forward slashes. A target that reads the output of another must name it in `needs`.

Run only project files you trust: the commands are ordinary processes with your permissions. A command must write its declared output when it succeeds, else an old file is taken for its result. Declare every file a command reads. Changes of the environment are not noticed (use `--force`), and only one forge may write a directory at a time.

The tests cover parsing, ordering, the cache and the options. Running processes needs a real program (`siq test` cannot start one), so the scheduler and the worker are tried with the demo above.
