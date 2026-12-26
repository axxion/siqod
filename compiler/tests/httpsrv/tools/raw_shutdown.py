#!/usr/bin/env python3
"""A server that is shut down while it works (9.271): `python raw_shutdown.py PORT` talks raw bytes to src/shutdown.sq. It opens an idle HTTP/1.1 connection, one with a request in
flight (held 600 ms), one that stopped in the middle of a body, two HTTP/2 connections (one idle, one that sends a request between the two GOAWAY frames), and two WebSockets (one
answers the close frame, one does not), then sends the request that starts the shutdown (grace 1.5 s) and prints how each connection ended: the idle ones at once, the request
in flight answered in full, the request between the GOAWAY frames answered, a close frame 1001 on the WebSockets, and the grace that ends what is left. Times are printed as
whether they were in the window the claim names, not as numbers."""
import base64
import hashlib
import os
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame, settings  # noqa: E402
from raw_limits import Raw, get, status  # noqa: E402

GRACE = 1.5


class Ws:
    """A WebSocket client over HTTP/1.1, frames by hand (the client masks)."""

    def __init__(self, port, path):
        self.raw = Raw(port)
        key = base64.b64encode(os.urandom(16)).decode()
        self.raw.send(('GET %s HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n' % (path, key)).encode())
        r = self.raw.response()
        self.ok = r is not None and r[0].startswith('HTTP/1.1 101')
        want = base64.b64encode(hashlib.sha1((key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
        self.ok = self.ok and r[1].get('sec-websocket-accept') == want

    def send(self, op, payload=b''):
        mask = b'\x01\x02\x03\x04'
        body = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.raw.send(bytes([0x80 | op, 0x80 | len(payload)]) + mask + body)

    def frame(self, wait=3):
        """The next frame (opcode, payload), or None at the end of the connection."""
        end = time.monotonic() + wait
        while True:
            b = self.raw.buf
            if len(b) >= 2:
                n = b[1] & 127
                if len(b) >= 2 + n:
                    self.raw.buf = b[2 + n:]
                    return b[0] & 15, b[2:2 + n]
            left = end - time.monotonic()
            if left <= 0 or not self.raw.fill(left):
                return None


def h2_read(c, on_goaway=None, wait=6):
    """Reads an HTTP/2 connection to its end: the GOAWAY frames (last stream, code) in order, the PING frames seen, the statuses by stream, and whether it closed. `on_goaway(n)`
    is called after the n-th GOAWAY is read and before the PING that came with it is answered."""
    goaways, pings, statuses, bodies = [], 0, {}, {}
    end = time.monotonic() + wait
    while time.monotonic() < end:
        f = c.read_frame(0.5)
        if f is None:
            if c.closed:
                break
            continue
        kind, flags, stream, payload = f
        if kind == 4 and not flags & 1:
            c.send(settings([], ack=True))
        elif kind == 6 and not flags & 1:
            pings += 1
            c.send(frame(6, 1, 0, payload))
        elif kind == 7:
            goaways.append(struct.unpack('>II', payload[:8]))
            if on_goaway:
                on_goaway(len(goaways))
        elif kind == 1:
            got = dict(c.dec.decode(payload))
            statuses[stream] = got.get(':status')
        elif kind == 0:
            bodies[stream] = bodies.get(stream, b'') + payload
    return goaways, pings, statuses, bodies, c.closed


def main():
    port = int(sys.argv[1])
    idle1 = Raw(port)
    idle1.send(get(b'/hello'))
    print('idle HTTP/1.1 before: %s' % status(idle1.response()))
    held1 = Raw(port)
    held1.send(get(b'/hold'))
    stalled = Raw(port)
    stalled.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n0123456789')
    polite = Ws(port, '/ws/polite')
    stubborn = Ws(port, '/ws/stubborn')
    print('WebSockets open: %s' % (polite.ok and stubborn.ok))
    for w in (polite, stubborn):
        w.send(1, b'hi')
        f = w.frame()
        print('  echo: %s' % (f[1].decode() if f and f[0] == 1 else f))
    idle2 = Conn(port)
    idle2.start()
    idle2.request(1, '/hello')
    print('idle HTTP/2 before: %s' % idle2.response(1)[0])
    late2 = Conn(port)
    late2.start()
    late2.request(1, '/hello')
    print('HTTP/2 that sends between the GOAWAY frames, before: %s' % late2.response(1)[0])
    time.sleep(0.15)
    t0 = time.monotonic()
    c = Raw(port)
    c.send(get(b'/drain'))
    r = c.response()
    print('the request that starts it: %s' % status(r))
    c.close()
    done, _ = idle1.ended(3)
    print('idle HTTP/1.1: closed %s within 300 ms %s' % (done, time.monotonic() - t0 < 0.3))
    # HTTP/2: the first GOAWAY names no last stream (2^31-1) and the request sent after it is still answered; the second says which stream was the last.
    sent = []

    def later(n):
        if n == 1 and not sent:
            sent.append(1)
            late2.request(3, '/hello')

    g, pings, st, bodies, closed = h2_read(idle2)
    print('idle HTTP/2: GOAWAY %s, PING %d, closed %s within 300 ms %s' % (g, pings, closed, time.monotonic() - t0 < 0.3))
    g, pings, st, bodies, closed = h2_read(late2, later)
    print('HTTP/2 between the GOAWAY frames: GOAWAY %s, PING %d, stream 3 %s %s, closed %s' % (g, pings, st.get(3), bodies.get(3, b'').decode(), closed))
    # WebSockets: the close frame 1001; the one that answers is closed at once, the other is cut when the grace is over.
    f = polite.frame(3)
    code = struct.unpack('>H', f[1][:2])[0] if f and f[0] == 8 and len(f[1]) >= 2 else None
    print('WebSocket that answers: close %s, within 300 ms %s' % (code, time.monotonic() - t0 < 0.3))
    polite.send(8, struct.pack('>H', 1001))
    print('  then closed %s' % polite.raw.ended(3)[0])
    r = held1.response(5)
    print('in flight HTTP/1.1: %s %s connection=%s' % (status(r), r[2] if r else '', r[1].get('connection', '-') if r else '-'))
    print('  then closed %s' % held1.ended(3)[0])
    f = stubborn.frame(3)
    code = struct.unpack('>H', f[1][:2])[0] if f and f[0] == 8 and len(f[1]) >= 2 else None
    print('WebSocket that does not answer: close %s' % code)
    cut, _ = stubborn.raw.ended(5)
    took = time.monotonic() - t0
    print('  cut %s after the grace %s, in time %s' % (cut, took >= GRACE - 0.1, took < GRACE + 2.5))
    got = stalled.ended(5)
    took = time.monotonic() - t0
    print('stalled body: closed %s after the grace %s, no status sent %s' % (got[0], took >= GRACE - 0.1, stalled.buf == b''))
    time.sleep(0.2)
    try:
        n = socket.create_connection(('127.0.0.1', port), timeout=2)
        n.settimeout(2)
        n.sendall(get(b'/hello'))
        data = n.recv(100)
        print('new connection: %s' % (data.split(b'\r\n')[0].decode() if data else 'closed'))
        n.close()
    except OSError:
        print('new connection: refused')
    for k in (idle1, held1, stalled, polite.raw, stubborn.raw):
        k.close()
    idle2.close()
    late2.close()


if __name__ == '__main__':
    main()
