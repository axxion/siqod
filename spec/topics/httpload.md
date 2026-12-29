# Topic: httpload (std.http under load: a line for a full server, bounded memory, request trailers)

What a server of `std.http` does with more clients than it takes, with clients that do not read, and with fields after a body. Limits and streams are `siq topic httpserver`. `!net`.

```siqod run
use std.http
use std.task
fn main()!net!async{
with net=net.fake([]){
var l=http.limits()
l.max_conns=1
let srv=http.listen("127.0.0.1",0).unwrap().with_limits(l).with_queue(10,2000)
let url="http://127.0.0.1:{srv.port()}/"
task.scope(|t|{
t.spawn(||{
let _=srv.serve(|req|{
task.sleep(20)
http.reply(200,"{req.trailers().len()} trailers")
})
})
let all=task.scope(|c|{
let hs=(0..3).map(|_i|c.spawn(||http.get(url).unwrap().text()))
hs.map(_.join())
})
print(all)
print(srv.waiting())
srv.shutdown(100)
})
}
}
```

```output
["0 trailers", "0 trailers", "0 trailers"]
0
```

- **A full server**: with `Limits.max_conns` open, one more connection waits for a place, in the order they came and with nothing of it read (no TLS handshake). `server.with_queue(count, ms)`: at most `count` wait (64), each at most `ms` (1000); past either it gets 503 with `Retry-After: 1` (a TLS one is closed). 0 for either: 503 at once. A place is handed to the first in line when a connection ends, so nobody overtakes; `shutdown` empties the line at once. `server.connections()` are the open ones, `server.waiting()` the line. At most `max_conns` + `count` + 64 sockets are held (the 64 are being told 503); past that a connection is closed without a word. A kept connection keeps its place while it is idle: with a small `max_conns` set a small `idle_ms`.
- **Memory of an HTTP/2 connection**, whatever its peer does (`h2.Options` `max_streams` 100, `window` 65535; `Limits.max_body` 8 MiB):
  - `serve_stream`: the windows are given back as `x.read()` hands bytes out, so what is unread is at most `window` a stream, `max_streams * window` (6.25 MiB) together, and the stream that is read goes on beside others that are not. A stream that was reset, or answered before its body ended, gives back what it held. `conn_window` is raised to `max_streams * window`: to hold less, lower those two.
  - `serve`, which reads bodies whole: a body goes past its first window only when its `content-length` (without one: `max_body`) fits in `2 * max_body` with those let in before it, so bodies take at most that and a window a stream (16 + 6.25 MiB), and one slow upload does not stop the next (two of the largest size that drip do: the others then wait at their first window). A body let in that brings nothing for `idle_ms` is reset (CANCEL).
  - Answers of `serve` that wait for the client's windows: no further handler is called while they are 8 MiB or more, the largest not counted, so one download nobody reads does not stop the rest. At most 8 MiB and the two largest answers wait.
  - Heads: `max_head` a stream.
  - `serve_stream`: a read or write that gets nowhere for `idle_ms` fails with `Net(Timeout)`, also when the client keeps the connection busy otherwise, and the stream is reset; the handlers of one connection run one after the other, so the next waits that long at most for each such wait.
- HTTP/1.1 reads the socket when the handler asks; `serve` holds one body (`max_body`) a connection.
- **Trailers of a request** (after a chunked body, or on HTTP/2): `req.trailers()` in `serve`, `x.trailers()` in `serve_stream` once `x.read()` said the end. They are a list of their own: `req.header(name)` never finds one, because a check of the head did not see it. At most 100 fields and 64 KiB (431). A field that must be in the head (RFC 9110 6.5.1: `Content-Length`, `Transfer-Encoding`, `Host`, `Authorization`, `Cookie`, `Content-Type`, `Cache-Control`, `If-*`, ...) or that is not a field refuses the request: 400 and the connection closes, on HTTP/2 the stream is reset (PROTOCOL_ERROR). In `serve_stream` that is an `Err` of `x.read()`.
- **Trailers of a response** a client received (HTTP/1.1 chunked, HTTP/2): `resp.trailers()`, apart from the headers in the same way; the same 100 fields and 64 KiB (`Err(Bad)` past them), and a field that may not be a trailer is dropped.
- A response in pieces is `x.stream(status, headers, |w| ..)` or `x.start` in `serve_stream`; `Response` stays plain data (a status, headers, bytes) and holds no closure.
- **A refusal reaches a slow client**: after a refusal (400, 408, 413, 414, 431, a GOAWAY with an error) or a last answer the server ends what it sends, then reads and drops what the peer still sends until the peer closes, is silent for 5 s, or 10 s or 16 MiB are over; then it closes. During `shutdown` it does not wait.
