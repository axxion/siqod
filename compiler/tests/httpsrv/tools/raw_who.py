#!/usr/bin/env python3
"""Peer address (F-03): `python raw_who.py PORT` asks the server of src/srv.sq who it thinks the client is, over HTTP/1.1 (two requests on one
connection), HTTP/2 and with a forged `:remote-addr`, and checks the answer against the client's own socket name."""
import socket
import sys

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame  # noqa: E402


def read_response(s, buf=b''):
    while b'\r\n\r\n' not in buf:
        more = s.recv(65536)
        if not more:
            return None, buf
        buf += more
    head, rest = buf.split(b'\r\n\r\n', 1)
    lines = head.decode('latin-1').split('\r\n')
    n = 0
    for l in lines[1:]:
        if l.lower().startswith('content-length:'):
            n = int(l.split(':')[1])
    while len(rest) < n:
        more = s.recv(65536)
        if not more:
            break
        rest += more
    return (lines[0], rest[:n].decode('latin-1')), rest[n:]


def main():
    port = int(sys.argv[1])
    s = socket.create_connection(('127.0.0.1', port), timeout=5)
    mine = '127.0.0.1:%d' % s.getsockname()[1]
    left = b''
    for k in range(2):
        s.sendall(b'GET /who HTTP/1.1\r\nHost: x\r\n\r\n')
        got, left = read_response(s, left)
        print('h1 request %d: %s %s' % (k, got[0], 'same as the socket' if got[1] == mine else 'WRONG ' + got[1] + ' want ' + mine))
    s.sendall(b'GET /headers HTTP/1.1\r\nHost: x\r\n\r\n')
    got, left = read_response(s, left)
    print('h1 pseudo headers seen: %s' % got[1])
    s.close()
    # A header a client makes up for the address: refused, as any name that is not a name.
    s = socket.create_connection(('127.0.0.1', port), timeout=5)
    s.sendall(b'GET /who HTTP/1.1\r\nHost: x\r\n:remote-addr: 6.6.6.6:1\r\n\r\n')
    got, left = read_response(s)
    print('h1 forged header: %s' % got[0])
    s.close()
    s = socket.create_connection(('127.0.0.1', port), timeout=5)
    s.sendall(b'GET /who HTTP/1.1\r\nHost: x\r\nX-Remote-Addr: 6.6.6.6:1\r\n\r\n')
    got, left = read_response(s)
    print('h1 other header: %s %s' % (got[0], 'same as the socket' if got[1] == '127.0.0.1:%d' % s.getsockname()[1] else 'WRONG ' + got[1]))
    s.close()
    # HTTP/2 over h2c: the address of the connection; a forged pseudo header is a stream error.
    c = Conn(port)
    c.start()
    mine = '127.0.0.1:%d' % c.s.getsockname()[1]
    c.request(1, '/who')
    status, n, body, trouble = c.response(1)
    print('h2 request: %s %s' % (status, 'same as the socket' if body.decode() == mine else 'WRONG ' + body.decode()))
    c.request(3, '/headers')
    status, n, body, trouble = c.response(3)
    print('h2 pseudo headers seen: %s' % body.decode())
    c.request(5, '/who', extra=[(':remote-addr', '6.6.6.6:1')])
    status, n, body, trouble = c.response(5)
    print('h2 forged pseudo header: %s %s' % (status, trouble))
    c.close()
    c = Conn(port)
    c.start()
    c.request(1, '/quit')
    c.response(1)
    c.close()


if __name__ == '__main__':
    main()
