#!/usr/bin/env python3
"""A raw HTTP/2 peer for the tests of the server in std.http: `python peer.py PORT` speaks frames on a socket (it does not use an HTTP/2 library; its
HPACK is the second implementation of golden_codec.py) and prints what the server did: a request answered, the flow-control windows respected to the
byte, the connection errors the server answers to frames the RFC forbids, and a flood of resets survived. The last connection asks for /quit.
"""
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from golden_codec import Decoder, Encoder  # noqa: E402

PREFACE = b'PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n'
# How long an answer that must come is waited for: an upper limit for a loaded machine, not a time anything is expected to take.
LIMIT = 30.0
NAMES = {0: 'DATA', 1: 'HEADERS', 2: 'PRIORITY', 3: 'RST_STREAM', 4: 'SETTINGS', 5: 'PUSH_PROMISE', 6: 'PING', 7: 'GOAWAY', 8: 'WINDOW_UPDATE', 9: 'CONTINUATION'}


def frame(kind, flags, sid, payload=b''):
    n = len(payload)
    return bytes([n >> 16, (n >> 8) & 255, n & 255, kind, flags]) + struct.pack('>I', sid & 0x7fffffff) + payload


def settings(pairs, ack=False):
    return frame(4, 1 if ack else 0, 0, b''.join(struct.pack('>HI', k, v) for k, v in pairs))


class Conn:
    def __init__(self, port):
        self.s = socket.create_connection(('127.0.0.1', port), timeout=LIMIT)
        self.buf = b''
        self.enc = Encoder(4096, huffman=True, index=True)
        self.dec = Decoder(4096)
        self.closed = False

    def send(self, data):
        try:
            self.s.sendall(data)
        except OSError:
            self.closed = True

    def start(self, pairs=()):
        self.send(PREFACE + settings(list(pairs)))

    def request(self, sid, path, method='GET', end=True, extra=()):
        fields = [(':method', method), (':scheme', 'http'), (':path', path), (':authority', 'peer.test')] + list(extra)
        self.send(frame(1, 4 | (1 if end else 0), sid, self.enc.encode(fields)))

    def read_frame(self, wait=LIMIT):
        """The next frame (kind, flags, stream, payload), or None at the end of the connection or after `wait` seconds of silence."""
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

    def response(self, sid, ack_settings=True, quiet=None):
        """Reads until stream `sid` ends: (status, body length, body, GOAWAY or RST code seen). With `quiet`, a stream that is not to end: after its
        headers, `quiet` seconds of silence end the reading."""
        status, body, trouble = None, b'', None
        while True:
            f = self.read_frame(quiet if quiet and status is not None else LIMIT)
            if f is None:
                return status, len(body), body, trouble or 'no end'
            kind, flags, stream, payload = f
            if kind == 4 and not flags & 1 and ack_settings:
                self.send(settings([], ack=True))
            elif kind == 1:
                # Every block is decoded, whichever stream it is for: the table is the connection's.
                got = dict(self.dec.decode(payload))
                if stream == sid:
                    status = got.get(':status', status)
                    if flags & 1:
                        return status, len(body), body, trouble
            elif kind == 0 and stream == sid:
                body += payload
                if flags & 1:
                    return status, len(body), body, trouble
            elif kind == 3 and stream == sid:
                return status, len(body), body, 'RST %d' % struct.unpack('>I', payload)[0]
            elif kind == 7:
                return status, len(body), body, 'GOAWAY %d' % struct.unpack('>II', payload[:8])[1]

    def goaway_code(self):
        """Reads until GOAWAY or the end of the connection: the error code, or 'closed'."""
        while True:
            f = self.read_frame()
            if f is None:
                return 'closed'
            if f[0] == 7:
                return struct.unpack('>II', f[3][:8])[1]

    def drain(self, wait=0.4):
        """Everything that arrives until `wait` seconds of silence: the DATA bytes seen on each stream."""
        got = {}
        while True:
            f = self.read_frame(wait)
            if f is None:
                return got
            if f[0] == 0:
                got[f[2]] = got.get(f[2], 0) + len(f[3])

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


def keeps_sending(port, first, more, answer, refused):
    """Sends `first` (which the server refuses), then `more` 48 times with short pauses, then reads the answer. The server reads and drops what comes
    until the line is quiet for 100 ms, and for 1 s at most; a loaded machine can stretch one of our pauses, or all our sending, past that, and such a
    run says nothing about the server, so it is made again. A run whose answer is not the refusal although no pause reached 80 ms and the sending took less
    than half a second is the result."""
    for _attempt in range(20):
        c = Conn(port)
        c.send(first)
        last, longest = time.monotonic(), 0.0
        began = last
        for _ in range(48):
            c.send(more)
            time.sleep(0.005)
            now = time.monotonic()
            longest, last = max(longest, now - last), now
        got = answer(c)
        c.close()
        if got == refused or (longest < 0.08 and last - began < 0.5):
            break
    return got


def status_line(c):
    c.s.settimeout(LIMIT)
    line = b''
    try:
        while b'\r\n' not in line:
            more = c.s.recv(4096)
            if not more:
                break
            line += more
    except OSError:
        pass
    return line.split(b'\r\n')[0].decode()


def main():
    port = int(sys.argv[1])
    # A request answered.
    c = Conn(port)
    c.start()
    c.request(1, '/hello')
    status, n, body, trouble = c.response(1)
    print(f'hello: {status} {n} {body.decode()} {trouble}')
    c.send(frame(6, 0, 0, b'pingpong'))
    seen = None
    for _ in range(10):
        f = c.read_frame()
        if f is None:
            break
        if f[0] == 6 and f[1] & 1:
            seen = f[3]
            break
    print(f'ping: {seen}')
    c.request(3, '/echo?q=1', extra=[('x-test', 'second request, the table is used')])
    status, n, body, trouble = c.response(3)
    print(f'second: {status} {body.decode()}')
    c.close()
    # The client's window: 100 bytes for the stream, 65535 for the connection; the server may send 100 and then waits.
    c = Conn(port)
    c.start([(4, 100)])
    c.request(1, '/big')
    seen = {}
    # The 100 bytes are waited for; then nothing more may come for a while.
    while seen.get(1, 0) < 100:
        f = c.read_frame()
        if f is None:
            break
        if f[0] == 4 and not f[1] & 1:
            c.send(settings([], ack=True))
        elif f[0] == 0:
            seen[f[2]] = seen.get(f[2], 0) + len(f[3])
    for k, v in c.drain(1.5).items():
        seen[k] = seen.get(k, 0) + v
    print(f'window: before any update the server sent {seen.get(1, 0)} bytes of 300000')
    c.send(frame(8, 0, 1, struct.pack('>I', 150000)) + frame(8, 0, 0, struct.pack('>I', 400000)))
    total = seen.get(1, 0)
    ended = False
    while not ended:
        f = c.read_frame()
        if f is None:
            break
        if f[0] == 0 and f[2] == 1:
            total += len(f[3])
            ended = bool(f[1] & 1)
            if total == 150100 and not ended:
                c.send(frame(8, 0, 1, struct.pack('>I', 150000)))
    print(f'window: after the updates {total} bytes, ended {ended}')
    c.close()
    # A stream window the peer lowers with SETTINGS after the data went: the server never goes below it (a window can be negative), then recovers.
    c = Conn(port)
    c.start()
    c.request(1, '/hello')
    c.response(1)
    c.send(settings([(4, 0)]))
    c.request(3, '/hello')
    status, n, body, trouble = c.response(3, ack_settings=False, quiet=1.0)
    print(f'zero window: {status} {n} {trouble}')
    c.close()
    # Frames the RFC forbids: the server answers each with GOAWAY and an error code.
    hostile = [
        ('bad preface', lambda c: c.send(b'PRI * HTTP/2.0\r\n\r\nSX\r\n\r\n' + settings([]))),
        ('not settings first', lambda c: c.send(PREFACE + frame(6, 0, 0, b'12345678'))),
        ('frame too long', lambda c: c.send(PREFACE + settings([]) + bytes([0, 78, 32, 0, 0, 0, 0, 0, 1]))),
        ('data on stream 0', lambda c: c.send(PREFACE + settings([]) + frame(0, 0, 0, b'x'))),
        ('zero window update', lambda c: c.send(PREFACE + settings([]) + frame(8, 0, 0, struct.pack('>I', 0)))),
        ('window overflow', lambda c: c.send(PREFACE + settings([]) + frame(8, 0, 0, struct.pack('>I', 2147483647)))),
        ('push promise', lambda c: c.send(PREFACE + settings([]) + frame(5, 4, 1, b'\x00\x00\x00\x02'))),
        ('continuation alone', lambda c: c.send(PREFACE + settings([]) + frame(9, 4, 1, b''))),
        ('bad hpack index', lambda c: c.send(PREFACE + settings([]) + frame(1, 5, 1, b'\x80'))),
        ('settings ack with payload', lambda c: c.send(PREFACE + settings([]) + frame(4, 1, 0, b'xxxxxx'))),
        ('rst on idle stream', lambda c: c.send(PREFACE + settings([]) + frame(3, 0, 9, struct.pack('>I', 8)))),
    ]
    for name, act in hostile:
        c = Conn(port)
        act(c)
        print(f'hostile {name}: goaway {c.goaway_code()}')
        c.close()
    # A header block that never ends: 5 continuation frames of 16 KiB pass the 64 KiB limit.
    c = Conn(port)
    c.start()
    c.send(frame(1, 1, 1, b'\x82\x84') + b''.join(frame(9, 0, 1, b'\x00' * 16384) for _ in range(5)))
    print(f'hostile endless block: goaway {c.goaway_code()}')
    c.close()
    # The peer goes on sending after the server has refused it: a socket closed with unread input resets the connection, and the peer loses the GOAWAY it was
    # sent but had not read. The server half-closes and reads what comes for a moment, so the GOAWAY always arrives.
    for name, first in [('zero window update', frame(8, 0, 0, struct.pack('>I', 0))), ('data on stream 0', frame(0, 0, 0, b'x'))]:
        got = keeps_sending(port, PREFACE + settings([]) + first, frame(0, 0, 1, b'x' * 16000), Conn.goaway_code, 1)
        print(f'flood after {name}: goaway {got}')
    # The same for HTTP/1: a head that is too long is answered with 431 and the connection closed, and the rest of what the client sends is not read as a request.
    head = b'GET /hello HTTP/1.1\r\nHost: peer.test\r\nX-Long: ' + b'a' * 20000
    print('http/1 refused: ' + keeps_sending(port, head, b'a' * 16000, status_line, 'HTTP/1.1 431 Request Header Fields Too Large'))
    # More streams than the server allows (100): the 101st is refused with REFUSED_STREAM (7), the others are served.
    c = Conn(port)
    c.start()
    for i in range(101):
        c.send(frame(1, 4, 1 + 2 * i, c.enc.encode([(':method', 'POST'), (':scheme', 'http'), (':path', '/sum'), (':authority', 'peer.test')])))
    refused = None
    for _ in range(300):
        f = c.read_frame()
        if f is None:
            break
        if f[0] == 3:
            refused = (f[2], struct.unpack('>I', f[3])[0])
            break
    print(f'streams: refused {refused}')
    c.close()
    # Streams opened and reset in a row (the rapid reset of CVE-2023-44487): a few are fine (50 pairs, as a client that cancels), 2000 end the connection
    # with ENHANCE_YOUR_CALM (11), and the handlers started stay at the budget.
    c = Conn(port)
    c.start()
    batch = b''
    for i in range(50):
        sid = 1 + 2 * i
        batch += frame(1, 5, sid, c.enc.encode([(':method', 'GET'), (':scheme', 'http'), (':path', '/hello'), (':authority', 'peer.test')])) + frame(3, 0, sid, struct.pack('>I', 8))
    c.send(batch)
    time.sleep(0.5)
    c.request(5000 * 2 + 1, '/hello')
    status, n, body, trouble = c.response(10001)
    print(f'rapid reset, 50 pairs: {status} {body.decode()} {trouble}')
    c.close()
    c = Conn(port)
    c.start()
    batch = b''
    for i in range(2000):
        sid = 1 + 2 * i
        batch += frame(1, 5, sid, c.enc.encode([(':method', 'GET'), (':scheme', 'http'), (':path', '/hello'), (':authority', 'peer.test')])) + frame(3, 0, sid, struct.pack('>I', 8))
    c.send(batch)
    print(f'rapid reset, 2000 pairs: goaway {c.goaway_code()}')
    c.close()
    c = Conn(port)
    c.start()
    c.request(1, '/count')
    status, n, body, trouble = c.response(1)
    print(f'handlers started by the floods: {int(body.decode()) <= 150}')
    c.close()
    # The end.
    c = Conn(port)
    c.start()
    c.request(1, '/quit')
    status, n, body, trouble = c.response(1)
    print(f'quit: {status} {body.decode()}')
    c.close()


main()
