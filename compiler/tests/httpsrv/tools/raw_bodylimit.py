#!/usr/bin/env python3
"""The default limit of a request body (S2): `python raw_bodylimit.py PORT MEGABYTES` sends a POST of that many megabytes to src/srv.sq (default limits: 8 MiB), with a
length and chunked, and sees 413 at once (the length) or after the limit (chunked), never a 200. A body under the limit is answered. The test that runs it measures the memory
of the server. The last asks for /quit."""
import select
import socket
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from raw_limits import Raw, get, status  # noqa: E402

MIB = 1 << 20
# How long an answer may take before the run counts as hung. It says nothing about speed: the interpreted server takes over 20 s of a loaded machine to read
# a body of 4 MiB, and a wait ends as soon as the answer or the end of the connection is there.
HUNG = 600


def push(c, data):
    """Sends what the server will take; stops when it has gone (it answers 413 and closes)."""
    try:
        c.s.sendall(data)
        return True
    except OSError:
        return False


def main():
    port = int(sys.argv[1])
    total = int(sys.argv[2]) * MIB
    c = Raw(port, wait=HUNG)
    c.send(b'POST /len HTTP/1.1\r\nHost: x\r\nContent-Length: %d\r\n\r\n' % total)
    r = c.response(HUNG)
    print('length of %s: %s' % ('the size' if total > 8 * MIB else '?', status(r)))
    sent = 0
    while sent < total and push(c, b'x' * MIB):
        sent += MIB
    c.close()
    c = Raw(port, wait=HUNG)
    c.send(b'POST /len HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n')
    sent = 0
    ok = True
    while sent < total and ok:
        # Stops when the answer has come: a connection closed with bytes unread would lose it.
        if select.select([c.s], [], [], 0)[0]:
            break
        ok = push(c, b'100000\r\n' + b'x' * MIB + b'\r\n')
        sent += MIB
    r = c.response(HUNG)
    print('chunked: %s' % status(r))
    c.close()
    c = Raw(port, wait=HUNG)
    body = b'y' * (4 * MIB)
    c.send(b'POST /len HTTP/1.1\r\nHost: x\r\nContent-Length: %d\r\n\r\n' % len(body) + body)
    r = c.response(HUNG)
    print('4 MiB: %s %s' % (status(r), r[2] if r else ''))
    c.close()
    c = Raw(port)
    c.send(get(b'/quit'))
    c.response(HUNG)
    c.close()


if __name__ == '__main__':
    main()
