# Key-value store on an append-only file

Write `PROGRAM DATAFILE SCRIPTFILE`: open the store in `DATAFILE`, run the commands of `SCRIPTFILE` (UTF-8, one per line, `\n` or `\r\n`; blank lines ignored) and print one result per command.

Commands (single spaces; keys are non-empty and hold no spaces or tabs; values are the rest of the line, may contain spaces, never tabs):

| Command | Effect | Output |
|---|---|---|
| `SET key value` | store (value may be empty: `SET key`) and append a record | `OK` |
| `GET key` | | the value, or `(nil)` |
| `DEL key` | if the key exists, append a record and remove it | `1`, or `0` (no record) |
| `COMPACT` | rewrite the file with one `S` record per live key, sorted by key (code points) | `compacted N` (N live keys) |
| `DUMP` | | `key=value` per key sorted by key, then `(N keys)` |
| anything else (unknown command, missing key, extra arguments) | nothing | `ERR bad command` |

**File format**: a sequence of records, each one line: `OP TAB KEY TAB VALUE TAB CRC LF` with `OP` `S` (set) or `D` (delete; empty `VALUE`), and `CRC` four lowercase hex digits (zero-padded) of the checksum of the UTF-8 bytes of `OP TAB KEY TAB VALUE`: `h = 0`, then for each byte `b`: `h = (h*31 + b) mod 65521`.

**Opening**: a missing file is an empty store (create it only when the first record is written). Replay the records in order. A record is valid if the line ends in `LF`, has exactly four tab-separated fields, a valid `OP`, a non-empty key and a matching `CRC`. At the first invalid record stop: it and everything after it are discarded, and the file is truncated to the end of the last valid record right away, before any command runs. Each `SET` and `DEL` appends its record when it runs.

The tests pass absolute paths, compare standard output and the exact bytes of the data file, and run the program several times on the same file. Only the standard library may be used.
