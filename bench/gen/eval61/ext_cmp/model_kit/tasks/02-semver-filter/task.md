# Task 02: Version Constraint Filter

Read from standard input:
- Line 1: a version constraint of the form `<OP><MAJOR>.<MINOR>.<PATCH>`, where `<OP>` is one of `>=`, `<=`, `>`, `<`, `=`, or `^`.
- Subsequent non-empty lines: candidate versions of the form `<MAJOR>.<MINOR>.<PATCH>` (non-negative integers).

Version comparison is numeric by `(MAJOR, MINOR, PATCH)`.
The caret constraint `^X.Y.Z` matches versions `v` such that:
- `v >= X.Y.Z`, and
- if `X > 0`: `v < (X+1).0.0`
- else if `Y > 0`: `v < 0.(Y+1).0`
- else: `v < 0.0.(Z+1)`

Print all matching candidate versions, one per line, sorted in descending version order (duplicates preserved). If no candidate matches, print `NONE`.

Each of `MAJOR`, `MINOR` and `PATCH` fits in a signed 32-bit integer. The numbers are written without leading zeros.
