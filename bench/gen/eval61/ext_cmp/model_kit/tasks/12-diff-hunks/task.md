# Task 12: Deterministic Line Diff

Read two sequences of lines from standard input, separated by a single line equal to `===`:
- Lines before `===` form `OLD` (0 or more lines).
- Lines after `===` form `NEW` (0 or more lines).

Compute a shortest edit script (maximum Longest Common Subsequence) transforming `OLD` into `NEW`, emitting one line per operation:
- `= <line>` for an unchanged line
- `- <line>` for a deleted line from `OLD`
- `+ <line>` for an inserted line from `NEW`

Deterministic tie-breaking (using suffix LCS table `dp[i][j]` for `OLD[i..]` and `NEW[j..]`):
- If `i < len(OLD)` and `j < len(NEW)` and `OLD[i] == NEW[j]`: emit `= OLD[i]` and advance both `i+1, j+1`.
- Else if `i < len(OLD)` and (`j == len(NEW)` or `dp[i+1][j] >= dp[i][j+1]`): emit `- OLD[i]` and advance `i+1`.
- Else: emit `+ NEW[j]` and advance `j+1`.

If both `OLD` and `NEW` are empty, print nothing.

Exactly one input line is `===`. A newline at the end of the input ends the last line; it does not start another one. Every other empty line is a line of `OLD` or `NEW`.
