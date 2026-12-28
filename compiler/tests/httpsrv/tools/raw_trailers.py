#!/usr/bin/env python3
"""The trailers of a chunked request body (9.663, F-017 of the third review): `python raw_trailers.py PORT PATH ORDINARY [h2]` posts chunked bodies whose trailer fields are 59,400 and 70,290 bytes in 99 lines
(each line is under any line limit; together they are below and above the 64 KiB of the rule) to PATH of src/limits.sq (`/echo`: `serve`, the whole body in memory) or of src/stream.sq (`/sink`:
`serve_stream`, the body in pieces), and after each asks ORDINARY on a new connection; it prints what the server answered: the one rule decides for both paths. With `h2` the same trailers go as a HEADERS block with CONTINUATION frames to the
HTTP/2 side of the server. The last asks for /quit."""
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame  # noqa: E402
from raw_limits import Raw, get  # noqa: E402


def trailer_lines(size):
    return b''.join(b'X-T%d: ' % i + b'y' * size + b'\r\n' for i in range(99))


def post(path, size):
    return b'POST %s HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n' % path.encode() + trailer_lines(size) + b'\r\n'


def answer(port, data):
    c = Raw(port)
    c.send(data)
    r = c.response()
    end = time.monotonic() + 2
    while not c.closed and time.monotonic() < end and c.fill(0.2) is not False:
        pass
    closed = c.closed
    c.close()
    return r, closed


def main():
    port, path, ordinary = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    for size in (600, 700):
        r, closed = answer(port, post(path, size))
        total = len(trailer_lines(size))
        print('99 trailer lines of %d bytes (%s in all): %s, closed %s' % (size, format(total, ','), r[0] if r else 'no answer', closed))
        c = Raw(port)
        c.send(get(ordinary.encode()))
        again = c.response()
        c.close()
        print('  then an ordinary request: %s' % (again[0] if again else None))
    if len(sys.argv) > 4 and sys.argv[4] == 'h2':
        for size in (300, 700):
            x = Conn(port)
            x.start()
            x.request(1, path, method='POST', end=False)
            x.send(frame(0, 0, 1, b'hello'))
            x.trailers(1, [('x-t%d' % i, 'y' * size) for i in range(99)])
            status, n, body, trouble = x.response(1, wait=30.0)
            print('h2, 99 trailer fields of %d bytes: %s %s' % (size, status, trouble))
    c = Raw(port)
    c.send(get(b'/quit'))
    c.response()
    c.close()


main()
