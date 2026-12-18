#!/usr/bin/env python3
"""A raw HTTP/2 connection for the peers of tests/httpsrv: frames written by hand over a socket (the frame writer and reader of tests/h2/tools/peer.py, which has no import guard; its HPACK is golden_codec.py, a second implementation)."""
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from golden_codec import Decoder, Encoder  # noqa: E402

PREFACE = b'PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n'
NAMES = {0: 'DATA', 1: 'HEADERS', 2: 'PRIORITY', 3: 'RST_STREAM', 4: 'SETTINGS', 5: 'PUSH_PROMISE', 6: 'PING', 7: 'GOAWAY', 8: 'WINDOW_UPDATE', 9: 'CONTINUATION'}


def frame(kind, flags, sid, payload=b''):
    n = len(payload)
    return bytes([n >> 16, (n >> 8) & 255, n & 255, kind, flags]) + struct.pack('>I', sid & 0x7fffffff) + payload


def settings(pairs, ack=False):
    return frame(4, 1 if ack else 0, 0, b''.join(struct.pack('>HI', k, v) for k, v in pairs))


class Conn:
    def __init__(self, port):
        self.s = socket.create_connection(('127.0.0.1', port), timeout=5)
        self.buf = b''
        self.enc = Encoder(4096, huffman=True, index=True)
        self.dec = Decoder(4096)
        self.closed = False

    def send(self, data):
        try:
            # A reader that polls (`read_frame(0.0)`) leaves the socket non-blocking, and a send on it can stop half way.
            self.s.settimeout(30)
            self.s.sendall(data)
        except OSError:
            self.closed = True

    def start(self, pairs=()):
        self.send(PREFACE + settings(list(pairs)))

    def request(self, sid, path, method='GET', end=True, extra=()):
        fields = [(':method', method), (':scheme', 'http'), (':path', path), (':authority', 'peer.test')] + list(extra)
        self.send(frame(1, 4 | (1 if end else 0), sid, self.enc.encode(fields)))

    def trailers(self, sid, fields, size=16384):
        """The trailers of stream `sid`: one HEADERS frame with END_STREAM and as many CONTINUATION frames as the block needs (frames of at most `size` bytes), the last with END_HEADERS."""
        block = self.enc.encode(fields)
        parts = [block[i:i + size] for i in range(0, len(block), size)] or [b'']
        out = frame(1, 1 | (4 if len(parts) == 1 else 0), sid, parts[0])
        for k, part in enumerate(parts[1:], 1):
            out += frame(9, 4 if k == len(parts) - 1 else 0, sid, part)
        self.send(out)

    def read_frame(self, wait=3.0):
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

    def response(self, sid, ack_settings=True, wait=3.0):
        """Reads until stream `sid` ends: (status, body length, body, GOAWAY or RST code seen)."""
        status, body, trouble = None, b'', None
        while True:
            f = self.read_frame(wait)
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

