#!/usr/bin/env python3
"""Flow control and trailers of the server, from peers that do not behave: `python raw_flow.py "STREAM WHOLE" SCALE` against src/flow.sq. The peer keeps the windows the server gives it and
counts what it was allowed to send, so what it prints is what the server let it hold: a stream nobody reads stops at its window, the one that is read goes on beside others that are not, streams
that were reset give their windows back, padding too; bodies `serve` reads whole are let in as far as two of the largest fit; answers nobody reads stop the handlers. SCALE 1 is the whole test, 0 a small
one for the interpreter. The last asks for /quit."""
import select
import socket
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame, settings  # noqa: E402
from raw_limits import Raw  # noqa: E402

WINDOW = 65535


class Patient(Conn):
    """A connection whose sends never wait. The server reads a connection only when a handler does, so what the windows allow (1.3 MB in `unread`) may be more than the system keeps for a reader that does
    not read: 1.9 MB on Linux, 0.5 to 1.2 on macOS. A peer that waits in its send there cannot ask for the thing that would free it. What the socket does not take is kept here and goes on
    with the next read or send; the small send buffer makes that happen on every system and in every run."""

    def __init__(self, port):
        self.out = b''
        super().__init__(port)
        self.s.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 65536)

    def send(self, data):
        self.out += data
        self.flush()

    def flush(self):
        self.s.settimeout(0)
        try:
            while self.out:
                self.out = self.out[self.s.send(self.out[:65536]):]
        except BlockingIOError:
            pass
        except OSError:
            self.closed = True

    def read_frame(self, wait=3.0):
        end = time.monotonic() + wait
        while True:
            self.flush()
            left = max(0.0, end - time.monotonic())
            f = super().read_frame(0.0 if self.out else left)
            if f is not None or self.closed or not self.out or left == 0.0:
                return f
            select.select([self.s], [self.s], [], left)


class Peer:
    """An HTTP/2 client that keeps the windows: `give(sid, n)` queues n bytes of body, `turn` sends what may go and takes in what came."""

    def __init__(self, port, pairs=()):
        self.c = Patient(port)
        self.c.start(pairs)
        self.conn = WINDOW
        self.win, self.left, self.sent, self.fin = {}, {}, {}, {}
        self.status, self.body, self.rst, self.done = {}, {}, {}, set()
        self.away = None

    def open(self, sid, path, body=0, fin=True, extra=()):
        self.c.request(sid, path, method='POST' if body or not fin else 'GET', end=not body and fin, extra=extra)
        self.win[sid], self.left[sid], self.sent[sid], self.fin[sid] = WINDOW, body, 0, fin

    def drip(self, sid):
        """One byte of body on a stream whose handler waits for it."""
        self.win[sid] -= 1
        self.conn -= 1
        self.c.send(frame(0, 0, sid, b'd'))

    def push(self, size=16384):
        out = b''
        for sid in sorted(self.left):
            while self.left[sid] > 0 and sid not in self.rst:
                n = min(self.left[sid], self.win[sid], self.conn, size)
                if n <= 0:
                    break
                self.left[sid] -= n
                self.win[sid] -= n
                self.conn -= n
                self.sent[sid] += n
                out += frame(0, 1 if self.left[sid] == 0 and self.fin[sid] else 0, sid, b'b' * n)
        if out:
            self.c.send(out)
        return bool(out)

    def take(self, wait):
        f = self.c.read_frame(wait)
        if f is None:
            return False
        kind, flags, sid, p = f
        if kind == 8:
            n = struct.unpack('>I', p)[0]
            if sid == 0:
                self.conn += n
            else:
                self.win[sid] = self.win.get(sid, 0) + n
        elif kind == 4 and not flags & 1:
            self.c.send(settings([], ack=True))
        elif kind == 1:
            got = dict(self.c.dec.decode(p))
            self.status.setdefault(sid, got.get(':status'))
        elif kind == 0:
            self.body[sid] = self.body.get(sid, b'') + p
        elif kind == 3:
            self.rst[sid] = struct.unpack('>I', p)[0]
        elif kind == 7:
            self.away = struct.unpack('>II', p[:8])[1]
        if kind in (0, 1) and flags & 1:
            self.done.add(sid)
        return True

    def run(self, until, limit=60, quiet=None, size=16384):
        """Sends and reads until `until()`, `limit` seconds, or (`quiet`) that many seconds with nothing to do."""
        end, last = time.monotonic() + limit, time.monotonic()
        while not until() and time.monotonic() < end and not self.c.closed:
            busy = self.push(size)
            if self.take(0.0 if busy else 0.05) or busy:
                last = time.monotonic()
            elif quiet is not None and time.monotonic() - last > quiet:
                break
        return until()

    def answer(self, sid):
        return '%s %s' % (self.status.get(sid), self.body.get(sid, b'').decode('latin-1')[:80]) if sid in self.done else 'RST %s' % self.rst.get(sid)


def ask(port, path):
    p = Peer(port)
    p.open(1, path)
    p.run(lambda: 1 in p.done or 1 in p.rst)
    out = p.body.get(1, b'').decode()
    p.c.close()
    return out


def unread(port, big):
    p = Peer(port)
    p.open(1, '/hold', big)
    p.run(lambda: False, quiet=0.5)
    print('a body nobody reads: the server took %d bytes' % p.sent[1])
    # Beside it twenty more that nobody reads yet.
    for k in range(1, 21):
        p.open(1 + 2 * k, '/count', big if k == 1 else 100000)
    p.run(lambda: False, quiet=0.5)
    print('twenty more: %d bytes each at most, all %s' % (max(p.sent.values()), sum(p.sent.values()) == 21 * WINDOW))
    ask(port, '/go')
    p.run(lambda: len(p.done) == 21)
    print('read at last: %s, %s, all answered %s' % (p.answer(1) == '200 n=%d trailers=' % big, p.answer(3) == '200 n=%d trailers=' % big, len(p.done) == 21))
    p.c.close()


def reset(port, big):
    # The handler of stream 1 waits for a body that drips; 120 streams bring a window each and are reset, more than the connection's window holds. (The budget of resets is 100 and 100 a second.)
    p = Peer(port)
    p.open(1, '/count', 0, fin=False)
    sent = 0
    for k in range(1, 121):
        sid = 1 + 2 * k
        p.open(sid, '/count', WINDOW, fin=False)
        p.run(lambda: p.left[sid] == 0, limit=10)
        sent += p.sent[sid]
        p.c.send(frame(3, 0, sid, struct.pack('>I', 8)))
        p.drip(1)
        time.sleep(0.012)
    print('streams that were reset: %s bytes taken, connection open %s' % ('all' if sent == 120 * WINDOW else sent, p.away is None))
    p.left[1], p.fin[1] = big - 120, True
    p.run(lambda: 1 in p.done)
    print('  then the one that is read: %s' % (p.answer(1) == '200 n=%d trailers=' % big))
    # Bodies of requests that were answered before they ended.
    for k in range(121, 141):
        sid = 1 + 2 * k
        p.open(sid, '/early', 200000, fin=False)
        p.run(lambda: sid in p.done and sid in p.rst, limit=10)
    print('  answered before their body ended: %s, told to stop with %s' % (sum(p.answer(1 + 2 * k) == '200 early' for k in range(121, 141)), sorted(set(p.rst.values()))))
    p.open(1001, '/count', big)
    p.run(lambda: 1001 in p.done)
    print('  and a body after them: %s' % (p.answer(1001) == '200 n=%d trailers=' % big))
    p.c.close()


def padding(port, frames):
    # One byte of body and 255 of padding a frame: 257 bytes of window each.
    p = Peer(port)
    p.open(1, '/count', 0, fin=False)
    left = frames
    end = time.monotonic() + 60
    while left > 0 and time.monotonic() < end and not p.c.closed:
        out = b''
        while left > 0 and p.win[1] >= 257 and p.conn >= 257:
            left -= 1
            p.win[1] -= 257
            p.conn -= 257
            out += frame(0, 8 | (1 if left == 0 else 0), 1, b'\xff' + b'p' + b'\0' * 255)
        if out:
            p.c.send(out)
        p.take(0.0 if out else 0.05)
    p.run(lambda: 1 in p.done, limit=20)
    print('padded frames: %s' % (p.answer(1) == '200 n=%d trailers=' % frames))
    p.c.close()


def crumbs(port, streams):
    # Bodies nobody reads yet that come a byte at a time.
    p = Peer(port)
    p.open(1, '/count', 0, fin=False)
    for k in range(1, streams + 1):
        p.open(1 + 2 * k, '/count', 0, fin=False)
    p.run(lambda: p.conn > streams * WINDOW, limit=10)
    n = WINDOW - 1
    for k in range(1, streams + 1):
        sid = 1 + 2 * k
        p.c.send(frame(0, 0, sid, b'c') * n)
        p.drip(1)
        p.left[sid], p.fin[sid] = 1, True
        p.win[sid] -= n
        p.conn -= n
        while p.take(0.0):
            pass
    p.left[1], p.fin[1] = 1, True
    p.run(lambda: len(p.done) == streams + 1)
    print('bodies a byte at a time: %s of %d' % (sum(p.answer(1 + 2 * k) == '200 n=%d trailers=' % WINDOW for k in range(1, streams + 1)), streams))
    p.c.close()


def stalled(port):
    # An answer whose reader never gives a window, from a peer that keeps the connection busy: the handler is given up after the idle time and the next request is answered.
    p = Peer(port)
    p.c.send(frame(8, 0, 0, struct.pack('>I', 1000000)))
    p.open(1, '/gen')
    p.open(3, '/early')
    t = time.monotonic()
    while 3 not in p.done and time.monotonic() - t < 60:
        p.c.send(frame(6, 0, 0, b'12345678'))
        end = time.monotonic() + 0.3
        while time.monotonic() < end:
            p.take(0.05)
    took = time.monotonic() - t
    print('an answer nobody reads: %d bytes came, then RST %s; the next request: %s, in time %s' % (len(p.body.get(1, b'')), p.rst.get(1), p.answer(3), 9 < took < 40))
    # The same for a request body that never comes.
    p.open(5, '/count', 10, fin=False)
    p.open(7, '/early')
    t = time.monotonic()
    while 7 not in p.done and time.monotonic() - t < 60:
        p.c.send(frame(6, 0, 0, b'12345678'))
        end = time.monotonic() + 0.3
        while time.monotonic() < end:
            p.push()
            p.take(0.05)
    print('a body that stops: %s; the next request: %s' % (p.answer(5), p.answer(7)))
    p.c.close()


def whole(port, top, streams):
    # Bodies `serve` reads whole, none of which ends: two of the largest are let in, of the others a window each.
    p = Peer(port)
    for k in range(streams):
        p.open(1 + 2 * k, '/x', top, fin=False)
    for sid in p.left:
        p.left[sid] = top - 1
    p.run(lambda: False, quiet=0.7)
    big = [s for s, n in p.sent.items() if n == top - 1]
    print('bodies read whole: %d of %d let in, %s bytes of each other' % (len(big), streams, sorted(set(n for s, n in p.sent.items() if s not in big))))
    # One of the two ends: a third is let in, though the other stays slow.
    p.left[3], p.fin[3] = 1, True
    p.run(lambda: 3 in p.done and p.sent[5] == top - 1)
    print('  one ended: %s; the next was let in: %s' % (p.answer(3) == '200 POST n=%d trailers= as header=false' % top, p.sent[5] == top - 1))
    # A small body beside them needs no place.
    p.open(901, '/x', 60000)
    p.run(lambda: 901 in p.done)
    print('  a small one beside them: %s' % p.answer(901))
    # Those that stopped are cut after the idle time while the connection is busy, and the rest go on.
    t = time.monotonic()
    while 1 not in p.rst and time.monotonic() - t < 60:
        p.c.send(frame(6, 0, 0, b'12345678'))
        p.run(lambda: 1 in p.rst, limit=0.2)
    print('  the slow one: RST %s' % p.rst.get(1))
    p.c.close()


def answers(port, streams, size):
    # Large answers to a peer that gives no window but the first.
    p = Peer(port)
    before = int(ask(port, '/made'))
    for k in range(streams):
        p.open(1 + 2 * k, '/big?n=%d' % size)
    p.run(lambda: False, quiet=0.7)
    made = int(ask(port, '/made')) - before
    print('answers nobody reads: %d of %d made' % (made, streams))
    # Read at last: all of them come.
    p.c.send(frame(8, 0, 0, struct.pack('>I', 2**31 - 1 - WINDOW)))
    for k in range(streams):
        p.c.send(frame(8, 0, 1 + 2 * k, struct.pack('>I', 2**30)))
    sizes = {}
    end = time.monotonic() + 90
    ended = set()
    while len(ended) < streams and time.monotonic() < end:
        f = p.c.read_frame(30)
        if f is None:
            break
        if f[0] == 0:
            sizes[f[2]] = sizes.get(f[2], 0) + len(f[3])
            if f[1] & 1:
                ended.add(f[2])
    for sid, b in p.body.items():
        sizes[sid] = sizes.get(sid, 0) + len(b)
    print('  read at last: %s' % (len(ended) == streams and set(sizes.values()) == {size}))
    p.c.close()


def h1(port, trailers):
    c = Raw(port)
    c.send(b'POST /x HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n' + trailers + b'\r\nGET /y HTTP/1.1\r\nHost: x\r\n\r\n')
    a = c.response()
    b = c.response(3) if a else None
    c.close()
    return '%s | %s' % (a and (a[0].split(' ')[1] + ' ' + a[2]), b and b[0].split(' ')[1])


def h2(port, fields, length=None):
    c = Conn(port)
    c.start()
    c.request(1, '/x', method='POST', end=False, extra=[('content-length', str(length))] if length is not None else [])
    c.send(frame(0, 0, 1, b'hello'))
    c.trailers(1, fields)
    status, n, body, trouble = c.response(1, wait=30.0)
    c.request(3, '/x')
    again = c.response(3, wait=30.0)
    c.close()
    return '%s %s %s | %s' % (status, body.decode(), trouble, again[0])


def trailers(ports):
    for name, port in zip(('stream', 'whole'), ports):
        print('%s, trailers: %s' % (name, h1(port, b'X-Sum: 4 \r\nx-b:\r\n')))
        for t in (b'Content-Length: 3\r\n', b'Host: y\r\n', b'AUTHORIZATION: z\r\n', b'Transfer-Encoding: chunked\r\n', b'no colon\r\n', b'X : 1\r\n', b' folded: 1\r\n', b':sent-after-x: 1\r\n', b'X: \x01\r\n'):
            print('  %s: %s' % (t.strip().decode(), h1(port, t)))
        print('%s h2, trailers: %s' % (name, h2(port, [('x-sum', '4'), ('x-b', '')], 5)))
        print('  content-length of 6: %s' % h2(port, [('x-sum', '4')], 6))
        for f in (('content-length', '5'), ('host', 'y'), ('cookie', 'z'), ('te', 'trailers')):
            print('  %s: %s' % (f[0], h2(port, [f])))
        print('  101 fields: %s' % h2(port, [('x-%d' % i, 'v') for i in range(101)]))


def mirror(port):
    """A handler that answers with the headers of its request: nothing of the library's own names goes out, and no trailers."""
    c = Conn(port)
    c.start()
    c.request(1, '/mirror', method='POST', end=False, extra=[('x-a', 'b')])
    c.trailers(1, [('x-sum', '4')])
    blocks = []
    while True:
        f = c.read_frame(30)
        if f is None:
            break
        if f[0] == 1:
            blocks.append(c.dec.decode(f[3]))
        if f[0] in (0, 1) and f[1] & 1:
            break
    c.close()
    print('headers sent back: %s' % [sorted(k for k, _ in b if k != 'content-length') for b in blocks])


def main():
    ports = [int(x) for x in sys.argv[1].split()]
    full = sys.argv[2] == '1'
    trailers(ports)
    mirror(ports[1])
    unread(ports[0], 1048576 if full else 300000)
    padding(ports[0], 5000 if full else 600)
    reset(ports[0], 1048576 if full else 300000)
    stalled(ports[0])
    if full:
        crumbs(ports[0], 30)
        whole(ports[1], 8388608, 40)
        answers(ports[1], 24, 4194304)
    c = Raw(ports[0])
    c.send(b'GET /quit HTTP/1.1\r\nHost: x\r\n\r\n')
    print('quit: %s' % c.response()[0])
    c.close()


if __name__ == '__main__':
    main()
