# pgclient

A PostgreSQL client in pure Siqod (`std.pg`, over `std.net`, no libpq): login, a statement with parameters, a prepared statement, a transaction that rolls back on an error, COPY in from a producer and COPY out to a sink.
It needs a server, so it is opt in: `SIQ_PG_URL=postgres://user:password@host:5432/db?sslmode=require siq run` runs it and `SIQ_PG_URL=... siq test` runs the live test; without the variable both print `skipped` and succeed. The tables are temporary.
The client needs the effect `net`: `siq check --effects` lists it, and `siq run --ceiling stdio,env` refuses the program. The URL holds the password and is a `Secret`.
