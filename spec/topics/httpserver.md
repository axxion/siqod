# Topic: httpserver (limits, a graceful stop, streamed bodies in std.http)

`serve` has safe defaults; here is what to change. `!net`.

Server and client without a socket (`net.fake`). `serve` returns the `http.Err` that stopped it, not a `Res`: no `unwrap` on it.

```siqod run
use std.http
use std.task
fn main()!net!async{
with net=net.fake([]){
let srv=http.listen("127.0.0.1",0).unwrap()
task.scope(|t|{
t.spawn(||{
let _=srv.serve(|req|http.reply(200,"hi {req.path}"))
})
print(http.get("http://127.0.0.1:{srv.port()}/a").unwrap().text())
srv.shutdown(100)
})
}
}
```

```output
hi /a
```

- **Who sent it**: `req.remote_addr()` is the peer of the socket, `"1.2.3.4:5"` or `"[::1]:5"` (over `net.fake` `"127.0.0.1:32768"` and up); `conn.peer_addr()` is the same. Behind a proxy it is the proxy's: trust `X-Forwarded-For` from yours only.
- **Limits**: `var l=http.limits()`, change fields, `server.with_limits(l)`; 0 is no limit. `max_head` 65536 bytes of request line and headers (431; 414 when the request line is the long part), `max_headers` 100 (431), `max_body` 8388608 bytes (413: at once by `Content-Length`, else by the sum of the chunks), `head_ms` 10000 for a whole head from its first byte (HTTP/2: a header block, GOAWAY 11) and for the TLS handshake (408, the connection closes: slow-loris), `idle_ms` 30000 between requests (closed without a word) and for a body that stops arriving (408), `max_requests` 1000 a connection (the last answer says `Connection: close`; HTTP/2: GOAWAY), `max_conns` 0 (one more waits its turn for a second, `with_queue`, then gets 503; a TLS one is closed). Over HTTP/2 a stream past them is reset.
- **Headers that are written** (`http.check_headers(headers)` says why not): a name is an RFC 9110 token, a value has no CR, LF or NUL, `Transfer-Encoding` is `chunked` or absent. A handler answer breaking this is a 500 without the value (the streaming writers and `Upgraded.send` return `Err(Bad)`); the client returns `Err(Bad)` for a request header or method (and `Err(Url)` for a URL, see `url.parse`) before it connects. The library frames: a `Content-Length` of the handler is not written (HEAD and 304 use its number), `Connection` and `Host` are not written twice.
- **Framing that is refused** (400, the connection closes): `Transfer-Encoding` with `Content-Length`, two `Content-Length` that differ, a `Transfer-Encoding` that is not `chunked`, one twice, a folded header line (obs-fold), a bare LF or CR in the head, a field name that is not a token, a control character (but the tab) in a value, a request of HTTP/1.1 with no `Host`, any with two or with one that is not a host (`[IPv6]` or an ASCII name with no empty or all-hyphen label and no `,`, perhaps `:port` up to 65535; empty only for a URI with no authority, as `urn:x`), a chunk size that is not hex digits (white space only before a `;`), more than 100 trailer lines or a chunk extension over 1,024 bytes, a space before the colon, a request line that is not `METHOD SP target SP HTTP/1.0|1.1` (a token method, no control character or DEL in the target), a `Content-Length` that is not digits. HTTP/2: a body not as long as its `content-length`, a bad name or value, a request `siq topic http2` calls malformed, reset the stream. `http.Client` reads responses the same way (a bare LF only after `with_lenient_lines(true)`) and does not reuse a connection after a refused head.
- **A trap in a handler ends the process** (`isolate`, below, contains it on the interpreter): a handler, or any code between the reader and it (`m[k]`, `unwrap`, a slice), that traps ends the program with status 101 and cuts the other connections. Check what wire bytes reach; `std`'s readers are fuzzed not to trap. Otherwise run several processes (`net.listen_with(host, port, net.ListenOptions{backlog:0, reuse_port:true})` shares a port on Linux) under a supervisor that restarts them.
- **A loop of your own** over `server.next(handler)` (one request on the next connection): a request the library refuses (413, 414, 431, 408, 400) is answered by it, and `next` still returns `err(http.Err.Bad(why))` (`the request body is too large`): that connection's; the client has its reply. Log it and call `next` again; stop only on `e.is_fatal()` (the listener failed). `err(_) => break` ends the whole server at the first oversized upload. `serve` does this itself.

- **Stopping**: `server.shutdown(grace_ms)` from another task than `serve`'s (one waiting for `proc.signals()`): it stops accepting, then tells the connections and wakes them. A request that arrives before its connection is told is answered, with `Connection: close`; an accepted request is never dropped (one pipelined behind that answer is not run; a handler is not interrupted). One that waits for a request is closed at once; HTTP/2 gets GOAWAY twice (RFC 9113 6.8), answering a request sent meanwhile; a WebSocket of `ws.serve_http` (HTTP/1.1 or a stream) gets the close frame 1001 from its next `recv`, which goes on to the peer's close. It waits until none is left or the grace is over, then ends the rest. `serve` returns when the last connection has ended. `server.connections()` counts them.
- **Clients**: `http.Client.timeout` is 30000 ms (each connect, read or write; 0: no limit); `get_within(url, ms)`, `post_within`, `send_within` give the whole exchange `ms`. `Client.max_body` caps a body.
- **Streams**: `server.serve_stream(|req, x| ...)` is `serve` for bodies read as they arrive and written as they are made; `req.body` is empty and nothing is buffered. `x.read()` is the next piece (up to 64 KiB, empty at the end; `Err` past the limit, `x.limit(n)` sets one for this handler, `x.read_all(max)`), and the first call sends `100 Continue` to a client that waits for it. The answer is `x.send(http.reply(..))`, or `x.start(status, headers)` giving a `Writer`: `w.write(bytes)`, `write_text`, `end()`, `end_with(trailers)`, `w.cancelled()` (the peer is gone; a failed write says it too); `x.stream(..., |w| ..)` ends it for you. A `Content-Length` header makes the body that long, otherwise it is chunked (HTTP/1.0: to the close) or DATA frames. A handler that returns without answering gets 413, 408 or 400 when reading failed so, else 500; a body it did not read is read and dropped (1 MiB at most, else the connection closes). A waiting handler holds up the other streams of its HTTP/2 connection.

```siqod
use std.http
fn serve(port:Int)->http.Err!net!async{
match http.listen("127.0.0.1",port){
ok(s)=>{
var l=http.limits()
l.max_body=0
l.max_conns=500
s.with_limits(l).h2().serve_stream(|req,x|{
if req.path=="/upload"{
// Counts the bytes of the body as they come; none is kept.
var n=0
loop{
match x.read(){
ok(b)=>{
if b.is_empty(){
break
}
n+=b.len()
}
err(_)=>return
}
}
let _=x.send(http.reply(200,"got {n}"))
}else{
let _=x.stream(200,[("content-type","text/event-stream")],|w|{
for i in 0..3{
let _=w.write_text("data: {i}\n\n")
}
})
}
})
}
err(e)=>e
}
}
```

Server-sent events from shared state: a `POST` adds an event to a `Shared` list, a `GET` streams the list as it grows, waiting with `task.sleep` between looks. A handler of `serve_stream` may wait (`!async`). A `serve` handler may too, but one that changes an outer `var` may not (E0485): keep that state in a `Shared`.

```siqod run
use std.http
use std.task
fn demo()!net!async!stdio{
let events:Shared[List[Str]]=Shared.new([])
let srv=http.listen("127.0.0.1",0).unwrap()
let base="http://127.0.0.1:{srv.port()}"
task.scope(|t|{
t.spawn(||{
let _=srv.serve_stream(|req,x|{
if req.method=="POST"{
let text=x.read_all(1000).unwrap().text().unwrap_or("")
let n=events.modify(|v|(v+[text],v.len()+1))
let _=x.send(http.reply(202,"event {n}"))
}else{
match x.start(200,[("content-type","text/event-stream")]){
ok(w)=>{
var seen=0
var open=true
while open and not w.cancelled(){
for e in events.read(|v|v[seen..v.len()]){
let _=w.write_text("id: {seen}\ndata: {e}\n\n")
seen+=1
if e=="bye"{
open=false
}
}
task.sleep(5)
}
let _=w.end()
}
err(_)=>{}
}
}
})
})
for word in ["one","two","bye"]{
print(http.post("{base}/",word).unwrap().text())
}
print(http.get("{base}/events").unwrap().text())
srv.shutdown(1000)
})
}
fn main()!net!async{
with net=net.fake([]){
demo()
}
}
```

```output
event 1
event 2
event 3
id: 0
data: one

id: 1
data: two

id: 2
data: bye

```

- `srv.isolate()` (interpreter, `siq test`, `--sim`; native with `siq build --contain-traps`, else E0526) runs each handler call and `takeover` as a supervised child: a trap gives that client `500 internal server error (request N)` (nothing of the message), or, after `x.start` or the `101`, closes the connection (HTTP/2: resets the stream), so a body is never complete; other connections go on. One line per trap on standard error; `traps()`; `with_budget(n)` (1000): after `n` traps the server drains and ends with status 101 for a supervisor. A trap in the server's own code is not contained.
- A full server, memory bounds, request trailers: `siq topic httpload`.
