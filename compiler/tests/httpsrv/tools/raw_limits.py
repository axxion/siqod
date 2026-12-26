#!/usr/bin/env python3
"""The limits of the HTTP/1.1 server (F-04): `python raw_limits.py PORT` talks raw bytes to src/limits.sq (2 KiB of head, 20 headers, 1000 bytes of body, 700 ms for a
head, 1.5 s idle, 3 requests a connection, 8 connections) and prints what happened: statuses, who closed the connection and whether it was in time. The last
connection asks for /quit."""
import socket
import sys
import time


class Raw:
    def __init__(self, port, wait=5):
        self.s = socket.create_connection(('127.0.0.1', port), timeout=wait)
        self.buf = b''
        self.closed = False

    def send(self, data):
        try:
            self.s.sendall(data)
        except OSError:
            self.closed = True

    def fill(self, wait=5):
        self.s.settimeout(wait)
        try:
            more = self.s.recv(65536)
        except socket.timeout:
            return None
        except OSError:
            more = b''
        if not more:
            self.closed = True
            return False
        self.buf += more
        return True

    def response(self, wait=5):
        """The next response: (status line, headers as a dict in lowercase, body), or None when the connection ended or `wait` seconds passed before a whole one."""
        end = time.monotonic() + wait
        while b'\r\n\r\n' not in self.buf:
            left = end - time.monotonic()
            if left <= 0 or not self.fill(left):
                return None
        head, rest = self.buf.split(b'\r\n\r\n', 1)
        lines = head.decode('latin-1').split('\r\n')
        hs = {}
        for l in lines[1:]:
            k, v = l.split(':', 1)
            hs[k.strip().lower()] = v.strip()
        n = int(hs.get('content-length', '0'))
        while len(rest) < n:
            self.buf = head + b'\r\n\r\n' + rest
            left = end - time.monotonic()
            if left <= 0 or not self.fill(left):
                return None
            head, rest = self.buf.split(b'\r\n\r\n', 1)
        self.buf = rest[n:]
        return lines[0], hs, rest[:n].decode('latin-1')

    def ended(self, wait=3):
        """Whether the server closes the connection within `wait` seconds (what it still sends is dropped); and after how long."""
        t = time.monotonic()
        while time.monotonic() - t < wait:
            r = self.fill(max(0.05, wait - (time.monotonic() - t)))
            if r is False:
                return True, time.monotonic() - t
        return False, wait

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


def status(r):
    return r[0].split(' ', 1)[1] if r else 'none'


def get(path, extra=b'', version=b'HTTP/1.1'):
    return b'GET ' + path + b' ' + version + b'\r\nHost: x\r\n' + extra + b'\r\n'


def main():
    port = int(sys.argv[1])
    # An ordinary request, then the requests a connection may carry (3).
    c = Raw(port)
    for k in range(3):
        c.send(get(b'/hello'))
        r = c.response()
        print('request %d: %s connection=%s' % (k + 1, status(r), r[1].get('connection', 'keep-alive') if r else '-'))
    done, _ = c.ended()
    print('after the third: closed by the server %s' % done)
    c.close()
    # Pipelining: three requests in one write, answered in order; a body between them.
    c = Raw(port)
    c.send(get(b'/hello') + b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nabcde' + get(b'/nope'))
    print('pipelined:')
    got = [c.response() for _ in range(3)]
    print('  %s %s %s' % tuple(status(r) for r in got))
    print('  bodies: %s' % ' '.join(r[2] if r else '-' for r in got))
    c.close()
    # The head: a line, a header, a count over the limits.
    c = Raw(port)
    c.send(get(b'/' + b'a' * 3000))
    print('request line of 3000 bytes: %s' % status(c.response()))
    print('  closed %s' % c.ended()[0])
    c.close()
    c = Raw(port)
    c.send(get(b'/hello', b'X-Big: ' + b'b' * 3000 + b'\r\n'))
    print('header of 3000 bytes: %s' % status(c.response()))
    print('  closed %s' % c.ended()[0])
    c.close()
    c = Raw(port)
    c.send(get(b'/hello', b''.join(b'X-%d: v\r\n' % i for i in range(25))))
    print('25 headers: %s' % status(c.response()))
    c.close()
    c = Raw(port)
    c.send(get(b'/hello', b''.join(b'X-%d: v\r\n' % i for i in range(15))))
    print('15 headers: %s' % status(c.response()))
    c.close()
    # The body: Content-Length over the limit is refused before the body (and no 100 Continue), a chunked body past it as it comes.
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 5000\r\n\r\n')
    print('Content-Length 5000: %s' % status(c.response()))
    print('  closed %s' % c.ended()[0])
    c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 5000\r\nExpect: 100-continue\r\n\r\n')
    r = c.response()
    print('Content-Length 5000 with Expect: %s' % status(r))
    c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 1000\r\nExpect: 100-continue\r\n\r\n')
    c.fill()
    print('Expect with 1000 bytes: %s' % c.buf.split(b'\r\n')[0].decode())
    c.buf = b''
    c.send(b'x' * 1000)
    print('  then: %s %s' % (status(c.response()), 'ok'))
    c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n' + (b'200\r\n' + b'z' * 512 + b'\r\n') * 2 + b'0\r\n\r\n')
    r = c.response()
    print('chunked 1024 bytes: %s' % status(r))
    c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n' + (b'100\r\n' + b'z' * 256 + b'\r\n') * 3 + b'0\r\n\r\n')
    r = c.response()
    print('chunked 768 bytes: %s %s' % (status(r), r[2] if r else ''))
    c.close()
    # Chunked edge cases: an extension, capital hex digits, trailers, a bad size, no line end, both framings, another coding.
    cases = [
        ('extension and capitals', b'5;ext=1\r\nhello\r\nA\r\n0123456789\r\n0\r\nX-T: 1\r\n\r\n', 'POST'),
        ('bad size', b'zz\r\nhello\r\n0\r\n\r\n', 'POST'),
        ('no line end after a chunk', b'5\r\nhelloXX0\r\n\r\n', 'POST'),
        ('empty size', b'\r\nhello\r\n0\r\n\r\n', 'POST'),
    ]
    for name, body, _ in cases:
        c = Raw(port)
        c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n' + body)
        r = c.response()
        print('chunked %s: %s %s' % (name, status(r), r[2] if r else ''))
        c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n0\r\n\r\n')
    print('both framings: %s' % status(c.response()))
    c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: gzip\r\n\r\n')
    print('another coding: %s' % status(c.response()))
    c.close()
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: -1\r\n\r\n')
    print('negative length: %s' % status(c.response()))
    c.close()
    # A request that is a byte at a time past the time for a head: 408, closed.
    c = Raw(port)
    t = time.monotonic()
    for ch in b'GET /hello HTTP/1.1\r\nHost: slow\r\nX-A: b\r\n\r\n':
        c.send(bytes([ch]))
        time.sleep(0.2)
        if c.closed or c.fill(0.01) is not None:
            break
    r = c.response(1)
    waited = time.monotonic() - t
    print('slow head: %s in time %s' % (status(r), 0.6 < waited < 2.5))
    print('  closed %s' % c.ended()[0])
    c.close()
    # A connection that sends nothing is closed after the idle time, without a status.
    c = Raw(port)
    c.send(get(b'/hello'))
    c.response()
    ok, took = c.ended(4)
    print('idle: closed %s, in time %s, nothing sent %s' % (ok, 1.2 < took < 3.5, c.buf == b''))
    c.close()
    # A body that stops arriving: 408.
    c = Raw(port)
    c.send(b'POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n0123456789')
    t = time.monotonic()
    r = c.response(5)
    print('stalled body: %s in time %s' % (status(r), 1.2 < time.monotonic() - t < 3.5))
    c.close()
    # HTTP/1.0 closes after the answer.
    c = Raw(port)
    c.send(b'GET /hello HTTP/1.0\r\n\r\n')
    r = c.response()
    print('HTTP/1.0: %s connection=%s' % (status(r), r[1].get('connection', '-') if r else '-'))
    c.close()
    # Eight connections at once; the ninth is told 503; when one goes the next is let in.
    held = []
    for k in range(8):
        h = Raw(port)
        h.send(get(b'/hello'))
        h.response()
        held.append(h)
    ninth = Raw(port)
    ninth.send(get(b'/hello'))
    r = ninth.response()
    print('ninth connection: %s' % status(r))
    print('  retry-after %s' % (r[1].get('retry-after') if r else None))
    ninth.close()
    held[0].close()
    held[0] = None
    answer = None
    for _ in range(40):
        time.sleep(0.1)
        n = Raw(port)
        n.send(get(b'/hello'))
        r = n.response()
        n.close()
        if status(r) == '200 OK':
            answer = status(r)
            break
    print('after one left: %s' % answer)
    for h in held:
        if h:
            h.close()
    time.sleep(0.3)
    c = Raw(port)
    c.send(get(b'/quit'))
    print('quit: %s' % status(c.response()))
    c.close()


if __name__ == '__main__':
    main()
