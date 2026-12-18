# Package dependency planner

Write a program that reads a package manifest and answers questions about its dependency graph.

Run: `PROGRAM FILE COMMAND [PACKAGE]`. Standard library only.

Structure: three modules, each in its own file by the language's convention: `manifest` (parsing), `graph` (missing dependencies, cycle search, install order, reverse dependencies) and `main`.

File format: one package per line, `NAME: DEP DEP ...` (dependencies separated by blanks, possibly none; repeats count once). Names are made of `a-z`, `0-9`, `-`, `_`. Blank lines and lines starting with `#` are skipped but count in line numbers (first line is 1).

Commands print results one per line:

- `check`: `ok N packages`
- `install PKG`: every package PKG needs, itself last; dependencies before dependents; among packages ready at the same moment the alphabetically smallest comes first
- `rdeps PKG`: all packages that depend on PKG directly or indirectly, sorted (nothing printed if none)

Errors print one line and nothing else; the first that applies wins, in this order:

1. while reading, top to bottom: `error: line N: bad line` (no colon), `error: line N: bad name X` (name before the colon, or a dependency, is not valid), `error: line N: duplicate package X`
2. `error: missing package D needed by P`: first P in alphabetical order, then its first missing dependency D in alphabetical order
3. `error: unknown package X` (PKG not declared, for `install` and `rdeps`), `error: unknown command X`
4. `error: cycle: a -> b -> a`: for `check` search from every package in alphabetical order, for `install` only from PKG (`rdeps` ignores cycles). Depth-first, visiting each package's dependencies in alphabetical order; the first cycle found is printed from where the repeated package first appears on the current path, ending with it again.

If FILE cannot be read print `cannot read PATH`. Exit status is not checked.
