# Task 03: Escape-Safe Run-Length Codec

Read from standard input:
- Line 1: mode, either `ENC` or `DEC`.
- Remaining lines: payload lines (ASCII printable characters, may be empty).

Encoding (`ENC`) processes each payload line independently:
- Scan maximal runs of identical characters `ch` of length `n`:
  - If `ch == '~'`:
    - If `n >= 3`, emit `~<n>:~` (for example `~~~` -> `~3:~`).
    - Otherwise emit `~~` repeated `n` times (for example `~` -> `~~`, `~~` -> `~~~~`).
  - If `ch != '~'`:
    - If `n >= 3`, emit `~<n>:<ch>` (for example `aaaa` -> `~4:a`).
    - Otherwise emit `ch` repeated `n` times.

Decoding (`DEC`) reverses `ENC` on each line:
- Outside `~`: copy character as-is.
- Upon `~`:
  - If the next character is `~`: emit one literal `~` and advance past both.
  - Otherwise read one or more ASCII digits up to `:`, followed by `:` and one character `ch`, and emit `ch` repeated `n` times.

Output one transformed line for each payload line.

A newline at the end of the input ends the last line; it does not start another one. Every other empty payload line counts and produces an empty output line. Spaces are ordinary characters. In `DEC` mode every payload line is a valid encoding, as `ENC` would produce it.
