#!/usr/bin/env python3
"""An independent RFC 6455 peer for the std.ws tests: written from the RFC, sharing nothing with std/ws.sq.

  peer.py serve COUNT [CERT KEY]   a server on 127.0.0.1:0 (prints `port N`); answers COUNT connections one after the
                                   other, each as its path says (see SERVE); `peer:` lines say what it saw.
  peer.py client PORT [ROOT]       a client that runs every scenario of CLIENT against a std.ws server on PORT.

Output is deterministic: lines `peer: ...`, one per observation. No third-party packages.
"""
import base64, hashlib, socket, ssl, struct, sys, time, zlib

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def out(*a):
    print("peer:", *a, flush=True)


def accept_key(key):
    return base64.b64encode(hashlib.sha1((key + GUID).encode()).digest()).decode()


def tag(b):
    return "%d/%08x" % (len(b), zlib.crc32(b))


def pattern(n, seed=7):
    return bytes((i * 31 + seed + (i >> 8)) & 255 for i in range(n))


# ---------------------------------------------------------------- frames
def frame(op, payload=b"", fin=True, mask=None, rsv=0, form=None):
    """A frame. `form` forces the length encoding (7, 16 or 64) even when it is not the shortest."""
    n = len(payload)
    b0 = (0x80 if fin else 0) | (rsv << 4) | op
    m = 0x80 if mask is not None else 0
    if form is None:
        form = 7 if n < 126 else 16 if n < 65536 else 64
    if form == 7:
        head = bytes([b0, m | n])
    elif form == 16:
        head = bytes([b0, m | 126]) + struct.pack(">H", n)
    else:
        head = bytes([b0, m | 127]) + struct.pack(">Q", n)
    if mask is not None:
        return head + mask + bytes(c ^ mask[i & 3] for i, c in enumerate(payload))
    return head + payload


def raw_len64(b0, length, mask=None):
    """The head of a frame that declares `length` bytes (nothing follows)."""
    m = 0x80 if mask is not None else 0
    return bytes([b0, m | 127]) + struct.pack(">Q", length) + (mask or b"")


class Conn:
    def __init__(self, s):
        self.s = s
        self.buf = b""

    def need(self, n):
        while len(self.buf) < n:
            d = self.s.recv(65536)
            if not d:
                raise EOFError
            self.buf += d

    def take(self, n):
        self.need(n)
        r, self.buf = self.buf[:n], self.buf[n:]
        return r

    def head(self):
        while b"\r\n\r\n" not in self.buf:
            d = self.s.recv(65536)
            if not d:
                raise EOFError
            self.buf += d
        i = self.buf.index(b"\r\n\r\n")
        h, self.buf = self.buf[:i].decode("latin-1"), self.buf[i + 4:]
        lines = h.split("\r\n")
        hd = {}
        for l in lines[1:]:
            k, v = l.split(":", 1)
            hd.setdefault(k.strip().lower(), []).append(v.strip())
        return lines[0], hd

    def send(self, b):
        self.s.sendall(b)

    def read_frame(self, expect_masked):
        h = self.take(2)
        fin, rsv, op = h[0] >> 7, (h[0] >> 4) & 7, h[0] & 15
        masked, n = h[1] >> 7, h[1] & 127
        assert masked == expect_masked, "mask bit"
        assert rsv == 0, "rsv"
        if n == 126:
            n = struct.unpack(">H", self.take(2))[0]
        elif n == 127:
            n = struct.unpack(">Q", self.take(8))[0]
        key = self.take(4) if masked else None
        p = self.take(n)
        if key:
            p = bytes(c ^ key[i & 3] for i, c in enumerate(p))
        return bool(fin), op, p

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


def read_message(c, expect_masked, on_control=None):
    """The next whole message (op, payload) or a close (8, payload); control frames go to `on_control`."""
    op0, parts = None, []
    while True:
        fin, op, p = c.read_frame(expect_masked)
        if op >= 8:
            if on_control:
                on_control(op, p)
            if op == 8:
                return 8, p
            continue
        if op0 is None:
            assert op in (1, 2)
            op0 = op
        else:
            assert op == 0
        parts.append(p)
        if fin:
            return op0, b"".join(parts)


def close_text(p):
    if not p:
        return "close none"
    return "close %d %r" % (struct.unpack(">H", p[:2])[0], p[2:].decode())


# ---------------------------------------------------------------- server side: what Siqod's client meets
def reply101(c, key, extra=""):
    c.send(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            "Sec-WebSocket-Accept: %s\r\n%s\r\n" % (accept_key(key), extra)).encode())


def expect_client_close(c, label):
    """After a violation: what the client does (a close frame with its code, then the end of the stream)."""
    try:
        fin, op, p = c.read_frame(True)
        if op == 8:
            out(label, "client", close_text(p))
            c.send(frame(8, p[:2]))
        else:
            out(label, "client sent op", op)
    except EOFError:
        out(label, "client closed without a close frame")
    except AssertionError as e:
        out(label, "client frame wrong:", e)
    c.s.settimeout(2)
    try:
        while c.s.recv(4096):
            pass
        out(label, "then end of stream")
    except (socket.timeout, OSError):
        out(label, "then no end of stream")


BAD = {
    # name: the bytes the server sends after the handshake
    "masked": lambda: frame(1, b"hi", mask=b"\x01\x02\x03\x04"),
    "rsv1": lambda: frame(1, b"hi", rsv=4),
    "rsv3": lambda: frame(1, b"hi", rsv=1),
    "opcode3": lambda: frame(3, b"x"),
    "opcode11": lambda: frame(11, b""),
    "ping_fragmented": lambda: frame(9, b"x", fin=False),
    "ping_126": lambda: frame(9, b"x" * 126),
    "cont_first": lambda: frame(0, b"x"),
    "new_in_fragment": lambda: frame(1, b"a", fin=False) + frame(2, b"b"),
    "nonminimal16": lambda: frame(1, b"abc", form=16),
    "nonminimal64": lambda: frame(1, b"abc", form=64),
    "top_bit": lambda: raw_len64(0x82, 1 << 63),
    "huge": lambda: raw_len64(0x82, 1 << 40),
    "bad_utf8": lambda: frame(1, b"ab\xff"),
    "bad_utf8_overlong": lambda: frame(1, b"\xc0\x80"),
    "bad_utf8_surrogate": lambda: frame(1, b"\xed\xa0\x80"),
    "bad_utf8_fast": lambda: frame(1, b"\xe0\x80", fin=False),
    "bad_utf8_cut": lambda: frame(1, b"ok\xe2\x82", fin=True),
    "close_1": lambda: frame(8, b"\x03"),
    "close_1005": lambda: frame(8, struct.pack(">H", 1005)),
    "close_999": lambda: frame(8, struct.pack(">H", 999)),
    "close_bad_reason": lambda: frame(8, struct.pack(">H", 1000) + b"\xff"),
    "truncated": lambda: frame(2, b"x" * 100)[:50],
}


def serve_conn(c, path):
    line, hd = c.head()
    key = hd["sec-websocket-key"][0]
    name = path
    if name.startswith("/bad/"):
        reply101(c, key)
        b = BAD[name[5:]]()
        c.send(b)
        if name[5:] == "truncated":
            c.s.shutdown(socket.SHUT_WR)
            c.s.settimeout(2)
            try:
                while c.s.recv(4096):
                    pass
            except OSError:
                pass
            out(name, "client saw the stream end")
            return
        expect_client_close(c, name)
        return
    if name == "/hs/accept":
        c.send(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                "Sec-WebSocket-Accept: %s\r\n\r\n" % accept_key(key + "x")).encode())
        out(name, "sent a wrong accept")
        return
    if name == "/hs/404":
        c.send(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
        out(name, "sent 404")
        return
    if name == "/hs/noupgrade":
        c.send(("HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: %s\r\n\r\n" % accept_key(key)).encode())
        out(name, "sent no Upgrade header")
        return
    if name == "/hs/extension":
        reply101(c, key, "Sec-WebSocket-Extensions: permessage-deflate\r\n")
        out(name, "chose an extension")
        return
    if name == "/hs/proto":
        reply101(c, key, "Sec-WebSocket-Protocol: nothing-offered\r\n")
        out(name, "chose a subprotocol not offered")
        return
    if name == "/hs/http10":
        c.send(b"HTTP/1.0 101 Switching Protocols\r\n\r\n")
        out(name, "sent HTTP/1.0")
        return
    if name == "/hs/long":
        c.send(b"HTTP/1.1 101 Switching Protocols\r\n" + b"X-Pad: " + b"a" * 20000 + b"\r\n\r\n")
        out(name, "sent a head of 20 KB")
        return
    if name == "/hs/split":
        # The answer in three pieces, the frame glued to the head.
        ans = ("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
               "Sec-WebSocket-Accept: %s\r\n\r\n" % accept_key(key)).encode()
        c.send(ans[:10])
        time.sleep(0.05)
        c.send(ans[10:60])
        time.sleep(0.05)
        c.send(ans[60:] + frame(1, b"glued"))
        fin, op, p = c.read_frame(True)
        out(name, "got", op, p)
        c.send(frame(8, struct.pack(">H", 1000)))
        c.s.settimeout(2)
        try:
            read_message(c, True)
        except Exception:
            pass
        return
    if name == "/proto":
        offered = [x.strip() for v in hd.get("sec-websocket-protocol", []) for x in v.split(",")]
        out(name, "offered", offered)
        pick = offered[-1]
        reply101(c, key, "Sec-WebSocket-Protocol: %s\r\n" % pick)
        fin, op, p = c.read_frame(True)
        c.send(frame(8, struct.pack(">H", 1000)))
        out(name, close_text(p))
        return
    reply101(c, key)
    if name == "/echo":
        pongs = []

        def ctl(op, p):
            if op == 9:
                out(name, "ping", tag(p))
                c.send(frame(10, p))
            elif op == 10:
                out(name, "pong", tag(p))

        while True:
            op, p = read_message(c, True, ctl)
            if op == 8:
                out(name, close_text(p))
                c.send(frame(8, p[:2]))
                break
            if op == 1:
                p.decode("utf-8")
            out(name, "text" if op == 1 else "binary", tag(p))
            c.send(frame(op, p))
        c.s.settimeout(2)
        try:
            c.s.recv(1)
        except OSError:
            pass
        return
    if name == "/script":
        c.send(frame(1, b"frag", fin=False))
        c.send(frame(9, b"pp"))
        c.send(frame(0, "mé".encode()[:2], fin=False))
        c.send(frame(0, "mé".encode()[2:] + b"nts", fin=True))
        c.send(frame(2, b"", fin=False))
        c.send(frame(0, b"\x01\x02", fin=False))
        c.send(frame(10, b"unasked"))
        c.send(frame(0, b"\x03", fin=True))
        c.send(frame(1, b""))
        c.send(frame(2, pattern(125)))
        c.send(frame(2, pattern(126)))
        c.send(frame(2, pattern(65535)))
        c.send(frame(2, pattern(65536)))
        c.send(frame(2, pattern(70000), form=64))
        c.send(frame(1, "☃ snow".encode()))
        c.send(frame(8, struct.pack(">H", 4001) + b"later"))
        pending = 0
        while True:
            fin, op, p = c.read_frame(True)
            if op == 10:
                out(name, "pong", tag(p))
            elif op == 8:
                out(name, close_text(p))
                break
        return
    if name == "/silent":
        # Nothing for 300 ms, then half a frame, a pause, the rest.
        time.sleep(0.4)
        f = frame(1, b"late")
        c.send(f[:3])
        time.sleep(0.4)
        c.send(f[3:])
        fin, op, p = c.read_frame(True)
        out(name, close_text(p))
        c.send(frame(8, p))
        return
    if name == "/slow":
        f = frame(2, pattern(300)) + frame(1, b"after")
        for i in range(0, len(f), 7):
            c.send(f[i:i + 7])
            time.sleep(0.002)
        fin, op, p = c.read_frame(True)
        out(name, close_text(p))
        c.send(frame(8, p))
        return
    if name == "/closer":
        # The server closes first: the client must answer with the same code and the stream must end.
        c.send(frame(8, struct.pack(">H", 3000) + b"going"))
        fin, op, p = c.read_frame(True)
        out(name, close_text(p))
        c.s.settimeout(2)
        try:
            out(name, "end of stream", c.s.recv(1) == b"")
        except OSError:
            out(name, "reset")
        return
    if name == "/drop":
        c.s.close()
        out(name, "dropped the connection after the handshake")
        return
    raise SystemExit("unknown path " + name)


def serve(count, cert=None, key=None):
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", 0))
    srv.listen(8)
    print("port", srv.getsockname()[1], flush=True)
    ctx = None
    if cert:
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(cert, key)
    srv.settimeout(120)
    for _ in range(count):
        s, _a = srv.accept()
        s.settimeout(10)
        if ctx:
            s = ctx.wrap_socket(s, server_side=True)
        c = Conn(s)
        try:
            line, hd = c.head()
            words = line.split(" ")
            c.buf = (line + "\r\n" + "".join("%s: %s\r\n" % (k, v[0]) for k, v in hd.items()) + "\r\n").encode("latin-1") + c.buf
            serve_conn(c, words[1])
        except (EOFError, ConnectionError, socket.timeout, ssl.SSLError) as e:
            out(words[1] if "words" in dir() else "?", "connection ended:", type(e).__name__)
        finally:
            c.close()


# ---------------------------------------------------------------- client side: what Siqod's server meets
def connect(port, ctx=None):
    s = socket.create_connection(("127.0.0.1", port), timeout=10)
    if ctx:
        s = ctx.wrap_socket(s, server_hostname="localhost")
    return Conn(s)


def request(target="/", key=None, version="13", extra="", method="GET", http="HTTP/1.1", upgrade="websocket", connection="Upgrade", skip=(), host="localhost"):
    key = key or base64.b64encode(b"0123456789abcdef").decode()
    lines = ["%s %s %s" % (method, target, http)]
    if "host" not in skip:
        lines.append("Host: " + host)
    if "upgrade" not in skip:
        lines.append("Upgrade: " + upgrade)
    if "connection" not in skip:
        lines.append("Connection: " + connection)
    if "key" not in skip:
        lines.append("Sec-WebSocket-Key: " + key)
    if "version" not in skip:
        lines.append("Sec-WebSocket-Version: " + version)
    return ("\r\n".join(lines) + "\r\n" + extra + "\r\n").encode(), key


def handshake(port, ctx=None, **kw):
    c = connect(port, ctx)
    req, key = request(**kw)
    c.send(req)
    line, hd = c.head()
    return c, line, hd, key


MASK = b"\x37\xfa\x21\x3d"


def c_good(port, ctx):
    name = "good"
    c, line, hd, key = handshake(port, ctx, target="/chat?room=1", extra="Sec-WebSocket-Protocol: nope, chat\r\nOrigin: http://ok.test\r\n")
    out(name, line, hd.get("sec-websocket-protocol"), hd["sec-websocket-accept"][0] == accept_key(key))
    c.send(frame(1, b"hello", mask=MASK))
    c.send(frame(1, "héllo ☃".encode(), mask=b"\x00\x00\x00\x00"))
    c.send(frame(2, pattern(70000), mask=MASK))
    c.send(frame(1, "split é".encode()[:7], fin=False, mask=MASK))
    c.send(frame(9, b"mid", mask=MASK))
    c.send(frame(0, "split é".encode()[7:8], fin=False, mask=MASK))
    c.send(frame(0, "split é".encode()[8:], mask=MASK))
    c.send(frame(10, b"unasked", mask=MASK))
    c.send(frame(1, b"", mask=MASK))
    c.send(frame(2, pattern(65535), mask=MASK))
    c.send(frame(2, pattern(65536), mask=MASK))
    c.send(frame(9, pattern(125), mask=MASK))
    c.send(frame(8, struct.pack(">H", 1000) + b"bye", mask=MASK))
    while True:
        fin, op, p = c.read_frame(False)
        if op == 8:
            out(name, "reply", close_text(p))
            break
        out(name, "reply op", op, fin, tag(p))
    c.s.settimeout(2)
    out(name, "end of stream", c.s.recv(1) == b"")
    c.close()


def c_handshake_errors(port, ctx):
    cases = [
        ("post", dict(method="POST")),
        ("http10", dict(http="HTTP/1.0")),
        ("no_host", dict(skip=("host",))),
        ("two_hosts", dict(extra="Host: other\r\n")),
        ("host_space", dict(host="a b")),
        ("host_userinfo", dict(host="a@b")),
        ("host_list", dict(host="a, b")),
        ("no_upgrade", dict(skip=("upgrade",))),
        ("upgrade_other", dict(upgrade="h2c")),
        ("no_connection", dict(skip=("connection",))),
        ("connection_keepalive", dict(connection="keep-alive")),
        ("no_key", dict(skip=("key",))),
        ("short_key", dict(key=base64.b64encode(b"short").decode())),
        ("bad_key", dict(key="!!!not base64!!!!!!!!!!!!")),
        ("version12", dict(version="12")),
        ("no_version", dict(skip=("version",))),
        ("origin", dict(extra="Origin: http://evil.test\r\n")),
        ("no_colon", dict(extra="Broken header line\r\n")),
    ]
    for name, kw in cases:
        c, line, hd, key = handshake(port, ctx, **kw)
        body = ""
        extra = hd.get("sec-websocket-version")
        out("hs", name, line, extra)
        c.s.settimeout(2)
        try:
            while c.s.recv(4096):
                pass
        except OSError:
            pass
        c.close()
    # Too long a head.
    c = connect(port, ctx)
    req, _k = request(extra="X-Pad: " + "a" * 17000 + "\r\n")
    try:
        c.send(req)
        line, hd = c.head()
        out("hs", "long_head", line)
    except (OSError, EOFError):
        out("hs", "long_head", "connection ended")
    c.close()
    # Too many headers.
    c = connect(port, ctx)
    req, _k = request(extra="".join("X-%d: v\r\n" % i for i in range(150)))
    c.send(req)
    line, hd = c.head()
    out("hs", "many_headers", line)
    c.close()
    # A client that never finishes the request: the server's handshake limit ends it.
    c = connect(port, ctx)
    c.send(b"GET / HTTP/1.1\r\nHost: x\r\n")
    c.s.settimeout(10)
    try:
        out("hs", "stalled", "answer" if c.s.recv(100) else "closed")
    except OSError as e:
        out("hs", "stalled", "no answer")
    c.close()
    # Closing before the head ends.
    c = connect(port, ctx)
    c.send(b"GET / HTTP/1.1\r\n")
    c.close()
    out("hs", "early_close")


def c_violation(name, data, port, ctx, hold=False):
    c, line, hd, key = handshake(port, ctx)
    c.send(data)
    c.s.settimeout(10)
    try:
        fin, op, p = c.read_frame(False)
        out("frame", name, close_text(p) if op == 8 else "op %d" % op)
    except EOFError:
        out("frame", name, "stream ended")
    except AssertionError as e:
        out("frame", name, "bad server frame", e)
    c.s.settimeout(3)
    try:
        out("frame", name, "end of stream", c.s.recv(1) == b"")
    except OSError:
        out("frame", name, "reset")
    c.close()


def c_frames(port, ctx):
    M = MASK
    cases = [
        ("unmasked", frame(1, b"hi")),
        ("rsv1", frame(1, b"hi", rsv=4, mask=M)),
        ("opcode3", frame(3, b"x", mask=M)),
        ("opcode15", frame(15, b"x", mask=M)),
        ("ping_fragmented", frame(9, b"x", fin=False, mask=M)),
        ("ping_126", frame(9, b"x" * 126, mask=M)),
        ("cont_first", frame(0, b"x", mask=M)),
        ("new_in_fragment", frame(1, b"a", fin=False, mask=M) + frame(2, b"b", mask=M)),
        ("nonminimal16", frame(1, b"abc", form=16, mask=M)),
        ("nonminimal64", frame(1, b"abc", form=64, mask=M)),
        ("top_bit", raw_len64(0x82, 1 << 63, M)),
        ("huge", raw_len64(0x82, 1 << 40, M)),
        ("just_over", frame(2, b"x" * 70001, mask=M)),
        ("bad_utf8", frame(1, b"ab\xff", mask=M)),
        ("bad_utf8_fast", frame(1, b"\xe0\x80", fin=False, mask=M)),
        ("bad_utf8_cut", frame(1, b"ok\xe2\x82", mask=M)),
        ("bad_utf8_frags", frame(1, b"\xe2\x82", fin=False, mask=M) + frame(0, b"\x28", mask=M)),
        ("close_1", frame(8, b"\x03", mask=M)),
        ("close_1006", frame(8, struct.pack(">H", 1006), mask=M)),
        ("close_5000", frame(8, struct.pack(">H", 5000), mask=M)),
        ("close_bad_reason", frame(8, struct.pack(">H", 1000) + b"\xff", mask=M)),
    ]
    for name, data in cases:
        c_violation(name, data, port, ctx)
    # A frame cut off, then the stream ends.
    c, line, hd, key = handshake(port, ctx)
    c.send(frame(2, b"x" * 100, mask=M)[:50])
    if ctx:
        # An SSL socket cannot shut down one direction and go on reading (the line is not printed for wss).
        c.close()
    else:
        c.s.shutdown(socket.SHUT_WR)
        c.s.settimeout(5)
        try:
            fin, op, p = c.read_frame(False)
            out("frame", "cut", close_text(p) if op == 8 else "op %d" % op)
        except EOFError:
            out("frame", "cut", "stream ended")
        c.close()
    # A close with a valid code and nothing else, the empty close, and a frame sent after the close.
    for name, payload in [("close_empty", b""), ("close_3999", struct.pack(">H", 3999) + "ré".encode()), ("close_1011", struct.pack(">H", 1011))]:
        c, line, hd, key = handshake(port, ctx)
        c.send(frame(8, payload, mask=M) + frame(1, b"after", mask=M))
        fin, op, p = c.read_frame(False)
        out("close", name, close_text(p))
        c.s.settimeout(3)
        out("close", name, "end of stream", c.s.recv(1) == b"")
        c.close()
    # Many small frames at once, in one packet; a message of 1,000 bytes exactly (the limit); a ping flood is answered.
    c, line, hd, key = handshake(port, ctx, target="/burst")
    blob = b"".join(frame(1, b"m%d" % i, mask=M) for i in range(200)) + frame(2, b"x" * 1000, mask=M) + b"".join(frame(9, b"%d" % i, mask=M) for i in range(50))
    c.send(blob + frame(8, struct.pack(">H", 1000), mask=M))
    got = {"text": 0, "bin": 0, "pong": 0}
    while True:
        fin, op, p = c.read_frame(False)
        if op == 8:
            out("burst", close_text(p), got)
            break
        got["text" if op == 1 else "bin" if op == 2 else "pong"] += 1
    c.close()
    # The client goes away without a close frame.
    c, line, hd, key = handshake(port, ctx)
    c.send(frame(1, b"bye", mask=M))
    c.close()
    out("vanish", "sent")


def client(port, root=None):
    ctx = None
    if root:
        ctx = ssl.create_default_context(cafile=root)
        # Python 3.13 turns on strict X.509 checks that the test certificates (made for the TLS tests) were not made for.
        ctx.verify_flags &= ~getattr(ssl, "VERIFY_X509_STRICT", 0)
    c_good(port, ctx)
    c_handshake_errors(port, ctx)
    c_frames(port, ctx)


if __name__ == "__main__":
    if sys.argv[1] == "serve":
        serve(int(sys.argv[2]), *(sys.argv[3:5]))
    else:
        client(int(sys.argv[2]), *(sys.argv[3:4]))
