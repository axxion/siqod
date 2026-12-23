# Topic: ws (std.ws: WebSocket, RFC 6455)

A client for `ws://` and `wss://` URLs, a server that upgrades the connections it accepts, and the framing as plain functions on bytes. Errors are `Res[_, ws.Err]`, never traps, whatever the peer sends. `!net`.

```siqod
use std.ws
fn talk(url:Str)->Res[Str,ws.Err]!net{
var c=ws.connect(url)?.with_timeout(5000)
c.send_text("hello")?
let got=match c.recv()?{
ws.Msg.Text(t)=>t
ws.Msg.Binary(b)=>"{b.len()} bytes"
ws.Msg.Ping(_)|ws.Msg.Pong(_)|ws.Msg.Close(_,_)=>"other"
}
c.close(1000,"bye")?
ok(got)
}
fn echo(conn:ws.Conn)!net{
var c=conn
loop{
match c.recv(){
ok(ws.Msg.Text(t))=>{
let _s=c.send_text(t)
}
ok(ws.Msg.Close(_code,_why))=>break
ok(_)=>{}
err(_)=>break
}
}
c.abort()
}
fn serve()!net!async!stdio{
match ws.listen("0.0.0.0",8080){
ok(srv)=>{
let _stopped=srv.serve(echo)
}
err(_)=>print("cannot listen")
}
}
```

## Connections

- `ws.connect(url)`, `ws.connect_with(url, o)` with `o=ws.options()` (fields `protocols`, `headers`, `origin`, `timeout`, `max_size`, `fragment`, `tls`, `h2`, `origins`, `handshake_ms`). The handshake is checked (status 101, `Upgrade`, `Connection`, `Sec-WebSocket-Accept`, no extension, a subprotocol only from the list offered): else `Err(Handshake(why))`. `wss` goes over `std.tls` (system roots; `o.tls` for others).
- The client's handshake (connect, TLS, the 101 answer) ends after `o.timeout` ms, or `o.handshake_ms` (10 s) when that is 0, with `Err(Net(Timeout))`: it never waits for ever (`--sim` too). An open connection waits as long as `o.timeout` says (0: no limit); `ws.connect(url)?.with_timeout(ms)` limits only what comes after.
- A `Conn` changes, so keep it in a `var`; it is for one task at a time. `c.protocol()` is the subprotocol agreed (`""`: none).
- `c.recv() -> Res[Msg, Err]` waits (other tasks run) for a whole message: fragments are joined, text is UTF-8 (checked fragment by fragment), `Msg` is `Text(Str)`, `Binary(Bytes)`, `Ping(Bytes)` (the pong is sent), `Pong(Bytes)`, `Close(code, reason)` (answered already, the socket closed; 1005: no code given). Later calls give `Err(Closed)`, which is also what a vanished peer (end of stream, reset) gives.
- `c.send_text(s)`, `send_binary(b)`, `ping(b)`, `pong(b)` (up to 125 bytes), `send_fragments(binary, parts)` (a message in frames you cut), `with_fragment_size(n)`. A client masks every frame with a random key, a server never does.
- `c.close(code, reason)` sends the close frame (1000 normal; 1005 sends no code; a reason up to 123 bytes), reads until the peer's close (5 s at most), closes the socket. `c.abort()` closes at once. `c.is_closed()`.
- `c.with_timeout(ms)`: a read or write fails with `Net(Timeout)`; a read that timed out can be tried again, what came is kept. `with_max_size(n)`.

## Servers

- `ws.listen(host, port)` or `ws.listen_tls(host, port, identity)` (`wss`); `.with_options(o)` (subprotocols the server speaks, accepted `Origin`s: a request that names another gets 403, one with no `Origin` is let in; `max_size`; `timeout`; `handshake_ms`, 10 s at first, for the request and the TLS handshake of each client).
- `srv.accept()` gives an upgraded `Conn` (`c.request_path()`, `request_header(name)`, `request_headers()`). A request that is no WebSocket one is answered with an error status and gives `Err(Handshake(why))`: call `accept` again, and stop only on `e.is_fatal()`. `srv.serve(handler)` runs `handler(conn)` in a task per connection until the listener fails; the handler closes its connection. `srv.port()`, `srv.close()`. Split halves, graceful stop and broadcast: `siq topic ws2`.
- `ws.accept(net_conn, o)` and `ws.accept_tls(net_conn, id, o)` upgrade a connection you accepted yourself.

## HTTP and WebSocket on one port

`ws.serve_http(server, o, routes, on_conn)` serves an `http.Server` (`http.listen`, `http.listen_tls`, with `.h2()` if you like): a request with `Upgrade: websocket` goes to `ws.answer(req, o)` (101, or 400, 405, 426, 403 and the connection closed) and, when granted, `on_conn(conn)` runs in the task of the connection; every other request goes to `routes` as with `serve`. It works over TLS, on a connection that has already served requests, and bytes sent right after the request (a first frame, a pipelined request, a body) are kept. `on_conn` checks `conn.request_path()` and closes. The pieces are `http.Server.serve_upgrade(handler, takeover)` (a handler returning `http.switching(headers)`, status 101, hands its connection to `takeover(req, http.Upgraded)`), `ws.is_upgrade(req)`, `ws.answer(req, o)`, `ws.take(req, up, o)`. An HTTP/2 connection of such a server takes WebSocket too (below).

```siqod
use std.http
use std.ws
fn site(port:Int)->http.Err!net!async{
match http.listen("0.0.0.0",port){
ok(server)=>ws.serve_http(server,ws.options(),|req|{
if req.path=="/hello"{
http.reply(200,"hello")
}else{
http.reply(404,"not found")
}
},|conn|{
var c=conn
if c.request_path()=="/chat"{
match c.recv(){
ok(ws.Msg.Text(t))=>{
let _s=c.send_text("you said: {t}")
}
_=>{}
}
}
c.abort()
})
err(e)=>e
}
}
```

## WebSocket over HTTP/2 (RFC 8441)

A WebSocket can be one stream of an HTTP/2 connection that also carries ordinary requests: the client sends `CONNECT` with `:protocol` `websocket`, the server answers 200 and the DATA of the stream are the frames of RFC 6455. `serve_http` announces it (SETTINGS_ENABLE_CONNECT_PROTOCOL, `siq topic http2`).

```siqod
use std.http
use std.ws
fn both(host:Str)->Res[Str,ws.Err]!net{
var client=http.client()
client.h2=http.H2Mode.Auto
var c=ws.connect_on(mut client,"wss://{host}/chat",ws.options())?
c.send_text("hi")?
let msg=match c.recv()?{
ws.Msg.Text(t)=>t
_=>""
}
let got=c.send_all([http.call_get("https://{host}/status")])
let status=match got[0]{
ok(r)=>r.status
err(_)=>0
}
let _bye=c.close(1000,"")
c.release(mut client)
ok("{msg} {status}")
}
```

- Client: `ws.options().h2` is `Off` (HTTP/1.1), `Auto` (`wss` asks for `h2` by ALPN; a server that picks it and allows extended CONNECT gets the stream, else HTTP/1.1 on a new connection) or `Only` (`ws://` is h2c with prior knowledge). `connect_with` then owns an HTTP/2 connection; `ws.connect_on(mut client, url, o)` takes the kept one of an `http.Client` (or makes one): `Handshake(http.NO_H2)` or `Handshake(http.NO_CONNECT)` when the server cannot. `c.over_h2()`, `c.send_all(calls)` (ordinary requests on the same connection; the WebSocket's data is kept for `recv`), `c.release(mut client)` after the close gives the connection back for later requests. `close` and `abort` end the stream, and the connection only if `connect_with` made it.
- Server: nothing to do: `ws.serve_http` answers a request of extended CONNECT with `ws.answer` and `on_conn` gets a `Conn` (`request_path()`, `request_header`; `:authority` is `host`). While `on_conn` reads it the connection's other requests are answered with `routes` (`Conn.serving`; `routes` is kept, so it may not change outer variables); a second WebSocket stream waits until `on_conn` returns. `ws.is_upgrade` and `ws.answer` take both kinds of request. A refusal is an ordinary response.

## What is refused

The connection is closed with the code in brackets and `recv` returns the error: reserved bits, an unknown opcode, a fragmented or longer-than-125 control frame, a continuation with nothing to continue, a new message inside another, a length not written in its fewest bytes or with the top bit set, a frame not masked (from a client) or masked (from a server), a close frame of one byte or with a code that may not be sent (1004 to 1006, 1015, below 1000, 2000 to 2999, above 4999): `Err(Protocol(why))` [1002]; a frame or message over `max_size` (16 MiB at first), checked from the header before a byte of the payload is waited for: `Err(TooBig)` [1009]; text or a close reason that is not UTF-8, found as soon as no continuation can mend it: `Err(BadText)` [1007]. Close codes 1012 to 1014 are accepted. No extension (permessage-deflate) is spoken.

## Frames without a socket

`ws.parse_frame(bytes, at, from_client, max)` gives `Res[Opt[(Frame, end)], Err]` (`none` while the bytes are not all there), `ws.encode_frame(fin, op, payload, mask)` (`mask` is `some(key of 4 bytes)` for a client), `ws.assembler(max)` and `asm.push(frame)` join frames into messages with the checks above, `ws.accept_key(key)` is the `Sec-WebSocket-Accept` answer. They are pure, so they run on every target, `wasm` included.

## Targets and tests

Sockets as in `siq topic net` and `siq topic udp`: Windows, Linux, macOS natively and in the interpreter; on `--target wasm` the calls that open a socket are `E0218`, the frame functions work. Tests (`compiler/tests/ws.rs`, `h2.rs`; RFC 8441 against node's `http2` and a raw Python peer): the framing against a second implementation (2,926 lines), a client and a server against an RFC 6455 peer written for the tests and against node's `WebSocket`, over TLS, on the interpreter, natively with 1, 2 and 8 threads and under qemu; `siq fuzz` on the parser.
