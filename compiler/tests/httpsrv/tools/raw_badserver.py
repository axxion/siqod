#!/usr/bin/env python3
"""Bad responses to the client of std.http (9.268c, d): `python raw_badserver.py PORTFILE` listens on a port it chooses (written to PORTFILE) and answers
`GET /N` with the Nth response of CASES, each framed so that a reader that took the head would get 200 and `hi`. After each, the client sends `GET /ok` on
the same Client; the server notes whether that came on the connection of the bad answer (a kept connection) or on a new one. It prints one line a case when
`GET /quit` arrives: whether the next request came on a new connection (the client must not reuse a connection after a head that it refused)."""
import socket
import sys
import threading

OKHEAD = b'HTTP/1.1 200 OK\r\nContent-Length: 2\r\n'
TRAILERS = b'X-T: 1\r\n' * 101


def fields(size):
    return b''.join(b'X-T%d: ' % i + b'y' * size + b'\r\n' for i in range(99))


CASES = [
    ('a good response', OKHEAD + b'\r\nhi'),
    ('a tab inside a value', OKHEAD + b'X-T: a\tb\r\n\r\nhi'),
    ('1,000 bytes of extension and 100 trailer lines', b'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2;' + b'e' * 1000 + b'\r\nhi\r\n0\r\n' + b'X-T: 1\r\n' * 100 + b'\r\n'),
    ('a bare LF in the head', b'HTTP/1.1 200 OK\nContent-Length: 2\n\nhi'),
    ('a bare LF in the head, lenient client', b'HTTP/1.1 200 OK\nContent-Length: 2\n\nhi'),
    ('a bare CR in a value', OKHEAD + b'X-A: b\rc\r\n\r\nhi'),
    ('NUL in a value', OKHEAD + b'X-A: b\x00c\r\n\r\nhi'),
    ('DEL in a value', OKHEAD + b'X-A: b\x7fc\r\n\r\nhi'),
    ('a name with a control character', OKHEAD + b'X\x01A: b\r\n\r\nhi'),
    ('a name that is not a token', OKHEAD + b'X(A: b\r\n\r\nhi'),
    ('101 trailer lines', b'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n0\r\n' + TRAILERS + b'\r\n'),
    ('a chunk extension of 1,100 bytes', b'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2;' + b'e' * 1100 + b'\r\nhi\r\n0\r\n\r\n'),
    ('a bare CR in a value, lenient client', OKHEAD + b'X-A: b\rc\r\n\r\nhi'),
    # 9.663: the 64 KiB of the trailers together (99 lines of 600 bytes are 60,281, of 700 are 70,181).
    ('99 trailer lines of 600 bytes', b'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n0\r\n' + fields(600) + b'\r\n'),
    ('99 trailer lines of 700 bytes', b'HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n0\r\n' + fields(700) + b'\r\n'),
]
GOOD = b'HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok'

log = []
lock = threading.Lock()
quit_event = threading.Event()


def serve(conn, ident):
    conn.settimeout(8)
    buf = b''
    try:
        while True:
            while b'\r\n\r\n' not in buf:
                more = conn.recv(65536)
                if not more:
                    return
                buf += more
            head, buf = buf.split(b'\r\n\r\n', 1)
            path = head.split(b' ')[1].decode()
            with lock:
                log.append((ident, path))
            if path == '/quit':
                conn.sendall(b'HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
                quit_event.set()
                return
            if path == '/ok':
                conn.sendall(GOOD)
            else:
                conn.sendall(CASES[int(path[1:])][1])
    except OSError:
        return
    finally:
        conn.close()


def main():
    ls = socket.socket()
    ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    ls.bind(('127.0.0.1', 0))
    ls.listen(16)
    ls.settimeout(0.2)
    with open(sys.argv[1], 'w') as f:
        f.write(str(ls.getsockname()[1]))
    ident = 0
    while not quit_event.is_set():
        try:
            conn, _ = ls.accept()
        except socket.timeout:
            continue
        ident += 1
        threading.Thread(target=serve, args=(conn, ident), daemon=True).start()
    ls.close()
    for n, (name, _) in enumerate(CASES):
        mine = [i for i, (c, p) in enumerate(log) if p == '/%d' % n]
        if not mine:
            print('%d %s: never asked' % (n, name))
            continue
        at = mine[0]
        after = [(c, p) for c, p in log[at + 1:] if p in ('/ok', '/quit') or p.startswith('/')]
        nxt = after[0] if after else None
        print('%d %s: next request %s' % (n, name, 'none' if nxt is None else ('on a new connection' if nxt[0] != log[at][0] else 'on the same connection')))


if __name__ == '__main__':
    main()
