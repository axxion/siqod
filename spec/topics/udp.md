# Topic: udp (public UDP in std.net)

Datagrams to and from any address: unreliable (lost, duplicated, reordered), unconnected, `!net`. For games over them, with channels, acknowledgements and encryption, see `siq topic netplay`.

```siqod
fn ping(to:Str)->Res[Str,net.Err]!net{
let sock=net.udp_bind("0.0.0.0:0")?
let peer=net.addr(to).ok_or(net.Err.BadAddr(to))?
sock.send_to(peer,"ping".to_bytes())?
let(data,from)=sock.recv_from_within(500)?
sock.close()
ok("{data.text().unwrap_or("?")} from {from.text()}")
}
fn serve_once(port:Int)->Res[(),net.Err]!net{
let sock=net.udp_bind(":{port}")?
let(data,from)=sock.recv_from()?
sock.send_to(from,data)
}
```

- `net.udp_bind(addr)` binds `"0.0.0.0:7777"`, `":7777"` (every IPv4 interface), `"[::]:7777"` (IPv6; whether it also takes IPv4 is the system's choice, Windows: no) or port 0 for any free port; `Err(InUse)` when taken, `BadAddr(text)` when the text is not an address. The socket's family is its address's. `net.udp_bind_shared(addr)` lets other sockets bind the same port (LAN discovery: every program listens on one port).
- `net.addr("1.2.3.4:80")` and `"[::1]:80"` give `Opt[net.Addr]` (`host`, `port`, `text()`; digits only: `net.resolve(name)` first); the host is written in its plain form, so equal addresses are `==`.
- `sock.send_to(addr, bytes)` waits only while the system's buffer is full. `sock.recv_from() -> Res[(Bytes, net.Addr), net.Err]` waits for a datagram and lets the other tasks run; `try_recv_from() -> Res[Opt[(Bytes, Addr)], _]` never waits; `recv_from_within(ms)` and `with_timeout(ms)` fail with `Err(Timeout)`. A datagram bigger than `with_max_size(n)` (2048 at first) is dropped.
- `sock.local_addr()` (the port chosen for port 0), `close()`.
- Connected: `let c=sock.connect(addr)` (a value, like `with_timeout`) makes `c.send(bytes)` go to `addr` and `c.recv() -> Res[Bytes, _]`, `c.try_recv()` hand out only what `addr` sent: datagrams from other addresses are dropped, the same on every system (the filter is the library's). `c.peer()`, `c.disconnect()`; `send`, `recv` before `connect` give `Err(BadAddr)`. An ICMP "port unreachable" from a peer that is gone is no error on any system: sending works and `recv` times out.
- LAN: `set_broadcast(true)` then send to `"255.255.255.255:port"`; `join_multicast("239.255.42.99")` (`"ff02::1234"` on an IPv6 socket), `leave_multicast`, `set_multicast_loop(on)`, `set_multicast_ttl(n)` use the default interface. What the network lets through (and whether a socket hears its own host's broadcast) depends on the system; nothing here fails the program.
- Windows, Linux (also Android) and macOS (also iOS), natively and in the interpreter (`siq run`). Not on `--target wasm` (E0218; browsers get WebRTC data channels later).
- Tests: `with net=net.fake([]){...}` joins the program's sockets on loopback and wildcard addresses (other addresses cannot be bound). A datagram to a port nobody has is dropped without an error; a queue holds 256 datagrams or about 65536 bytes, then drops the new ones; delivery is in order. `net.resolve_via` asks a server that is such a socket (none: `NotFound` after 2 s). Ports follow Linux (the wildcard and `127.0.0.1` of one port are `InUse`; `::` takes IPv4). Broadcast, multicast and `udp_bind_shared` are `Err(Unsupported)`.
- Under `siq test --sim` (not `@sim(clean)`) the seed loses datagrams, delivers some twice and delays some by up to 50 ms, so later ones overtake them: a protocol needs a retry, a receive time limit and a check for copies.
- `std.netplay`'s simulator has its own settings for delay and loss (`siq topic netplay`).
