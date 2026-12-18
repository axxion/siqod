# Access log analyzer

Write `PROGRAM LOGFILE` that analyzes a web server access log (UTF-8, lines end in `\n` or `\r\n`) and prints a summary.

A **valid** line is exactly:

```
HOST IDENT USER [DD/Mon/YYYY:HH:MM:SS +ZZZZ] "METHOD TARGET HTTP/V.V" STATUS BYTES LATENCY_MS
```

`HOST IDENT USER TARGET` are non-empty runs without spaces; `Mon` is three letters; `+ZZZZ` is a sign and four digits; `METHOD` is capital letters; `V` are digits; `STATUS` is three digits; `BYTES` is digits or `-`; `LATENCY_MS` is digits. One single space between parts, nothing before or after. Every other non-blank line is **malformed**; blank lines are ignored.

The path of a request is `TARGET` up to the first `?`.

Output, exactly these lines:

```
requests: <valid lines>
malformed: <malformed lines>
1xx: <count>
2xx: <count>
3xx: <count>
4xx: <count>
5xx: <count>
error rate: <P>%
latency p50: <ms>
latency p95: <ms>
TOP PATHS
<up to 5 lines: "<path> <count>", count descending, ties by path ascending (code points)>
PER MINUTE
<one line "<DD/Mon/YYYY:HH:MM> <count>" per distinct minute, in order of first appearance in the file>
```

- `error rate` is (4xx + 5xx) divided by requests, as a percentage with exactly two decimals, rounded half up (compute with integers: `(e*20000 + n) // (2*n)` hundredths of a percent); `0.00` if there are no requests. Statuses are between 100 and 599.
- Latency percentiles use the nearest-rank method: sort the latencies ascending, take element number `ceil(p*n/100)` (1-based). With no requests print `0`.
- The time zone is ignored for per-minute buckets.

Only the standard library may be used. The tests pass an absolute path and compare standard output.
