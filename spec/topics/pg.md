# Topic: pg

`std.pg`: a client of PostgreSQL's wire protocol, version 3.0 (`use std.pg`), in pure Siqod (no libpq). Login, the simple and the extended query, prepared statements, parameters, errors with their SQLSTATE, transactions, streamed COPY, LISTEN/NOTIFY, TLS, cancel. Effect `!net`; values are `pg.Value`. Whatever the server sends, a failure is an `Err` and never a trap.

```siqod
use std.pg

fn report(url: secret.Secret[Str]) -> Res[Int, pg.Err] !net !stdio {
    var c = pg.connect_url(url)?              // secret.Secret.new("postgres://user:password@host:5432/db?sslmode=require")
    c.query("create temp table t(id int primary key, name text, price numeric)")?
    let ins = c.exec("insert into t values ($1, $2, $3)", [pg.Value.Int(1), pg.Value.Text("pen"), pg.Value.Dec(decimal.parse("1.50").unwrap())])?
    print("{ins.tag} {ins.affected}")           // INSERT 0 1 1
    c.prepare("by_id", "select name, price from t where id = $1")?
    let r = c.run("by_id", [pg.Value.Int(1)])?
    print(r.rows[0][0].show_text())             // pen
    c.begin()?
    match c.exec("insert into t values ($1, $2, null)", [pg.Value.Int(1), pg.Value.Text("dup")]) {
        err(pg.Err.Server(d)) => print("{d.code} {d.kind().show()}")     // 23505 UniqueViolation
        _ => {}
    }
    c.rollback()?                                // a failed transaction refuses everything else
    let n = c.query("select count(*) from t")?[0].rows[0][0].as_int().unwrap_or(0)
    c.close()
    ok(n)
}
```

## Connecting

- `pg.connect(o)`, `o = pg.options()`: `host` (127.0.0.1), `port` (5432), `user`, `password` (a `secret.Secret[Str]`), `database` (`""`: the user's), `ssl`, `channel_binding`, `tls`, `timeout` (ms to connect, and per read or write; 0: none), `params` (startup parameters: `application_name`, `search_path`, `TimeZone`, ...; `client_encoding` is UTF8 and `DateStyle` ISO always), `allow_cleartext`, `allow_md5`, `max_message` (64 MiB; a longer message is `Err.Proto`, never read), `max_rows` (10,000,000 rows or COPY pieces of one operation), `max_answers` (100,000), `max_params` (1,024) and `max_params_bytes` (1 MiB) for the server's parameters (more is `Err.Proto`). `pg.options_from_url(link)` and `pg.connect_url(link)` take a `Secret[Str]` and read `postgres://user:pw@host:port/db?sslmode=disable|prefer|require&key=value` (percent-decoded, `+` stays `+`; a `#` after the password is refused; also `?password=` and `?user=`; other keys become `params`; no unix sockets or host lists); a later `sslmode` or `channel_binding` does not weaken a `require`; no error text holds the URL or the password.
- Keep a `Conn` in a `var`; a copy is the same. Any failure of the socket, a time limit too, closes it (`Err.Net`, `Err.Tls`). `c.is_open()`, `c.close()` (Terminate and close), `c.backend_pid()`, `c.param("server_version")`.
- Login: SCRAM-SHA-256, over TLS `SCRAM-SHA-256-PLUS` bound to the server's certificate (`c.channel_bound()`); the server's signature is checked; at most 1,000,000 iterations; no SASLprep. `o.channel_binding = pg.ChannelBinding.Require` or `?channel_binding=disable|prefer|require`: `Prefer` (at first) does not stop a server in the middle that asks for md5, cleartext or nothing, `Require` does (and refuses an Ed25519 or SHA-224 certificate). It is not one of `params` (an entry there is refused). md5 is answered (legacy; `allow_md5 = false` refuses it). A cleartext password goes only over TLS, or with `allow_cleartext`. A server's login error (`28P01` wrong password, `3D000`, `28000`) is `Err.Server`.
- TLS: `ssl` is `pg.Ssl.Disable` (at first), `Prefer` (an SSLRequest; TLS if the server says `S`, plain on `N`) or `Require` (`N` is an error). It is TLS 1.3 (`std.tls`), the certificate checked against the system roots and the host as `o.tls` says (`o.tls.verify = false` for a self-signed server).

## Where a Secret goes

- Only the password (`o.password`) and the URL that holds it are `Secret[Str]`; the rest (user, host, SQL, parameters) is plain, and no function takes a password as a `Str`.
- Make one with `secret.Secret.new(text)` (there is no `from_str`). `io.read_line()` (an `Opt[Str]`) already drops the line ending: no `trim` after it.

```siqod
use std.pg

fn connect_asking() -> Res[pg.Conn, pg.Err] !net !io {
    var o = pg.options()
    o.user = "app"
    o.password = secret.Secret.new(io.read_line().unwrap_or(""))
    pg.connect(o)
}
```

## Statements

- `c.query(sql) -> Res[List[pg.Rows], pg.Err]`: the simple protocol; several statements are allowed and give one `Rows` each; no parameters; values come in the server's text form, decoded by type.
- `c.exec(sql, params) -> Res[pg.Rows, pg.Err]`: one statement with `$1`, `$2`, ...: Parse, Describe, then Bind and Execute with the parameter types the server named, results in binary for the types below. `c.prepare(name, sql) -> pg.Stmt` (`params`: type OIDs, `cols`), `c.run(name, params)`, `c.close_statement(name)`, `c.statement(name)`. A statement is kept for the connection.
- `pg.Rows`: `cols` (`name`, `oid`, `fmt`), `rows: List[List[pg.Value]]`, `tag` (`SELECT 3`, `INSERT 0 1`), `affected` (the number at the end of the tag), `data` (from COPY TO STDOUT); `rows.get(i, "name")`, `col_index(name)`.
- `c.begin()`, `commit()`, `rollback()`; `c.in_transaction()`, `c.transaction_failed()` follow the server. `c.transaction(|mut t| { ... ok(v) })` is BEGIN, the body, COMMIT on `ok`, ROLLBACK on `err` (the body's error is the result; a COMMIT the server turned into a ROLLBACK because the transaction had failed is `Err.Param`). A cancel in the body closes the connection.
- `c.copy_in("copy t from stdin", data)` sends `data` (text, CSV or binary form of COPY) and gives the `Rows` with the count; `c.copy_out("copy t to stdout") -> Bytes`. More than one statement there is `Err.Param` (after they ran). A COPY IN started with `query` is failed at once. Streamed: `c.copy_in_stream(sql, || ok(some(bytes)))` pulls pieces until `ok(none)` (`err(why)` fails the COPY); `c.copy_out_stream(sql, |bytes| true)` pushes each piece to the sink (`false` cancels).
- `c.take_notices()` (warnings), `c.take_notifications()`, `c.wait_notification()` after `LISTEN`; `c.cancel()` (from another task, on a new connection; the running statement fails with `57014`).

## Values

| Server type | `pg.Value` | Parameter |
|---|---|---|
| bool | `Bool` | `Bool` |
| int2, int4, int8, oid | `Int` | `Int` (a number that does not fit int2, int4 or oid is `Err.Param`) |
| float4, float8 | `Float` (NaN, inf as the server has them) | `Float` |
| numeric | `Dec` (`std.decimal`; NaN and infinities: `Text`; a binary value whose text would pass 4,096 characters and eight times its bytes: `Raw`) | `Dec` |
| text, varchar, bpchar, name | `Text` | `Text` |
| bytea | `Raw` | `Raw` |
| date | `Date(days since 1970-01-01)` | `Date` |
| timestamp, timestamptz | `Timestamp(microseconds since 1970-01-01, UTC)` | `Timestamp` |
| NULL | `Null` | `Null` |
| anything else (uuid, json, jsonb as `Str`, arrays, intervals, ...) | `Text`, the server's text form | `Text` (the server reads it for any type) |

`Int`, `Float`, `Bool` and `Dec` go to a column of another type in text (`7` to numeric or text); `infinity` is the largest `Int`, `-infinity` the smallest; a date before the year 1 or a timestamp too late for 64 bits, or text of a timestamp that is not of the server's form (over 64 bytes, an offset over 15:59:59) is `Text` (`0044-03-15 BC`). `pg.date_text(days)` and `pg.timestamp_text(us)` write as the server does.

## Errors

`Err`: `Net`, `Tls`, `Url`, `Auth(why)`, `Proto(why)` (the server broke the protocol, a missing answer too, or passed a limit: the connection is closed), `Param(why)` (a value or statement that cannot be sent: the connection is good), `Server(pg.DbError)` (the connection is good, also in a failed transaction), `Closed`. `DbError`: `severity`, `code` (SQLSTATE), `message`, `detail`, `hint`, `position`, `context`, `schema`, `table`, `column`, `datatype`, `constraint`; `d.kind()` is a `pg.Kind` (`UniqueViolation`, `ForeignKeyViolation`, `NotNullViolation`, `CheckViolation`, `SyntaxError`, `UndefinedTable`, `SerializationFailure`, `DeadlockDetected`, `AuthFailed`, `QueryCanceled`, ..., `Other`).

## The core

`pg.core(o, nonce)` is the protocol without a socket (`nonce`: 12 or more random bytes): `start()`, `feed(bytes)` what the server sent, `take()` what to send, `finish()` is `some(Res[List[Rows], Err])` when the operation ended; operations `query`, `exec`, `prepare`, `run`, `close_statement`, `copy_from`, `terminate`. `Conn` is a loop around it (tests: a fake server over `net.fake`; live: `SIQ_PG_URL=... siq test` in `examples/pgclient`).

```siqod
use std.pg

fn login(user: Str, password: Str, nonce: Bytes, from_server: Bytes) -> Bytes {
    var o = pg.options()
    o.user = user
    o.password = secret.Secret.new(password)
    var core = pg.core(o, nonce)
    core.start()
    core.feed(from_server)
    core.take()
}
```
