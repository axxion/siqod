# Topic: http2 (HTTP/2 in std.http, over std.h2 and std.hpack)

`std.http` speaks HTTP/2 (RFC 9113) on top of `std.net` and `std.tls`, written in Siqod. The names of `std.http` stay: the client picks the protocol, a server turns HTTP/2 on. Errors are `http.Err` (`Bad("HTTP/2: ...")` for a connection or stream that failed). `!net`.

```siqod
use std.http
fn fetch_all(host:Str)->List[Str]!net{
// One connection, all four requests in flight at once (a stream each); the answers come in the order of the list.
var c=http.client()
c.h2=http.H2Mode.Only
let got=c.send_all(["a","b","c","d"].map(|p|http.call_get("https://{host}/{p}")))
c.close()
got.map(|r|match r{
ok(x)=>"{x.status} {x.body.len()}"
err(e)=>"{e}"
})
}
fn serve()->http.Err!net!async{
// `h2()`: an https server offers `h2` by ALPN (`http/1.1` stays), a plain one takes the preface (h2c).
match http.listen("127.0.0.1",8080){
ok(s)=>s.h2().serve(|req|http.reply(200,"hi {req.path}"))
err(e)=>e
}
}
```

- Client: `http.client()` has `h2: http.H2Mode`: `Auto` (the default: `https` offers `h2` and `http/1.1`, the server picks; `http` is HTTP/1.1), `Off`, `Only` (`https` offers `h2` alone, `http` is h2c with prior knowledge). `c.protocol(url)` says what the kept connection speaks (`"h2"`, `"http/1.1"`, `""`). `http.get_h2(url)`, `http.post_h2(url,body)`, `http.send_h2(m,url,headers,body)` use one connection each, HTTP/2 only. `c.send_all(calls)` and `http.get_all(urls)` group the calls by server, put each group on one connection and, when it is HTTP/2, open a stream per call as the server's `MAX_CONCURRENT_STREAMS` allows. Several tasks (`par_map`) each use a client of their own; one connection is one task's.
- Server: `Server.h2()` (and `with_h2_options(h2.options())`: streams, windows, frame size, header list, table, body limit). A handler runs when its request is whole, on the task of the connection, so a slow one holds up the other streams of that connection only. `Server.next` answers one request then ends the connection with GOAWAY.
- Fields: names go out in lowercase, `Host` becomes `:authority` (and comes back as `host` in `req.headers`), connection-specific fields (`Connection`, `Keep-Alive`, `Transfer-Encoding`, `Upgrade`) are dropped, `content-length` is added. A body is sent as DATA frames as the windows (connection and stream, `WINDOW_UPDATE`) allow.
- The state machine alone (`std.h2`, no socket, also on `wasm`): `h2.client(h2.options())` / `h2.server(..)` give a `Core`: `feed(bytes)` returns events (`Headers`, `Data`, `Reset`, `GoAway`, `Pong`, `Acked`) or the connection error (`h2.Err{code,why}`, GOAWAY already queued); `take()` is what to write; `open(fields,end)` (client), `headers(sid,fields,end)`, `data(sid,bytes,end)`, `reset`, `ping`, `goaway`. Frames: `h2.parse_frame(bytes,at,max)`, `h2.encode_frame(kind,flags,stream,payload)`.
- HPACK (`std.hpack`, RFC 7541): `hpack.encoder(size)` (`.huffman`, `.index`, `.never`: names written never-indexed, `authorization` at first; `encode(fields)`; `set_limit(n)` writes the size update), `hpack.decoder(table_limit,max_list)` (`decode`, `decode_marked` with the never-indexed mark), `hpack.encode_int`, `hpack.decode_int`, `hpack.huffman_encode`, `hpack.huffman_decode`. A bad block is `hpack.Err` (`Truncated`, `BadIndex`, `BadInteger`, `BadHuffman`, `TooBig`, `BadSize`), never a trap.
- Limits (from `h2.options()`): 100 streams the peer may open (more are refused with REFUSED_STREAM), frames of 16384 (a longer frame is FRAME_SIZE_ERROR from its head, the payload is not waited for), a header block and list of 64 KiB (ENHANCE_YOUR_CALM past it), a table of 4096, bodies of 64 MiB (the stream is reset past it), at most 1000 CONTINUATION frames in a block, a connection that sends 10000 frames of nothing (empty DATA, PING, SETTINGS, PRIORITY, RST_STREAM) in a row is ended. PRIORITY is read and ignored, push is refused (`ENABLE_PUSH` 0, PUSH_PROMISE is a PROTOCOL_ERROR).
- Not done: a connection shared by several tasks at once, handlers that run at the same time on one connection, push, Upgrade from HTTP/1.1 (`h2c` upgrade), extended CONNECT (RFC 8441), trailers sent by a handler (read trailers are dropped), a retry of requests the server did not handle after GOAWAY.
- Checked against node's `http2` as client and server (h2c and TLS), the examples of RFC 7541 appendix C and a Python HPACK (`compiler/tests/h2`), fuzzed.
