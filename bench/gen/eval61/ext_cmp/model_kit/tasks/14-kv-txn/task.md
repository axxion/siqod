# Task 14: Nested Transactional Key-Value Store (Multi-Module)

Structure your solution into two modules in separate files according to the language's convention:
- `store`: manages the key-value state and nested transaction stack.
- `main`: parses commands from standard input, calls `store`, and writes output.

Commands (one per non-empty line; keys and values have no spaces):
- `SET <key> <val>`: set key to value in the current scope (prints nothing).
- `DEL <key>`: delete key in the current scope; deleting an absent key does nothing (prints nothing).
- `GET <key>`: print the current value, or `NULL` if absent.
- `COUNT <val>`: print the number of keys currently mapped to `<val>`.
- `BEGIN`: start a nested transaction (prints nothing).
- `ROLLBACK`: discard changes since the matching `BEGIN`. If no active transaction, print `ERR:NO_TXN`.
- `COMMIT`: merge the top transaction into its parent scope (or base store if depth 1). If no active transaction, print `ERR:NO_TXN`.
- `DUMP`: print all currently live `key=val` pairs in ascending ASCII order of `key`, or `EMPTY` if none.

A successful `ROLLBACK` or `COMMIT` prints nothing.
