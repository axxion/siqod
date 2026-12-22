# Task 15: TTL-Aware LRU Cache (Multi-Module)

Structure your solution into two modules in separate files according to the language's convention:
- `cache`: implements the bounded LRU cache with TTL expiration and hit/miss/eviction counters.
- `main`: reads commands from standard input, drives `cache`, and prints output.

Input format:
- Line 1: `CAP <n>` where `<n>` is a positive integer capacity.
- Subsequent non-empty lines (timestamps `ts` are non-negative integers, non-decreasing):
  - `PUT <ts> <key> <val> <ttl>`: store `key -> val` expiring at `ts + ttl` (an entry is expired at timestamp `t` iff `t >= expires_at`).
    - First purge all currently expired entries (incrementing `expired` counter for each purged entry).
    - If `key` already exists, update its value, expiration, and mark it most-recently-used.
    - Else if cache is at capacity, evict the least-recently-used entry (incrementing `evicted` counter) and insert `key` as most-recently-used.
  - `GET <ts> <key>`:
    - If `key` exists and is NOT expired (`ts < expires_at`): mark it most-recently-used, increment `hits`, print `<val>`.
    - Else: if `key` exists and IS expired, remove it and increment `expired`; increment `misses` and print `MISS`.
  - `EVICT <ts>`: purge all entries expired at `ts` (incrementing `expired` for each) and print the number purged in this command.
  - `STATS`: print `size=<live> hits=<hits> misses=<misses> evicted=<evicted> expired=<expired>` (note: `STATS` does NOT purge expired entries; `size` is the current stored entry count).

`ttl` is a non-negative integer; with `ttl` 0 the entry is already expired at `ts`. `PUT` prints nothing.
