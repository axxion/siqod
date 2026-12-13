# kvstore

A key-value store with a write-ahead log: every `put`/`del` is one checksummed line, appended and `sync`ed before the in-memory map changes; `compact` rewrites the live rows into a fresh log and renames it into place.
The CLI is `siq build -o kv.exe` then `kv.exe put KEY VALUE | get KEY | del KEY | list | compact` (the interpreter cannot open files; it prints that on `siq run -- put`), and the log lives in `data/kv.log`.
Tests cover replay after a reopen, a torn tail, compaction, a property against a `Map`, every power cut (`with_power_loss`/`power_cut_at`) and injected write/sync faults (`with_faults`).
