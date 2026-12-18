#!/usr/bin/env python3
"""A raw HTTP/2 peer for WebSocket over HTTP/2 (RFC 8441) against the server of src/wssrv.sq: `python wspeer.py PORT` speaks HTTP/2 frames and RFC 6455
frames by hand (its HPACK is the second implementation of golden_codec.py; the WebSocket framing is written here and shares nothing with std/ws.sq) and
prints what the server did: the setting that allows extended CONNECT, a stream opened with `:protocol`, frames cut across DATA frames and several in
one, an ordinary request answered while the stream is open, 200,000 bytes across the flow-control windows, a window of 100 bytes respected to the byte,
the refusals (a wrong version or origin, `:protocol` on a request that is not CONNECT or has no `:path`), a stream reset or a connection dropped in the
middle of a message, and two tunnels on one connection. The last connection asks for /quit."""
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from golden_codec import Decoder, Encoder  # noqa: E402

PREFACE = b'PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n'
KEY = bytes([0x12, 0x34, 0x56, 0x78])


def frame(kind, flags, sid, payload=b''):
    n = len(payload)
    return bytes([n >> 16, (n >> 8) & 255, n & 255, kind, flags]) + struct.pack('>I', sid & 0x7fffffff) + payload


def settings(pairs, ack=False):
    return frame(4, 1 if ack else 0, 0, b''.join(struct.pack('>HI', k, v) for k, v in pairs))


def ws_frame(op, payload=b'', fin=True, masked=True):
    n = len(payload)
    head = bytes([(0x80 if fin else 0) | op])
    m = 0x80 if masked else 0
    if n < 126:
        head += bytes([m | n])
    elif n < 65536:
        head += bytes([m | 126]) + struct.pack('>H', n)
    else:
        head += bytes([m | 127]) + struct.pack('>Q', n)
    if not masked:
        return head + payload
    return head + KEY + bytes(b ^ KEY[i & 3] for i, b in enumerate(payload))


def ws_parse(buf):
    """The whole frames at the start of `buf` (unmasked, from a server) as (fin, op, payload), and the rest."""
    out = []
    while True:
        if len(buf) < 2:
            break
        n = buf[1] & 127
        at = 2
        if n == 126:
            if len(buf) < 4:
                break
            n = struct.unpack('>H', buf[2:4])[0]
            at = 4
        elif n == 127:
            if len(buf) < 10:
                break
            n = struct.unpack('>Q', buf[2:10])[0]
            at = 10
        if len(buf) < at + n:
            break
        out.append((bool(buf[0] & 0x80), buf[0] & 15, bytes(buf[at:at + n])))
        buf = buf[at + n:]
    return out, buf


class Peer:
    def __init__(self, port, window=None):
        self.s = socket.create_connection(('127.0.0.1', port), timeout=5)
        self.buf = b''
        self.enc = Encoder(4096, huffman=True, index=True)
        self.dec = Decoder(4096)
        self.server_settings = {}
        self.send_conn = 65535
        self.send_win = {}
        self.init_win = 65535
        self.inbox = {}
        self.ended = set()
        self.resets = {}
        self.heads = {}
        self.goaway = None
        self.closed = False
        self.credit = True
        self.sizes = {}
        self.s.sendall(PREFACE + settings([] if window is None else [(4, window)]))

    def raw(self, data):
        try:
            self.s.sendall(data)
        except OSError:
            self.closed = True

    def read_frame(self, wait):
        self.s.settimeout(wait)
        while True:
            if len(self.buf) >= 9:
                n = (self.buf[0] << 16) | (self.buf[1] << 8) | self.buf[2]
                if len(self.buf) >= 9 + n:
                    f = (self.buf[3], self.buf[4], struct.unpack('>I', self.buf[5:9])[0] & 0x7fffffff, self.buf[9:9 + n])
                    self.buf = self.buf[9 + n:]
                    return f
            try:
                more = self.s.recv(65536)
            except (socket.timeout, ConnectionError, OSError):
                return None
            if not more:
                self.closed = True
                return None
            self.buf += more

    def pump(self, wait=3.0):
        """Takes in one frame; False when there was none."""
        f = self.read_frame(wait)
        if f is None:
            return False
        kind, flags, sid, payload = f
        if kind == 4 and not flags & 1:
            for i in range(0, len(payload), 6):
                k, v = struct.unpack('>HI', payload[i:i + 6])
                self.server_settings[k] = v
                if k == 4:
                    delta = v - self.init_win
                    self.init_win = v
                    for s in self.send_win:
                        self.send_win[s] += delta
            self.raw(settings([], ack=True))
        elif kind == 8:
            inc = struct.unpack('>I', payload)[0] & 0x7fffffff
            if sid == 0:
                self.send_conn += inc
            else:
                self.send_win[sid] = self.send_win.get(sid, self.init_win) + inc
        elif kind == 1:
            self.heads.setdefault(sid, []).append(dict(self.dec.decode(payload)))
            if flags & 1:
                self.ended.add(sid)
        elif kind == 0:
            self.inbox.setdefault(sid, bytearray()).extend(payload)
            self.sizes.setdefault(sid, []).append(len(payload))
            if flags & 1:
                self.ended.add(sid)
            if self.credit and payload:
                self.raw(frame(8, 0, 0, struct.pack('>I', len(payload))) + frame(8, 0, sid, struct.pack('>I', len(payload))))
        elif kind == 3:
            self.resets[sid] = struct.unpack('>I', payload)[0]
        elif kind == 7:
            self.goaway = struct.unpack('>II', payload[:8])[1]
        elif kind == 6 and not flags & 1:
            self.raw(frame(6, 1, 0, payload))
        return True

    def until(self, cond, wait=3.0):
        end = time.time() + wait
        while not cond():
            left = end - time.time()
            if left <= 0 or not self.pump(min(left, 1.0)) and (self.closed or time.time() >= end):
                return cond()
        return True

    def get(self, sid, path):
        """An ordinary GET on stream `sid`: (status, body)."""
        fields = [(':method', 'GET'), (':scheme', 'http'), (':path', path), (':authority', 'peer.test')]
        self.raw(frame(1, 5, sid, self.enc.encode(fields)))
        self.until(lambda: sid in self.ended or sid in self.resets)
        head = self.heads.get(sid, [{}])[0]
        return head.get(':status'), bytes(self.inbox.get(sid, b'')).decode()

    def open(self, sid, path='/chat', version='13', origin=None, proto='websocket', method='CONNECT', drop=(), subprotocol='chat'):
        fields = [(':method', method), (':protocol', proto), (':scheme', 'http'), (':path', path), (':authority', 'peer.test'), ('sec-websocket-version', version)]
        if subprotocol:
            fields.append(('sec-websocket-protocol', subprotocol))
        if origin:
            fields.append(('origin', origin))
        fields = [f for f in fields if f[0] not in drop]
        self.send_win[sid] = self.init_win
        self.raw(frame(1, 4, sid, self.enc.encode(fields)))

    def head(self, sid, wait=3.0):
        self.until(lambda: sid in self.heads or sid in self.resets, wait)
        return (self.heads.get(sid) or [None])[0]

    def send_data(self, sid, data, end=False):
        """DATA within the windows of the server (it gives them back as it consumes what it gets)."""
        at = 0
        while at < len(data):
            room = min(self.send_conn, self.send_win.get(sid, self.init_win), 16384, len(data) - at)
            if room <= 0:
                if not self.pump(3.0):
                    return False
                continue
            last = at + room == len(data)
            self.raw(frame(0, 1 if end and last else 0, sid, data[at:at + room]))
            self.send_conn -= room
            self.send_win[sid] = self.send_win.get(sid, self.init_win) - room
            at += room
        if not data and end:
            self.raw(frame(0, 1, sid, b''))
        return True

    def messages(self, sid, count=1, wait=3.0):
        """Waits for `count` whole WebSocket frames on the stream (or its end): [(op, payload)]."""
        got = []
        rest = bytearray()

        def have():
            nonlocal rest
            data = bytes(self.inbox.get(sid, b''))
            self.inbox[sid] = bytearray()
            frames, left = ws_parse(rest + data)
            rest = bytearray(left)
            got.extend((op, p) for _fin, op, p in frames)
            return len(got) >= count or sid in self.ended or sid in self.resets
        self.until(have, wait)
        return got

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


def text_of(m):
    return m[1].decode() if m and m[0] == 1 else repr(m)


def close_code(m):
    return struct.unpack('>H', m[1][:2])[0] if m and m[0] == 8 and len(m[1]) >= 2 else None


def main():
    port = int(sys.argv[1])
    c = Peer(port)
    c.until(lambda: 8 in c.server_settings or c.closed)
    print(f'settings: enable_connect_protocol {c.server_settings.get(8)}')
    c.open(1)
    h = c.head(1)
    print(f'open: {h[":status"]} protocol {h.get("sec-websocket-protocol")} ended {1 in c.ended}')
    # A frame cut across two DATA frames, and two frames in one DATA frame.
    whole = ws_frame(1, b'hello')
    c.send_data(1, whole[:3])
    time.sleep(0.05)
    c.send_data(1, whole[3:])
    print(f'split: {text_of(c.messages(1)[0])}')
    c.send_data(1, ws_frame(1, b'a') + ws_frame(1, b'b'))
    print('two in one: ' + '|'.join(text_of(m) for m in c.messages(1, 2)))
    # An ordinary request on the connection while the WebSocket is open.
    status, body = c.get(3, '/n/1')
    print(f'during: {status} {body}')
    # 200,000 bytes through the windows both ways.
    payload = bytes((i * 7) % 251 for i in range(200000))
    c.send_data(1, ws_frame(2, payload))
    got = c.messages(1, 1, 10.0)
    print(f'big: {len(got[0][1]) if got else 0} bytes back, equal {bool(got) and got[0][1] == payload}')
    # A ping is answered, a text that asks the server to close is answered with its close frame.
    c.send_data(1, ws_frame(9, b'p1'))
    m = c.messages(1)[0]
    print(f'ping: op {m[0]} {m[1].decode()}')
    c.send_data(1, ws_frame(1, b'close me'))
    m = c.messages(1)[0]
    print(f'server close: {close_code(m)} {m[1][2:].decode()}')
    c.send_data(1, ws_frame(8, struct.pack('>H', 1001)), end=True)
    c.until(lambda: 1 in c.ended)
    print(f'stream ended by the server: {1 in c.ended}')
    status, body = c.get(5, '/n/2')
    print(f'after: {status} {body}')
    c.close()

    # A window of 100 bytes for the stream: the server sends 100 and waits for the updates (the peer gives them back as it reads).
    c = Peer(port, window=100)
    c.open(1)
    c.head(1)
    c.credit = False
    c.send_data(1, ws_frame(1, b'x' * 3000))
    got = bytearray()
    frames = 0
    biggest = 0
    end = time.time() + 5
    while len(got) < 3009 and time.time() < end:
        c.pump(0.5)
        if 1 in c.inbox and len(c.inbox[1]) > 0:
            n = len(c.inbox[1])
            frames += 1
            biggest = max(biggest, n)
            got.extend(c.inbox[1])
            c.inbox[1] = bytearray()
            c.raw(frame(8, 0, 1, struct.pack('>I', n)))
    print(f'window: {len(got)} bytes in {frames} frames, largest {biggest}')
    c.close()

    # An unmasked frame from a client: close 1002, the stream ends, the connection serves on.
    c = Peer(port)
    c.open(1)
    c.head(1)
    c.send_data(1, ws_frame(1, b'bad', masked=False))
    m = c.messages(1)[0]
    c.until(lambda: 1 in c.ended)
    print(f'unmasked: close {close_code(m)}, the stream ends {1 in c.ended}')
    status, body = c.get(3, '/n/3')
    print(f'after unmasked: {status} {body}')
    # A stream reset in the middle of a message, and the connection goes on.
    c.open(5)
    c.head(5)
    c.send_data(5, ws_frame(2, b'z' * 100)[:10])
    time.sleep(0.1)
    c.raw(frame(3, 0, 5, struct.pack('>I', 8)))
    time.sleep(0.2)
    status, body = c.get(7, '/n/4')
    print(f'reset mid-message: {status} {body}')
    c.close()

    # What the server refuses, each on its own stream of one connection that stays good.
    c = Peer(port)
    c.open(1, method='GET')
    c.until(lambda: 1 in c.resets or 1 in c.heads)
    print(f'GET with :protocol: RST {c.resets.get(1)}')
    c.open(3, drop=(':path',))
    c.until(lambda: 3 in c.resets or 3 in c.heads)
    print(f'no :path: RST {c.resets.get(3)}')
    c.open(5, proto='other')
    print(f'other protocol: {(c.head(5) or {}).get(":status")}')
    c.open(7, version='12')
    print(f'version 12: {(c.head(7) or {}).get(":status")}')
    c.open(9, origin='http://bad.test')
    print(f'bad origin: {(c.head(9) or {}).get(":status")}')
    c.open(11, origin='http://good.test')
    print(f'good origin: {(c.head(11) or {}).get(":status")}')
    c.send_data(11, ws_frame(8, struct.pack('>H', 1000)), end=True)
    c.messages(11)
    status, body = c.get(13, '/n/5')
    print(f'still serving: {status} {body}')
    # Trailers a handler sends: HEADERS with the end of the stream after the data (names in lowercase).
    status, body = c.get(15, '/trailers')
    heads = c.heads.get(15, [])
    print(f'trailers: {status} {body} head {len(heads)} then ' + ' '.join(f'{k}={v}' for k, v in sorted(heads[1].items())) if len(heads) > 1 else f'trailers: {status} {body} none')
    c.close()

    # Two tunnels on one connection: the second is answered when the handler of the first has returned.
    c = Peer(port)
    c.open(1)
    c.head(1)
    c.open(3)
    c.send_data(1, ws_frame(1, b'one'))
    print(f'two tunnels: first {text_of(c.messages(1)[0])}')
    c.until(lambda: 3 in c.heads, 0.5)
    print(f'two tunnels: second waits {3 not in c.heads}')
    c.send_data(1, ws_frame(8, struct.pack('>H', 1000)), end=True)
    c.messages(1)
    h = c.head(3)
    print(f'two tunnels: second answered {h[":status"] if h else None}')
    c.send_data(3, ws_frame(1, b'two'))
    print(f'two tunnels: second {text_of(c.messages(3)[0])}')
    c.send_data(3, ws_frame(8, struct.pack('>H', 1000)), end=True)
    c.messages(3)
    c.close()

    # A connection dropped in the middle of a message with a tunnel open: the server lives on.
    c = Peer(port)
    c.open(1)
    c.head(1)
    c.send_data(1, ws_frame(1, b'y' * 50)[:20])
    time.sleep(0.1)
    c.close()
    time.sleep(0.3)
    c = Peer(port)
    status, body = c.get(1, '/hello')
    print(f'after a dropped connection: {status} {body}')
    status, body = c.get(3, '/quit')
    print(f'quit: {status} {body}')
    c.close()


main()
