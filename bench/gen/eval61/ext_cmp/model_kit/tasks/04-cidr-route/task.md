# Task 04: Longest-Prefix IPv4 Router

Read routing table entries and lookup queries from standard input. Each non-empty line is either:
- `ROUTE <A.B.C.D>/<P> <NEXTHOP>` where `0 <= A,B,C,D <= 255`, `0 <= P <= 32`, and `<NEXTHOP>` is a non-empty token without spaces.
- `QUERY <A.B.C.D>`

A route matches a query IP if the top `P` bits of the route IP equal the top `P` bits of the query IP (when `P == 0`, every IP matches).
For each `QUERY`, consider all `ROUTE` entries seen so far (in input order). Select the matching route with the largest prefix length `P`. If multiple routes have the same IP prefix and prefix length, the latest one seen overrides earlier ones.
Output one line per `QUERY`: the selected `<NEXTHOP>`, or `DROP` if no route matches.
