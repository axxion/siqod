# Redis-lite: a line-protocol store over TCP

Write a TCP server for a small in-memory store. Start: `PROGRAM PORT` (listen on `127.0.0.1:PORT`, run until killed). Standard library only.

Protocol: one command per line (`\n` ends it; trim `\r`), words separated by runs of spaces. Command names are case-insensitive, keys and values are case-sensitive words without spaces. Blank lines get no reply. Each command gets the reply lines below, each ending `\n`. A command may arrive split over several writes, and many may arrive in one write; replies keep the order.

| Command | Reply |
|---|---|
| `SET k v` | `+OK` (replaces any value, also a list) |
| `GET k` | `$v`; `_` if absent; `-ERR wrong type` for a list |
| `DEL k...` (1 or more) | `:n`, the number of keys that existed |
| `EXISTS k` | `:1` or `:0` |
| `INCR k` | `:n`, the new value; an absent key counts as 0; `-ERR not an integer` if the value is not an integer; `-ERR wrong type` for a list |
| `LPUSH k v...` (1 or more) | `:len`; values go to the front one by one in argument order (`LPUSH l a b` gives `b a`); `-ERR wrong type` if `k` holds a string |
| `LRANGE k start stop` | `*n` then n lines `$item`; indexes are inclusive, negative ones count from the end (`-1` is the last), out-of-range ones are clamped, an absent key or empty range gives `*0`; `-ERR not an integer` for a bad index; `-ERR wrong type` for a string |
| `KEYS` | `*n` then n lines `$key`: every key (strings and lists), sorted ascending |
| `QUIT` | `+OK`, then the server closes the connection |

Any command with the wrong number of arguments: `-ERR wrong number of arguments`. An unknown command: `-ERR unknown command`.

The store is shared by all connections, which may be served concurrently; no update may be lost.
