# Task 07: Sliding-Window Rate Limiter

Read from standard input:
- Line 1: `WINDOW_MS MAX_COUNT` (both positive integers).
- Subsequent non-empty lines: `TS_MS CLIENT_ID` where `TS_MS` is a non-negative integer timestamp in non-decreasing order across the input, and `CLIENT_ID` is an identifier without spaces.

For each event in input order:
- Consider all previously `ALLOW`ed events for the same `CLIENT_ID` whose timestamp `t` satisfies `TS_MS - WINDOW_MS < t <= TS_MS`.
- If the count of such events is strictly less than `MAX_COUNT`, output `ALLOW` and record this event as allowed.
- Otherwise, output `DENY` (denied events do NOT consume quota).
