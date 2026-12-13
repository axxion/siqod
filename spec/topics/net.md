# Topic: net, http, tls

All need `!net` (a `main` needs no effect list). Errors are `Res[_, net.Err]` / `http.Err`; a time limit fails with `net.Err.Timeout`.

- `std.net`: `connect(host,port)`, `listen(host,port)` -> `Res[_, net.Err]`; `c.read()` (`""` at the end), `read_all()`, `write(s)`, `read_line() -> Res[Opt[Str],_]` (without the newline, `none` at the end, buffered per connection, honours the time limit), `write_line(s)`, `read_bytes()`, `write_bytes(b)`, `close()`; `l.accept()`, `l.port()` (use port 0 to take a free one); `c.peer_addr() -> Opt[net.Addr]` (the other end; `a.text()`, none under `net.fake`); limits `connect_within(host,port,ms)` (the limit is shared by the addresses of the name: each gets the time left divided by those left, at least 250 ms; `net.connect_any(addrs,port,ms)` does it for a list), `c.with_timeout(ms)`, `l.with_timeout(ms)`. `c.write_parts([b1,b2])` (one write: a head and a body leave in one segment); `connect` and `accept` set TCP_NODELAY (`c.set_nodelay(false)` turns Nagle's algorithm back on); `net.listen_with(host,port,net.ListenOptions{backlog:1024,reuse_port:true})` (backlog 0: 128; `reuse_port`, Linux only: listeners of several threads share a port).
- `std.http`: `get(url)`, `post(url,text)`, `send(method,url,headers,bytes)` -> `Res[http.Response,_]` with `status`, `text()`, `body` (bytes), `header(k)`. `var c=http.client()` keeps connections alive: `c.get(url)`. `https` URLs work (TLS 1.3, system roots). The client's pool: `c.max_idle_per_host` (1), `c.max_idle` (32; the oldest kept connection is closed past either), `c.idle_ms` (3000; one kept longer is closed, not tried; the monotonic clock, so `--sim` drives it), the newest kept connection first, `c.kept()`, `c.retried` (a count); 0 is no limit. A request goes again, once, on a new connection only when it was on a kept one, the peer closed it before the first byte of the answer and the method is idempotent (GET, HEAD, OPTIONS, PUT, DELETE, TRACE); a POST or PATCH gets the error.
- Server: `http.listen(host,port)?.serve(|req| http.reply(200,text))` runs forever; `server.next(handler)` answers one exchange. `req.method`, `path`, `query`, `headers`, `text()`, `body`, `remote_addr()` (the client's socket address as `"1.2.3.4:5"` or `"[::1]:5"`, `""` for a request made by hand or over `net.fake`; also over HTTP/2 and for a WebSocket's request; kept as the pseudo header `:remote-addr`, which no client can send, so look at it behind a proxy with care). A `Request` (and a `Response`) is a plain struct: a test builds one, `http.Request { method: "GET", path: "/hi", query: "name=x", headers: [], body: "".to_bytes() }`, and calls the handler directly. `url.query(req.query)` gives `List[(Str,Str)]`. The handler may change `var`s of the function around it (a `Map` store, counters: `store.insert(k,v)`, `hits+=1`): a handler that does not wait runs to its end before the next request is served. It must not wait (no `http.get` or other `!net` call inside: E0485), and a handler kept elsewhere (stored, spawned) copies them (E0483): keep the state in a `Shared` then (`state.modify(|m| ...)`).
- `std.tls`: `tls.connect(host,port)` gives a `tls.Conn` used like `net.Conn`; `tls.accept(c,identity)` serves. `std.crypto`: `sha256`, `hmac`, `aead`, `x25519`, `ecdsa_verify`. Both are Siqod code, tested against OpenSSL, malformed inputs and timing, not audited: TLS 1.3 only (RFC 9846), no resumption. A transport closed without `close_notify` is `Err.Truncated` on `read` (also an `std.http` body that ends with the connection), not an end; a KeyUpdate starts before the record limit (`Options.record_limit`, 0: the cipher's); `user_canceled` is ignored. `X25519MLKEM768` goes first (`Options.pq`, `siq topic mlkem`). `std.url`, `std.base64`, `std.hash`, `std.compress` (`gzip`, `gunzip`, `zlib`, `unzlib`, `deflate`, `inflate` on `Bytes`; from outside: `inflate_max`, `gunzip_max`, `unzlib_max(data, max)`, `Err(TooBig)` past `max`).
- Names: `net.resolve(host)` reads the hosts file, then asks the system's DNS servers over UDP; a reply counts only from the address and port asked, with the random identifier and random-case question sent, and owners on a CNAME chain of at most 8; a cut reply is asked again over TCP. `net.resolve_via(net.Addr, host)` asks one server; `net.dns_reply_addresses(query, reply)` judges a reply for another transport. Names that become files: `siq topic paths`.
- Tests do not touch the network: `with net=net.fake(routes){...}`; under it `net.listen` is a loopback between the tasks of the program (`accept`, `connect`, `read_line`, `close`; nothing leaves the process), see `siq topic sim`.
- Limits, a graceful stop (`server.shutdown(ms)`), `Client.timeout` (30 s by default), streamed bodies (`serve_stream`) and what the server refuses are `siq topic httpserver`. HTTP/2 (`c.h2`, `http.get_h2`, `Server.h2()`, `send_all` with a stream per request) is `siq topic http2`. WebSocket (`std.ws`, client and server, `ws://` and `wss://`, also on the port of an HTTP server: `server.serve_upgrade`, `ws.serve_http`) is `siq topic ws`. UDP (`net.udp_bind`, `send_to`, `recv_from`, `connect`) is `siq topic udp`; games over it (channels, acks, encryption, a simulator) are `siq topic netplay`.

```siqod
use std.http
use std.json
use std.url
fn handle(req:http.Request)->http.Response{
match(req.method,req.path){
("GET","/")=>http.reply(200,"hello")
("GET","/hi")=>{
let name=url.query(req.query).filter(_.0=="name").map(_.1).first().unwrap_or("world")
http.reply(200,"hi, {name}")
}
("POST","/echo")=>match json.parse(req.text()){
ok(v)=>http.reply(200,json.print(v))
err(_)=>http.reply(400,"expected JSON")
}
_=>http.reply(404,"no {req.method} {req.path}")
}
}
fn main(){
match http.listen("127.0.0.1",8080){
ok(server)=>{
let _=server.serve(handle)
}
err(_)=>print("cannot listen")
}
}
```

```siqod
use std.http
fn fetch(url:Str)->Str!net{
match http.get(url){
ok(r)=>if r.status==200{r.text()}else{"status {r.status}"}
err(_)=>"failed"
}
}
```
- `tls.self_signed(host_names) -> Res[(cert_pem, key_pem), tls.Err]` (`!rand !time`; `self_signed_for(names, days)`, 365 days at first, valid from an hour ago): a P-256 key from the system's entropy and an X.509 v3 certificate (DNS names, IPv4 and IPv6 addresses, `*.x` wildcards; ECDSA with SHA-256; not a CA; serverAuth and clientAuth; key identifiers) for tests and local servers, never for production. `tls.identity(cert, key)` serves it; a client trusts it with `o.roots = tls.pem(cert, "CERTIFICATE")` (OpenSSL's strict verification and Python's `ssl` accept the PEM as a CA file). `Err(Cert(why))` for an empty list, more than 64 names, a name that is empty, not ASCII or not a name.
- The certificate chain of a TLS server (RFC 5280 6.1, RFC 8446 4.4.2): the server's certificate is first, the others may come in any order and with extra ones; a path to a root is searched through them (each used once, another candidate tried when one fails, so cross-signed intermediates work) and then checked from the root down. Checked: dates, the host name (a DNS name or address of the alternative name, which must be a host name: never the common name), serverAuth (or any purpose) in the extended key usage of the leaf and of every CA, a leaf that may sign and is not a CA, for each CA `cA`, `keyCertSign` and the path length (self-issued certificates are not counted; the root's length is), no known extension twice or malformed, no unknown critical one, no SHA-1 or MD5 signature (a root's own is not looked at), no RSA key under 2048 bits, no CA without a name, no name constraints in the leaf, a version 3 certificate for extensions, equal signature algorithms inside and outside, an empty extended key usage or a leading dot in a DNS constraint is malformed. A root must be valid now (an expired one is given up and another path tried) and must not forbid signing (cA false, or a key usage without `keyCertSign`). Name constraints, critical or not, the root's too: DNS names (a wildcard name is checked as every name it stands for), addresses, e-mail (a host, a `.domain`, a mailbox; also the address in the subject), URI hosts, directory names; a CA that is self-issued and not last is exempt; a kind that cannot be checked is refused. Certificate policies: the policy tree, mappings, `requireExplicitPolicy`, `inhibitPolicyMapping` and `inhibitAnyPolicy`, with any policy as the user's set. Not done: revocation (CRL, OCSP), the system's own verifier, names compared in canonical form (directory names fold case and spaces only). `compiler/tests/slow/tls_certpath.sq.in` holds the generated chains, each with the answer it must get (`SIQ_LIMBO_JSON` runs the x509-limbo corpus too, see `tls_limbo.sq.in`); a search stops after 40 signature checks.
- `e.is_fatal()` on `net.Err`, `ws.Err`, `http.Err`: whether a failure of `accept` ends the listener (`Timeout` and `Reset` do not). A loop `err(_) => break` around `accept` lets one stray connection stop a server (`siq topic ws2`).
