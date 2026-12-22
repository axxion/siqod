# Task 05: Next Scheduled Timestamp

Read from standard input:
- Line 1: current timestamp `YYYY-MM-DD HH:MM` (valid Gregorian date, 24-hour clock `00:00` to `23:59`).
- Line 2: schedule specification `<MIN_SPEC> <HOUR_SPEC>` separated by a single space.

Each spec (`MIN_SPEC` over `0..59`, `HOUR_SPEC` over `0..23`) is one of:
- `*` (every valid value)
- `*/S` (every valid value divisible by positive integer `S`, starting at 0)
- a comma-separated list of integers (e.g. `0,15,30,45` or `9`)

Find the earliest timestamp strictly after the current timestamp whose minute matches `MIN_SPEC` and whose hour matches `HOUR_SPEC`, respecting exact Gregorian month lengths and leap years (divisible by 4, except centuries unless divisible by 400).

Output the result as `YYYY-MM-DD HH:MM` with zero-padded fields.

Years have four digits, in the input and in the result.
