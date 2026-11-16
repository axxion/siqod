# TCP query client with a challenge handshake

Write a command-line client for a line protocol. Standard library only.

Start: `PROGRAM HOST PORT SECRET QUERYFILE`. Connect to `HOST:PORT` over TCP. All messages are text lines ending `\n`; a line may arrive in several pieces, and the server's lines may share a segment.

1. The server sends `HELLO CHALLENGE`. If the first line is not exactly two words starting with `HELLO`, print `error: bad greeting` and stop.
2. Send `AUTH DIGEST`, where `DIGEST` is the SHA-256 of the text `CHALLENGE` followed directly by `SECRET`, as 64 lower-case hex digits. The server answers `OK`, or anything else on failure: then print `auth failed: ` followed by that reply line and stop (send nothing more).
3. `QUERYFILE` holds one query per line. Skip lines that are blank after trimming and lines whose first non-blank character is `#`. Send each remaining query (trimmed) as a line, wait for the server's one reply line, and print `N: QUERY => REPLY` (`N` counts replies from 1; `REPLY` is the line without its line break). A reply that starts with `ERR` is an error reply: print it the same way, count it, and go on with the next query.
4. After the last query send `QUIT` and print `done: N queries, E errors`, then end. The server's `BYE` need not be read.
5. If the server closes the connection before a reply to a query arrives, print `error: connection lost after N replies` (`N` replies were read) as the last line and stop.
6. If the connection cannot be made print `error: cannot connect`.

The exit status is not checked. The tests run a mock server and record what it receives.
