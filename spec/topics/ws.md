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
ws.Msg.Ping(_)=>"ping"
ws.Msg.Pong(_)=>"pong"
ws.Msg.Close(_,_)=>"close"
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
ok(ws.Msg.Binary(b))=>{
let _s=c.send_binary(b)
}
ok(ws.Msg.Close(_code,_why))=>break
ok(_)=>{}
err(_)=>break
}
}
c.abort()
}
fn serve()!net!async{
match ws.listen("0.0.0.0",8080){
ok(srv)=>{
let _stopped=srv.serve(echo)
}
err(_)=>print("cannot listen")
}
}
```

## Connections

- `ws.connect(url)`, `ws.connect_with(url, o)` with `o=ws.options()` (fields `protocols`, `headers`, `origin`, `timeout`, `max_size`, `fragment`, `tls`, and for servers `origins`, `handshake_ms`). The handshake is checked: status 101, `Upgrade`, `Connection`, `Sec-WebSocket-Accept`, no extension (none is offered), a subprotocol only from the list offered; otherwise `Err(Handshake(why))`. `wss` goes over `std.tls` (system roots; `o.tls` for others), opened by `http.open` like `https`.
- A `Conn` changes, so keep it in a `var`; it is for one task at a time. `c.protocol()` is the subprotocol agreed (`""`: none).
- `c.recv() -> Res[Msg, Err]` waits (other tasks run) for a whole message: fragments are joined, text is UTF-8 (checked fragment by fragment), `Msg` is `Text(Str)`, `Binary(Bytes)`, `Ping(Bytes)` (the pong is already sent), `Pong(Bytes)`, `Close(code, reason)` (the answer is already sent and the socket closed; 1005 when the peer gave no code). Later calls give `Err(Closed)`, which is also what a vanished peer (end of stream, reset) gives.
- `c.send_text(s)`, `send_binary(b)`, `ping(b)`, `pong(b)` (control data up to 125 bytes), `send_fragments(binary, parts)` (a message in the frames you cut, the first carries the type), `with_fragment_size(n)` (everything sent is cut into frames of at most `n` bytes). A client masks every frame with a random key, a server never does.
- `c.close(code, reason)` sends the close frame (1000 normal; 1005 sends no code; a reason up to 123 bytes), reads until the peer's close (the time limit, 5 s without one), closes the socket. `c.abort()` closes at once. `c.is_closed()`.
- `c.with_timeout(ms)`: a read or write fails with `Net(Timeout)`; a read that timed out can be tried again, what came is kept. `with_max_size(n)`.

## Servers

- `ws.listen(host, port)` or `ws.listen_tls(host, port, identity)` (`wss`); `.with_options(o)` (subprotocols the server speaks, accepted `Origin`s: a request that names another gets 403, one with no `Origin` is let in; `max_size`; `timeout`; `handshake_ms`, 10 s at first, for the request and the TLS handshake of each client).
- `srv.accept()` gives an upgraded `Conn`: `c.request_path()` (path and query), `c.request_header(name)`, `c.request_headers()`. A request that is not a WebSocket one is answered with an error status (400, 405, 403, 426 with `Sec-WebSocket-Version: 13`) and gives `Err(Handshake(why))`; call `accept` again. `srv.serve(handler)` runs `handler(conn)` in a task per connection until accepting fails (`with_timeout(ms)`); the handler closes its connection. `srv.port()` (port 0 takes a free one), `srv.close()`.
- `ws.accept(net_conn, o)` and `ws.accept_tls(net_conn, id, o)` upgrade a connection you accepted yourself.

## HTTP and WebSocket on one port

`ws.serve_http(server, o, routes, on_conn)` serves an `http.Server` (`http.listen`, `http.listen_tls`, with `.h2()` if you like): a request with `Upgrade: websocket` goes to `ws.answer(req, o)` (101, or 400, 405, 426, 403 and the connection closed) and, when granted, `on_conn(conn)` runs in the task of the connection; every other request goes to `routes` as with `serve`. It works over TLS, on a connection that has already served requests, and bytes sent right after the request (a first frame, a pipelined request, a body) are kept. `on_conn` checks `conn.request_path()` and closes. The pieces are `http.Server.serve_upgrade(handler, takeover)` (a handler returning `http.switching(headers)`, status 101, hands its connection to `takeover(req, http.Upgraded)`), `ws.is_upgrade(req)`, `ws.answer(req, o)`, `ws.take(req, up, o)`. HTTP/2 has no `Upgrade`: WebSocket over HTTP/2 (RFC 8441) is not spoken, a client uses HTTP/1.1 for it.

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


## What is refused

The connection is closed with the code in brackets and `recv` returns the error: reserved bits, an unknown opcode, a fragmented or longer-than-125 control frame, a continuation with nothing to continue, a new message inside another, a length not written in its fewest bytes or with the top bit set, a frame not masked (from a client) or masked (from a server), a close frame of one byte or with a code that may not be sent (1004 to 1006, 1015, below 1000, 2000 to 2999, above 4999): `Err(Protocol(why))` [1002]; a frame or message over `max_size` (16 MiB at first), checked from the header before a byte of the payload is waited for: `Err(TooBig)` [1009]; text or a close reason that is not UTF-8, found as soon as no continuation can mend it: `Err(BadText)` [1007]. Close codes 1012 to 1014 are accepted. No extension (permessage-deflate) is spoken.

## Frames without a socket

`ws.parse_frame(bytes, at, from_client, max)` gives `Res[Opt[(Frame, end)], Err]` (`none` while the bytes are not all there), `ws.encode_frame(fin, op, payload, mask)` (`mask` is `some(key of 4 bytes)` for a client), `ws.assembler(max)` and `asm.push(frame)` join frames into messages with the checks above, `ws.accept_key(key)` is the `Sec-WebSocket-Accept` answer. They are pure, so they run on every target, `wasm` included.

## Targets and tests

Sockets as in `siq topic net` and `siq topic udp`: Windows, Linux, macOS natively and in the interpreter; on `--target wasm` the calls that open a socket are `E0218`, the frame functions work. Tests (`compiler/tests/ws.rs`): the framing against a second implementation (2,926 lines), a client and a server against an RFC 6455 peer written for the tests and against node's `WebSocket`, over TLS, on the interpreter, natively with 1, 2 and 8 threads and under qemu; `siq fuzz` on the parser.
