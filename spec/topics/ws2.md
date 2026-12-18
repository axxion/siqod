# Topic: ws2 (std.ws: serving safely, split connections, broadcast)

`siq topic ws` has the basics. This sheet is for a server or a chat client whose connections read and write at the same time.

## Serve: the loop that does not die

`ws.serve(host, port, handler)` and `srv.serve(handler)` run `handler(conn)` in a task per connection and return only when the listener fails: a client that is not a WebSocket one, a bad TLS hello, a peer that goes away mid-handshake costs one task and is dropped. `srv.serve_with(handler, |e| log(e))` also reports each refused connection. A failure of `accept` that may pass (too many open files) is tried again for five seconds. Stop from another task: `srv.close()` (serve returns when its handlers have) or `srv.shutdown(grace_ms)` (waits for the handlers up to `grace_ms`, answers how many are left; `srv.connections()` counts them).

Writing the loop yourself: `accept` gives `Err` for a stray TCP connection, so `err(_) => break` stops the whole server. Use `e.is_fatal()` (`ws.Err`, `http.Err`, `net.Err`): true only for a listener failure (closed, in use, unusable); `Handshake`, `Tls`, `Net(Timeout)` and `Net(Reset)` are one connection's. `http.Server.serve` and `ws.Server.serve` already work this way; the same trap is a loop around `http.Server.next`.

```siqod
use std.ws
fn once(srv:ws.Server)!net{
loop{
match srv.accept(){
ok(c)=>{
var w=c
let _s=w.send_text("hi")
let _c=w.close(1000,"")
}
err(e)=>{
if e.is_fatal(){
break
}
}
}
}
}
```

## Split: one task reads, another writes

`let (reader, writer) = conn.split()?` moves the connection (it cannot be used after; in a handler write `var c2=conn` first) and gives two `Send` halves, for `ws://` and `wss://` (not a stream of an HTTP/2 connection: `Err(Unsupported)`).

- `Reader`: `recv()`, `with_timeout`, `with_max_size`, `close(code, reason)`, `abort()`, `is_closed()`. Pings are answered, the peer's close is echoed, fragments are joined: all in `recv`, and the fragment state is the reader's.
- `Writer`: `send_text`, `send_binary`, `send_fragments`, `ping`, `pong`, `with_fragment_size`, `with_timeout`, `close(code, reason)`, `abort()`, `is_closed()`. A copy is another handle to the same writer: tasks may share it, each message goes out whole (one lock per message, taken by yielding, never while the socket is waited for in the reader).
- Close: `writer.close` sends the close frame and returns; the reader's `recv` then gives the peer's close and ends the socket, so keep reading (a peer that never answers is cut by the reader's time limit, 5 s without one). `reader.close` does the whole handshake. `abort` from either half ends the connection and the other half gets `Err(Closed)`. After the peer's close, or after any close, a send gives `Err(Closed)`.
- TLS: both halves share one session behind a lock held only to seal or open a record, so a KeyUpdate the reader answers and the writer's records leave in order.

```siqod
use std.ws
use std.task
fn chat(conn:ws.Conn,out:task.Channel[Str])!net!async{
let mine=conn
match mine.split(){
ok((r,w))=>{
task.scope(|s|{
s.spawn(||{
var x=w
loop{
match out.recv(){
some(t)=>{
if x.send_text(t).is_err(){
break
}
}
none=>break
}
}
})
var y=r
loop{
match y.recv(){
ok(ws.Msg.Text(t))=>out.send("said {t}")
ok(ws.Msg.Close(_c,_r))=>break
ok(_)=>{}
err(_)=>break
}
}
out.close()
})
}
err(_)=>{}
}
}
```

## Broadcast with bounded queues

`task.hub(cap, policy)` is one publisher and many subscribers, each with a queue of at most `cap` values: `hub.publish(v)` never waits, so a subscriber that does not read cannot stall the publisher or the others, and memory is `cap` values each. `hub.subscribe()` gives a `task.Sub`: `recv()` (waits; `none` when the hub closed and the queue is empty, after `leave()`, or when cut off), `dropped()`, `was_slow()`, `queued()`, `leave()`. `hub.close()`, `hub.subscribers()`.

Policy `task.Slow.DropOldest` drops the oldest queued value (counted in `dropped()`): for state that newer state replaces. `task.Slow.Disconnect` empties the queue, ends the subscription and `publish` counts it in its answer: for a chat, where silently losing a line is worse than a reconnect. `ws.forward(sub, writer)` sends each text and, for a subscriber that was cut off, closes with 1008 `"too slow"` (policy violation: the client does not keep up with what it asked for; 1013 would invite a retry that meets the same queue).

```siqod
use std.task
fn demo()->Int{
let h:task.Hub[Str]=task.hub(2,task.Slow.Disconnect)
let sub=h.subscribe()
let _a=h.publish("a")
let _b=h.publish("b")
let cut=h.publish("c")
cut+(if sub.was_slow(){10}else{0})
}
```

## Tests

`net.fake` gives a loopback inside the process, so split halves, `serve` and a hub run in `siq test` with no ports. Suite: `compiler/tests/relay_gaps.rs`.
