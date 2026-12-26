#!/usr/bin/env python3
"""The limits of the HTTP/2 side of the server (F-04): `python raw_h2limits.py PORT` against src/limits.sq: the requests one connection carries (3, then GOAWAY), a body past
1000 bytes (the stream is reset), a header list past 2 KiB (the connection ends), the idle time (1.5 s), and a connection over the limit of 8. The last asks for /quit."""
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame  # noqa: E402


def main():
    port = int(sys.argv[1])
    c = Conn(port)
    c.start()
    for k in range(3):
        sid = 1 + 2 * k
        c.request(sid, '/hello')
        status, n, body, trouble = c.response(sid)
        print('request %d: %s %s %s' % (k + 1, status, body.decode(), trouble))
    print('after the third: GOAWAY %s' % c.goaway_code())
    c.close()
    # A body of 1500 bytes against a limit of 1000: the stream is reset, the connection goes on.
    c = Conn(port)
    c.start()
    c.request(1, '/echo', method='POST', end=False)
    c.send(frame(0, 0, 1, b'x' * 700) + frame(0, 1, 1, b'x' * 800))
    status, n, body, trouble = c.response(1)
    print('body of 1500 bytes: %s %s' % (status, trouble))
    c.request(3, '/echo', method='POST', end=False)
    c.send(frame(0, 1, 3, b'y' * 900))
    status, n, body, trouble = c.response(3)
    print('then 900 bytes on the same connection: %s %s' % (status, body.decode()))
    c.close()
    # A header list of 4 KiB against 2 KiB: the connection ends with a GOAWAY.
    c = Conn(port)
    c.start()
    c.request(1, '/hello', extra=[('x-big-%d' % i, 'v' * 200) for i in range(20)])
    print('header list of 4 KiB: GOAWAY %s' % c.goaway_code())
    c.close()
    # The idle time: nothing is sent for 1.5 s: GOAWAY or the end of the connection, after that time and not before.
    c = Conn(port)
    c.start()
    c.request(1, '/hello')
    c.response(1)
    t = time.monotonic()
    code = c.goaway_code()
    took = time.monotonic() - t
    print('idle: ended %s, in time %s' % (code, 1.0 < took < 4.0))
    c.close()
    # Over the limit of 8 connections: an h2c client gets the 503 of HTTP/1.1 (the server cannot know yet what it speaks), then the end.
    held = []
    for _ in range(8):
        h = Conn(port)
        h.start()
        h.request(1, '/hello')
        h.response(1)
        held.append(h)
    n = Conn(port)
    n.start()
    n.request(1, '/hello')
    n.s.settimeout(3)
    try:
        data = n.s.recv(100)
    except OSError:
        data = b''
    print('ninth connection: %s' % (data.split(b'\r\n')[0].decode('latin-1') if data else 'closed'))
    n.close()
    for h in held:
        h.close()
    time.sleep(0.3)
    c = Conn(port)
    c.start()
    c.request(1, '/quit')
    print('quit: %s' % c.response(1)[0])
    c.close()


if __name__ == '__main__':
    main()
