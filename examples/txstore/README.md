# txstore

An ordered in-memory text store with nested transactions, expiry on a logical clock, versioned writes and an optional JSON data file.

`siq build -o txstore.exe`, then `txstore.exe data.json < demo.txt`, or `siq run -- data.json < demo.txt` (in PowerShell: `Get-Content demo.txt | siq run -- data.json`). Without a name the data stays in memory. The name is a file in the current directory: a path is refused.

One run is one batch: the first bad line, or a transaction still open at the end, leaves the data file as it was. The file is replaced atomically. There is no support for two writers, and the file should be used by txstore only.

One command per line. Runs of spaces in a value become one space. `SET` and `CAS` remove an expiry. Time moves only with `TICK`. `RANGE` excludes its upper bound. Writes such as `SET` answer the new version, `INCR` and `DECR` the result, `DEL` and `TICK` the number of records removed. `BEGIN` nests up to 32 deep; `ROLLBACK` also takes the clock and the versions back. Numbers are limited to ±10¹².

```
SET key value...      ADD key value...      GET key               VERSION key
CAS key version value...                    APPEND key suffix...  INCR key amount
DECR key amount       DEL key               CLEAR                 PURGE prefix
EXISTS key            COUNT                 EXPIRE key duration   PERSIST key
TTL key               TICK amount           TIME                  COPY key dest
MOVE key dest         KEYS                  DUMP                  SCAN prefix
RANGE lo hi           FIND needle...        BEGIN                 COMMIT
ROLLBACK              DEPTH
```

[kvstore](../kvstore/) is the other store here: a durable write-ahead log, without transactions.
