#!/usr/bin/env python3
"""Request smuggling and malformed framing (S1): `python raw_smuggle.py PORT` sends the server of src/limits.sq requests whose framing is ambiguous or malformed, each on a
connection of its own, and prints how many answers came back: one 400 and the end of the connection, never a second answer for a request that was hidden in the first.
After each, an ordinary request on a new connection is answered. Then the HTTP/2 equivalents. The last asks for /quit."""
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame  # noqa: E402
from raw_limits import Raw, get  # noqa: E402

HIDDEN = b'GET /smuggled HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n'


def answers(data):
    c = Raw(int(sys.argv[1]))
    c.send(data)
    got = b''
    end = time.monotonic() + 3
    while time.monotonic() < end:
        r = c.fill(max(0.05, end - time.monotonic()))
        if r is False:
            break
        if r:
            got += c.buf
            c.buf = b''
    c.close()
    return [l.decode('latin-1') for l in got.split(b'\r\n') if l.startswith(b'HTTP/1.1 ')], c.closed


CASES = [
    ('Transfer-Encoding with Content-Length', b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 6\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n' + HIDDEN),
    ('Content-Length twice, different', b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\nhello' + HIDDEN),
    ('Transfer-Encoding: xchunked', b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: xchunked\r\n\r\n0\r\n\r\n' + HIDDEN),
    ('Transfer-Encoding: gzip, chunked', b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: gzip, chunked\r\n\r\n0\r\n\r\n' + HIDDEN),
    ('Transfer-Encoding twice', b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n' + HIDDEN),
    ('obs-fold continuation', b'GET /hello HTTP/1.1\r\nHost: x\r\nX-A: b\r\n c\r\n\r\n' + HIDDEN),
    ('bare LF in the head', b'GET /hello HTTP/1.1\nHost: x\n\n' + HIDDEN),
    ('bare LF inside headers', b'GET /hello HTTP/1.1\r\nHost: x\nX-A: b\r\n\r\n' + HIDDEN),
    ('bare CR in a header', b'GET /hello HTTP/1.1\r\nHost: x\r\nX-A: b\rX-B: c\r\n\r\n' + HIDDEN),
    ('space before the colon', b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length : 5\r\n\r\nhello' + HIDDEN),
    ('two spaces in the request line', b'GET  /hello HTTP/1.1\r\nHost: x\r\n\r\n' + HIDDEN),
    ('a bad version', b'GET /hello HTTP/1.2\r\nHost: x\r\n\r\n' + HIDDEN),
    ('a version that is not one', b'GET /hello HTTP/1.1x\r\nHost: x\r\n\r\n' + HIDDEN),
    ('a negative length', b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: -1\r\n\r\n' + HIDDEN),
    ('a signed length', b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: +5\r\n\r\nhello' + HIDDEN),
    ('no Host', b'GET /hello HTTP/1.1\r\nX-A: b\r\n\r\n' + HIDDEN),
    ('two Hosts', b'GET /hello HTTP/1.1\r\nHost: x\r\nHost: y\r\n\r\n' + HIDDEN),
    ('a Host with a space', b'GET /hello HTTP/1.1\r\nHost: a b\r\n\r\n' + HIDDEN),
    ('a Host with userinfo', b'GET /hello HTTP/1.1\r\nHost: a@b\r\n\r\n' + HIDDEN),
    ('a Host that is two values', b'GET /hello HTTP/1.1\r\nHost: a, b\r\n\r\n' + HIDDEN),
    ('a name with a control character', b'GET /hello HTTP/1.1\r\nHost: x\r\nX\x01A: b\r\n\r\n' + HIDDEN),
    ('a name that is not a token', b'GET /hello HTTP/1.1\r\nHost: x\r\nX(A: b\r\n\r\n' + HIDDEN),
    ('an empty name', b'GET /hello HTTP/1.1\r\nHost: x\r\n: b\r\n\r\n' + HIDDEN),
    ('a value with NUL', b'GET /hello HTTP/1.1\r\nHost: x\r\nX-A: b\x00c\r\n\r\n' + HIDDEN),
    ('a value with a vertical tab', b'GET /hello HTTP/1.1\r\nHost: x\r\nX-A: b\x0bc\r\n\r\n' + HIDDEN),
    ('a value with DEL', b'GET /hello HTTP/1.1\r\nHost: x\r\nX-A: b\x7fc\r\n\r\n' + HIDDEN),
    ('101 trailer lines', b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n' + b'X-T: 1\r\n' * 101 + b'\r\n' + HIDDEN),
    ('a chunk extension of 1,100 bytes', b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5;' + b'e' * 1100 + b'\r\nhello\r\n0\r\n\r\n' + HIDDEN),
]


def main():
    port = int(sys.argv[1])
    for name, data in CASES:
        got, closed = answers(data)
        c = Raw(port)
        c.send(get(b'/hello'))
        r = c.response()
        c.close()
        print('%s: %s, closed %s; then an ordinary request: %s' % (name, ' | '.join(got) or 'no answer', closed, r[0] if r else None))
    # What is allowed stays allowed: the same length twice, a chunked body in capitals.
    got, closed = answers(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\nhello' + HIDDEN)
    print('Content-Length twice, equal: %s' % ' | '.join(got))
    got, closed = answers(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: Chunked\r\n\r\n0\r\n\r\n' + HIDDEN)
    print('Transfer-Encoding: Chunked: %s' % ' | '.join(got))
    got, closed = answers(b'GET /hello HTTP/1.0\r\n\r\n')
    print('HTTP/1.0 with no Host: %s' % ' | '.join(got))
    got, closed = answers(b'GET /hello HTTP/1.1\r\nHost: example.org:8080\r\nX-Tab: a\tb\r\n\r\n')
    print('Host with a port, a tab in a value: %s' % ' | '.join(got))
    got, closed = answers(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5;' + b'e' * 1000 + b'\r\nhello\r\n0\r\n' + b'X-T: 1\r\n' * 100 + b'\r\n')
    print('a 1,000 byte extension and 100 trailer lines: %s' % ' | '.join(got))
    # HTTP/2: a Content-Length that is not the length of the DATA, a field of one HTTP/1 connection.
    c = Conn(port)
    c.start()
    c.request(1, '/echo', method='POST', end=False, extra=[('content-length', '10')])
    c.send(frame(0, 1, 1, b'12345'))
    status, n, body, trouble = c.response(1)
    print('h2 content-length 10, 5 bytes: %s %s' % (status, trouble))
    c.request(3, '/hello', extra=[('connection', 'keep-alive')])
    status, n, body, trouble = c.response(3)
    print('h2 connection field: %s %s' % (status, trouble))
    c.request(5, '/hello', extra=[('transfer-encoding', 'chunked')])
    status, n, body, trouble = c.response(5)
    print('h2 transfer-encoding field: %s %s' % (status, trouble))
    c.request(7, '/hello', extra=[('x-a', 'b\x00c')])
    status, n, body, trouble = c.response(7)
    print('h2 value with NUL: %s %s' % (status, trouble))
    c.request(9, '/hello', extra=[('x a', 'b')])
    status, n, body, trouble = c.response(9)
    print('h2 name with a space: %s %s' % (status, trouble))
    c.request(11, '/hello', extra=[('x-a', 'b\nc')])
    status, n, body, trouble = c.response(11)
    print('h2 value with LF: %s %s' % (status, trouble))
    c.request(13, '/hello')
    status, n, body, trouble = c.response(13)
    print('h2 then an ordinary request: %s %s' % (status, trouble))
    c.close()
    c = Raw(port)
    c.send(get(b'/quit'))
    c.response()
    c.close()


if __name__ == '__main__':
    main()
