# Task 17: Deterministic Finite-State Machine Runner (Multi-Module)

Structure your solution into three modules in separate files according to the language's convention:
- `parser`: parses machine definition lines and trace commands into structured operations.
- `machine`: stores states, transitions, accepting states, and simulates traces.
- `main`: wires standard input through `parser` and `machine`, printing results.

Input lines (ignore blank lines):
- `STATE <name>`: declare a state.
- `START <name>`: set the start state (also declares it).
- `ACCEPT <name>`: mark a state as accepting (also declares it).
- `TRANS <from> <symbol> <to>`: define transition `(from, symbol) -> to` (if redefined, later overrides earlier).
- `RUN <trace>`: simulate `<trace>` starting from the start state, where `<trace>` is `-` (empty sequence of symbols) or comma-separated symbols `s1,s2,...`.

For each `RUN`, output one line:
- If at some step no transition exists for `(current_state, symbol)`: stop immediately and print `STUCK <current_state> <symbol>`.
- Otherwise, after consuming all symbols, let `final` be the ending state:
  - If `final` is accepting: print `ACCEPT <final>`.
  - Else: print `REJECT <final>`.

Each `RUN` uses the definitions on the lines before it. A `START` line comes before the first `RUN`; a later `START` replaces the earlier one. A state named in `TRANS` need not be declared. State names and symbols contain no spaces or commas.
