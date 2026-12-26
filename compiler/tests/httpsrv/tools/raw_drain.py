#!/usr/bin/env python3
"""A server that is shut down while it works (F-04): `python raw_drain.py PORT` opens two idle connections (HTTP/1.1 and HTTP/2), two with a request in flight (one
of each, held 600 ms by the server) and one that stopped in the middle of a body, then asks the server of src/limits.sq to drain (grace 400 ms) and prints how each
connection ended: the idle ones at once, the requests in flight answered in full with `Connection: close` (GOAWAY), the stalled one cut when the grace is over, and no
new connection."""
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn  # noqa: E402
from raw_limits import Raw, get, status  # noqa: E402


def h2_wait_end(c, sid, wait=4):
    """Reads until the stream `sid` ended and the connection did: (status, body, GOAWAY code or None, last stream of the GOAWAY, closed)."""
    st, body, code, last = None, b'', None, None
    end = time.monotonic() + wait
    while time.monotonic() < end:
        f = c.read_frame(0.5)
        if f is None:
            if c.closed:
                break
            continue
        kind, flags, stream, payload = f
        if kind == 4 and not flags & 1:
            c.send(b'\x00\x00\x00\x04\x01\x00\x00\x00\x00')
        elif kind == 1:
            got = dict(c.dec.decode(payload))
            if stream == sid:
                st = got.get(':status', st)
        elif kind == 0 and stream == sid:
            body += payload
        elif kind == 7:
            last, code = struct.unpack('>II', payload[:8])
    return st, body.decode(), code, last, c.closed


def main():
    port = int(sys.argv[1])
    idle1 = Raw(port)
    idle1.send(get(b'/hello'))
    print('idle HTTP/1.1 before: %s' % status(idle1.response()))
    held1 = Raw(port)
    held1.send(get(b'/hold'))
    stalled = Raw(port)
    stalled.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n0123456789')
    idle2 = Conn(port)
    idle2.start()
    idle2.request(1, '/hello')
    print('idle HTTP/2 before: %s' % idle2.response(1)[0])
    held2 = Conn(port)
    held2.start()
    held2.request(1, '/hold')
    time.sleep(0.15)
    t = time.monotonic()
    c = Raw(port)
    c.send(get(b'/drain'))
    r = c.response()
    print('the request that starts it: %s connection=%s' % (status(r), r[1].get('connection', '-') if r else '-'))
    print('  closed %s' % c.ended()[0])
    c.close()
    done, took = idle1.ended(3)
    print('idle HTTP/1.1 after: closed %s quickly %s' % (done, took < 1.0))
    r = held1.response(5)
    print('in flight HTTP/1.1: %s %s connection=%s' % (status(r), r[2] if r else '', r[1].get('connection', '-') if r else '-'))
    print('  then closed %s' % held1.ended(3)[0])
    st, body, code, last, closed = h2_wait_end(idle2, 1, 3)
    print('idle HTTP/2 after: GOAWAY %s, closed %s' % (code, closed))
    st, body, code, last, closed = h2_wait_end(held2, 1, 4)
    print('in flight HTTP/2: %s %s, GOAWAY %s for stream %s, closed %s' % (st, body, code, last, closed))
    got = stalled.ended(3)
    print('stalled body: closed %s before the idle time %s, no status sent %s' % (got[0], time.monotonic() - t < 1.3, stalled.buf == b''))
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
    for k in (idle1, held1, stalled):
        k.close()
    idle2.close()
    held2.close()


if __name__ == '__main__':
    main()
