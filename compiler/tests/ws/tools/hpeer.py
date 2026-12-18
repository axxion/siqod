#!/usr/bin/env python3
"""A client for the one-port server of the std.ws tests (`src/hws.sq`: HTTP routes and WebSocket on one `http.Server`).

  hpeer.py PORT [ROOT]      runs every scenario against 127.0.0.1:PORT (TLS when ROOT names the certificate's root).

It writes the requests by hand and reads the answers with `peer.py`'s framing (an RFC 6455 peer written for the tests, which
shares nothing with std/ws.sq). One line `peer: ...` per observation; the output does not depend on timing or on TLS.
"""
import base64, os, socket, ssl, sys, threading, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from peer import Conn, MASK, accept_key, connect, frame, out, pattern, read_message, request, tag  # noqa: E402


def get(c, target, method="GET", body=None, extra=""):
    """One HTTP request on `c` and its answer: (status line, headers, body)."""
    head = "%s %s HTTP/1.1\r\nHost: localhost\r\n%s" % (method, target, extra)
    data = b""
    if body is not None:
        head += "Content-Length: %d\r\n" % len(body)
        data = body
    c.send((head + "\r\n").encode() + data)
    return answer(c)


def answer(c):
    line, hd = c.head()
    n = int(hd.get("content-length", ["0"])[0])
    return line, hd, c.take(n)


def ended(c):
    """Whether the server closes the connection (nothing more comes)."""
    c.s.settimeout(3)
    try:
        return "closed" if c.buf == b"" and c.s.recv(100) == b"" else "more data"
    except (OSError, ssl.SSLError):
        return "closed"


def upgrade(c, target="/chat", extra="", **kw):
    """The request for a WebSocket on `c` and the head of the answer: (status line, headers, key)."""
    req, key = request(target=target, extra=extra, **kw)
    c.send(req)
    line, hd = c.head()
    return line, hd, key


def good(line, hd, key):
    ok = line == "HTTP/1.1 101 Switching Protocols" and hd.get("sec-websocket-accept") == [accept_key(key)]
    return "101 ok" if ok else "BAD %s %s" % (line, hd)


def text_frame(s):
    return frame(1, s.encode(), mask=MASK)


def read_text(c):
    fin, op, p = c.read_frame(False)
    return op, p


def close_up(c, what):
    c.send(frame(8, b"\x03\xe8", mask=MASK))
    op, p = read_message(c, False)
    out(what, "closed with", op, list(p[:2]))


# ---------------------------------------------------------------- the scenarios
def s_routes(port, ctx):
    c = connect(port, ctx)
    for target, method, body in [("/hello", "GET", None), ("/echo?a=1", "POST", b"some body"), ("/missing", "GET", None), ("/ws", "GET", None), ("/hello", "GET", None)]:
        line, hd, b = get(c, target, method, body)
        out("route", method, target, line, b.decode())
    c.close()


def s_keepalive_then_upgrade(port, ctx):
    # Requests on one connection, then the same connection becomes a WebSocket.
    c = connect(port, ctx)
    out("keep-alive", get(c, "/hello")[0], get(c, "/echo", "POST", b"x" * 3000)[2].decode()[:20])
    out("keep-alive", good(*upgrade(c, "/chat?room=1", extra="Origin: http://any.test\r\nSec-WebSocket-Protocol: other, chat\r\n")))
    c.send(text_frame("after two requests"))
    out("keep-alive echo", read_text(c))
    c.send(frame(2, pattern(70000), mask=MASK))
    op, p = read_text(c)
    out("keep-alive binary", op, tag(p))
    close_up(c, "keep-alive")
    c.close()


def s_subprotocol_and_greeting(port, ctx):
    c = connect(port, ctx)
    line, hd, key = upgrade(c, "/greet/x?y=1", extra="Sec-WebSocket-Protocol: other, chat\r\n")
    out("greeting", good(line, hd, key), hd.get("sec-websocket-protocol"))
    out("greeting first message", read_text(c))
    close_up(c, "greeting")
    c.close()
    c = connect(port, ctx)
    line, hd, key = upgrade(c, "/greet")
    out("no subprotocol", good(line, hd, key), hd.get("sec-websocket-protocol"))
    out("no subprotocol first message", read_text(c))
    close_up(c, "no subprotocol")
    c.close()
    c = connect(port, ctx)
    line, hd, key = upgrade(c, "/nowhere")
    out("server closes", good(line, hd, key))
    op, p = read_message(c, False)
    out("server closes", op, list(p[:2]), p[2:].decode())
    c.close()


def s_pipelined(port, ctx):
    # Everything in one write: a request, the request for a WebSocket and then frames; no byte may be lost.
    c = connect(port, ctx)
    req, key = request(target="/chat")
    c.send(("GET /hello HTTP/1.1\r\nHost: localhost\r\n\r\n").encode() + req + text_frame("one") + frame(9, b"pp", mask=MASK) + text_frame("two") + frame(8, b"\x03\xe8", mask=MASK))
    out("pipelined", answer(c)[0])
    line, hd = c.head()
    out("pipelined", good(line, hd, key))
    seen = []
    while True:
        fin, op, p = c.read_frame(False)
        seen.append((op, p))
        if op == 8:
            break
    out("pipelined frames", seen)
    c.close()


def s_body_before_upgrade(port, ctx):
    # The request for a WebSocket carries a body, and the first frame is glued to it.
    c = connect(port, ctx)
    req, key = request(target="/chat", extra="Content-Length: 5\r\n")
    c.send(req + b"hello" + text_frame("after the body"))
    line, hd = c.head()
    out("body", good(line, hd, key))
    out("body echo", read_text(c))
    close_up(c, "body")
    c.close()


def s_dribble(port, ctx):
    # The request and the first frame in small pieces.
    c = connect(port, ctx)
    req, key = request(target="/chat?slow=1", extra="X-Pad: " + "p" * 300 + "\r\n")
    data = req + text_frame("dribbled")
    for i in range(0, len(data), 13):
        c.send(data[i:i + 13])
        time.sleep(0.002)
    line, hd = c.head()
    out("dribble", good(line, hd, key))
    out("dribble echo", read_text(c))
    close_up(c, "dribble")
    c.close()


def s_refused(port, ctx):
    k = base64.b64encode(b"0123456789abcdef").decode()
    cases = [
        ("no key", dict(skip=("key",))),
        ("bad key", dict(key="!!not base64!!")),
        ("short key", dict(key=base64.b64encode(b"short").decode())),
        ("duplicate key", dict(extra="Sec-WebSocket-Key: %s\r\n" % k)),
        ("no version", dict(skip=("version",))),
        ("old version", dict(version="12")),
        ("duplicate version", dict(extra="Sec-WebSocket-Version: 13\r\n")),
        ("wrong method", dict(method="POST")),
        ("no Connection", dict(skip=("connection",))),
        ("Connection: keep-alive", dict(connection="keep-alive")),
        ("HTTP/1.0", dict(http="HTTP/1.0")),
        ("no Host", dict(skip=("host",))),
        ("two Hosts", dict(extra="Host: other\r\n")),
        ("Host with a space", dict(host="a b")),
        ("Host with userinfo", dict(host="a@b")),
        ("Host of two values", dict(host="a, b")),
    ]
    for name, kw in cases:
        c = connect(port, ctx)
        req, key = request(target="/chat", **kw)
        c.send(req)
        line, hd, body = answer(c)
        extra = [hd[h] for h in ("sec-websocket-version", "allow") if h in hd]
        out("refused", name, line, extra, body.decode().strip(), ended(c))
        c.close()
    # A request for a WebSocket that is no upgrade at all is the routes' business.
    c = connect(port, ctx)
    line, hd, body = get(c, "/ws")
    out("not an upgrade", line, body.decode())
    out("not an upgrade", get(c, "/hello")[0])
    c.close()
    # After a refusal the server still serves others.
    c = connect(port, ctx)
    out("after the refusals", get(c, "/hello")[0])
    c.close()


def s_many_at_once(port, ctx):
    results = {}

    def ws_client(i):
        c = connect(port, ctx)
        line, hd, key = upgrade(c, "/chat?n=%d" % i)
        r = [good(line, hd, key)]
        for j in range(20):
            c.send(text_frame("m%d.%d" % (i, j)))
            r.append(read_text(c)[1].decode())
        c.send(frame(8, b"\x03\xe8", mask=MASK))
        r.append(read_message(c, False)[0])
        c.close()
        results["ws%d" % i] = r == [r[0]] + ["m%d.%d" % (i, j) for j in range(20)] + [8] and r[0] == "101 ok"

    def http_client(i):
        c = connect(port, ctx)
        results["http%d" % i] = all(get(c, "/hello")[2] == b"hello" for _ in range(15))
        c.close()

    threads = [threading.Thread(target=ws_client, args=(i,)) for i in range(6)] + [threading.Thread(target=http_client, args=(i,)) for i in range(6)]
    for t in threads:
        t.start()
    for t in threads:
        t.join(60)
    out("at once", sorted(results.items()))


def s_quit(port, ctx):
    c = connect(port, ctx)
    out("quit", get(c, "/quit")[2].decode())
    c.close()


def client(port, root=None):
    ctx = None
    if root:
        ctx = ssl.create_default_context(cafile=root)
        ctx.verify_flags &= ~getattr(ssl, "VERIFY_X509_STRICT", 0)
    for f in (s_routes, s_keepalive_then_upgrade, s_subprotocol_and_greeting, s_pipelined, s_body_before_upgrade, s_dribble, s_refused, s_many_at_once, s_quit):
        f(port, ctx)


if __name__ == "__main__":
    client(int(sys.argv[1]), *(sys.argv[2:3]))
