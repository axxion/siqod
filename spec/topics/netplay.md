# Topic: netplay (std.netplay: real-time games over UDP)

A connection over datagrams with a handshake that resists spoofed addresses, channels, acknowledgements, retransmission, fragmentation, a bandwidth budget and optional encryption. Call `poll(now)` once per frame, `send(channel, bytes)` any time, and read the events `poll` returns. `!net`; not on `--target wasm` over UDP (E0218), but the simulator runs everywhere.

```siqod
fn host(port:Int)->Res[(),net.Err]!net!time!stdio{
let t=netplay.udp("0.0.0.0:{port}")?
var server=netplay.listen(t,netplay.config())
for _frame in 0..600{
for e in server.poll_now(){
match e{
Connected(id)=>print("{id} joined")
Message(id,channel,data)=>{
let _queued=server.send(id,channel,data)
}
Reconnected(_)|Disconnected(_,_)=>{}
}
}
time.sleep(time.Duration.from_millis(16))
}
ok(())
}
fn join(to:net.Addr)->Res[(),net.Err]!net{
let t=netplay.udp("0.0.0.0:0")?
var client=netplay.connect(t,to,netplay.config())
for e in client.poll_now(){
match e{
Connected(_)=>{
let _queued=client.send(netplay.RELIABLE,"hello".to_bytes())
}
Message(_,_,_)|Reconnected(_)|Disconnected(_,_)=>{}
}
}
ok(())
}
```

- `netplay.connect(transport, server_addr, cfg) -> Client[T]`, `netplay.listen(transport, cfg) -> Server[T]`; `T` is a `Transport`: `netplay.udp("0.0.0.0:7777")` (UDP) or `netplay.sim(cfg).endpoint(addr)` (the simulator). `netplay.config()` is `Config` with defaults; change the fields (`var c = netplay.config(); c.encrypt = true`): `protocol` (another number is another game: its datagrams are dropped), `channels`, `mtu` 1200, `encrypt`, `require_encrypt`, `psk`, `timeout_ms` 5000, `keepalive_ms`, `connect_timeout_ms`, `max_clients` 32, `send_rate` bytes a second, `max_message` 1 MiB, `reconnect_ms`, `token`.
- `poll(now)` (milliseconds on any monotonic clock; `poll_now()` uses the transport's) reads what arrived, runs the timers, sends what is queued and returns `List[Event]`: `Connected(id)`, `Reconnected(id)`, `Disconnected(id, Reason)` (`Closed`, `Timeout`, `Full`, `Refused`, `ConnectFailed`, `Local`, `Replaced`), `Message(id, channel, bytes)`. `id` is the client's number on a server (stable for a player) and our own on a client.
- Channels (`Config.channels`, three by default: `netplay.RELIABLE` 0, `UNORDERED` 1, `SEQUENCED` 2): `Kind.Ordered` every message, in order; `Unordered` every message, as soon as whole; `Sequenced` may be lost, never delivers one older than one delivered (state snapshots). `send` gives `Err(NotConnected | BadChannel | TooBig | QueueFull)`; reliable messages of any size up to `max_message` are cut into pieces and put together; a sequenced message must fit in one datagram.
- Server: `send(id, ch, bytes)`, `broadcast(ch, bytes)`, `disconnect(id)`, `clients()`, `addr_of(id)`, `stats(id)`. Client: `is_connected()`, `id()`, `token()`, `stats()`, `disconnect()`. `Stats`: `rtt_ms`, `loss_pct`, `bytes_sent`, `in_flight`, `cwnd`, `queued`, ... A client that lost its connection reconnects as the same player with `cfg.token = old.token()`: the server answers `Reconnected(id)`.
- The handshake is a challenge: a request is 417 bytes and the answer 58, the cookie is bound to the sender's address, so a forged address gets nothing; a datagram has the protocol number and a CRC-32, or when encrypted (X25519 key exchange, ChaCha20-Poly1305, a counter per datagram and a replay window) a tag. Without `psk` the key exchange does not authenticate the server (a man in the middle can sit between); with the same `psk` on both sides it does.
- Tests: `netplay.sim(cfg)` is a deterministic network (`latency_ms`, `jitter_ms`, `loss_permille`, `dup_permille`, `reorder_permille`, `bandwidth`, `seed`) on a virtual clock you move with `advance(ms)`: the same seed gives the same `trace()` on every target, and `inject(from, to, bytes)` and `record(true)` forge and capture datagrams. Frame numbers, input delay and rollback are the game's: send them as bytes.
- `Transport` (`send_to`, `recv_from`, `now`, `random`) is a trait, so a platform's own sockets plug in: `steam.net(backend, channel)` is Steam's peer-to-peer messages (`siq topic steam`).
