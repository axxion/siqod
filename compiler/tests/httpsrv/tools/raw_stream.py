#!/usr/bin/env python3
"""Streaming bodies (F-05): `python raw_stream.py PORT` against src/stream.sq. HTTP/1.1 over raw sockets (content-length and chunked bodies in, chunked and sized
bodies out, trailers, 100-continue, a response that starts before the request ends, server-sent events, a client that goes away, the limit of a body, a body the
handler did not read, pipelining, HTTP/1.0, HEAD), then HTTP/2 over frames written by hand (the same, with the flow-control windows obeyed). The last asks for /quit."""
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn, frame, settings  # noqa: E402
from raw_limits import Raw, status  # noqa: E402

CRLF = b'\r\n'


def pattern(frm, n):
    return bytes(((frm + i) * 7) % 251 for i in range(n))


def req(method, path, headers=(), body=None, version='HTTP/1.1'):
    h = '%s %s %s\r\nHost: x\r\n' % (method, path, version)
    for k, v in headers:
        h += '%s: %s\r\n' % (k, v)
    return h.encode() + CRLF + (body or b'')


def line_of(c, end):
    """The next line of `c.buf` (without its end), or None when the connection ended."""
    while CRLF not in c.buf:
        if not c.fill(max(0.05, end - time.monotonic())):
            return None
    line, c.buf = c.buf.split(CRLF, 1)
    return line


def chunked_body(c, wait=5):
    """Reads a chunked body off `c.buf` and the socket: (body, trailers dict, pieces), the body None when the connection ended."""
    out, pieces, trailers = b'', 0, {}
    end = time.monotonic() + wait
    while True:
        line = line_of(c, end)
        if line is None:
            return None, trailers, pieces
        n = int(line.split(b';')[0], 16)
        if n == 0:
            while True:
                line = line_of(c, end)
                if line is None:
                    return None, trailers, pieces
                if line == b'':
                    return out, trailers, pieces
                k, v = line.decode().split(':', 1)
                trailers[k.strip().lower()] = v.strip()
        while len(c.buf) < n + 2:
            if not c.fill(max(0.05, end - time.monotonic())):
                return None, trailers, pieces
        out += c.buf[:n]
        c.buf = c.buf[n + 2:]
        pieces += 1


def read_chunk(c, wait=3):
    """The next chunk of a chunked body, as soon as it is whole."""
    end = time.monotonic() + wait
    while True:
        if CRLF in c.buf:
            line, rest = c.buf.split(CRLF, 1)
            n = int(line.split(b';')[0], 16)
            if len(rest) >= n + 2:
                c.buf = rest[n + 2:]
                return rest[:n]
        if not c.fill(max(0.05, end - time.monotonic())):
            return None


def head_of(c, wait=5):
    """The head of a response without reading its body: (status line, headers)."""
    end = time.monotonic() + wait
    while CRLF + CRLF not in c.buf:
        if not c.fill(max(0.05, end - time.monotonic())):
            return None, {}
    head, c.buf = c.buf.split(CRLF + CRLF, 1)
    lines = head.decode('latin-1').split('\r\n')
    hs = {}
    for l in lines[1:]:
        k, v = l.split(':', 1)
        hs[k.strip().lower()] = v.strip()
    return lines[0], hs


def h1():
    port = int(sys.argv[1])
    c = Raw(port)
    c.send(req('GET', '/whole'))
    print('whole: %s' % (c.response() or ('', '', ''))[2])
    # A body with a length, in pieces, the server reads as they come.
    body = pattern(0, 300000)
    c.send(req('POST', '/sink', [('Content-Length', len(body))]))
    for i in range(0, len(body), 50000):
        c.send(body[i:i + 50000])
        time.sleep(0.02)
    print('sink, content-length: %s' % c.response()[2])
    # 100-continue: the head first, the answer to it, then the body.
    c.send(req('POST', '/sink', [('Content-Length', 200000), ('Expect', '100-continue')]))
    line, hs = head_of(c)
    print('expect: %s' % line)
    c.send(pattern(0, 200000))
    print('  then: %s' % c.response()[2])
    # Chunked, with extensions and trailers.
    msg = req('POST', '/sink', [('Transfer-Encoding', 'chunked')])
    for i in range(0, 100000, 25000):
        p = pattern(i, 25000)
        msg += b'%x;ext=1\r\n' % len(p) + p + CRLF
    msg += b'0\r\nX-T: 1\r\n\r\n'
    c.send(msg)
    print('sink, chunked: %s' % c.response()[2])
    # The response starts before the request ends: an echo.
    c.send(req('POST', '/echo', [('Transfer-Encoding', 'chunked')]))
    line, hs = head_of(c)
    print('echo head: %s te=%s' % (line, hs.get('transfer-encoding')))
    got = b''
    for i in range(3):
        p = pattern(i * 1000, 1000)
        c.send(b'%x\r\n' % len(p) + p + CRLF)
        piece = read_chunk(c)
        got += piece or b''
        print('  echoed piece %d: %d bytes, before the request ended' % (i, len(piece or b'')))
    c.send(b'0\r\n\r\n')
    out, trailers, _ = chunked_body(c)
    print('  end: rest %d bytes, trailers %s, same bytes %s' % (len(out or b''), trailers, got + (out or b'') == b''.join(pattern(i * 1000, 1000) for i in range(3))))
    # Making a response: chunked with trailers, and sized.
    c.send(req('GET', '/gen?n=200000'))
    line, hs = head_of(c)
    out, trailers, pieces = chunked_body(c)
    print('gen chunked: %s te=%s %d bytes in %s pieces, same %s, trailers %s' % (line, hs.get('transfer-encoding'), len(out), 'many' if pieces > 1 else 'one', out == pattern(0, 200000), trailers))
    c.send(req('GET', '/gen?n=200000&sized=1'))
    line, hs = head_of(c)
    while len(c.buf) < 200000:
        if not c.fill(5):
            break
    print('gen sized: %s length=%s te=%s same %s' % (line, hs.get('content-length'), hs.get('transfer-encoding'), c.buf[:200000] == pattern(0, 200000)))
    c.buf = c.buf[200000:]
    # The closure form, an empty write ignored.
    c.send(req('GET', '/stream'))
    line, hs = head_of(c)
    out, trailers, pieces = chunked_body(c)
    print('stream: %s x-a=%s %s in %d pieces' % (line, hs.get('x-a'), out.decode(), pieces))
    # HEAD: the head and no body, and the connection goes on.
    c.send(req('HEAD', '/gen?n=1000') + req('GET', '/whole'))
    line, hs = head_of(c)
    print('head: %s te=%s' % (line, hs.get('transfer-encoding')))
    print('  then: %s' % (c.response() or ('', '', ''))[2])
    # Pipelining: three in one write.
    c.send(req('GET', '/whole') * 3)
    print('pipelined: %s' % ' '.join((c.response() or ('', '', 'none'))[2] for _ in range(3)))
    # A body the handler did not read (5000 bytes): read and dropped, the next request is answered.
    c.send(req('POST', '/unread', [('Content-Length', 5000)], b'u' * 5000) + req('GET', '/whole'))
    print('unread 5000: %s | %s' % ((c.response() or ('', '', ''))[2], (c.response() or ('', '', ''))[2]))
    c.close()
    # A body of 8 MB that is not read: answered, then the connection is closed.
    c = Raw(port)
    c.send(req('POST', '/unread', [('Content-Length', 8000000)]))
    c.send(b'u' * 100000)
    r = c.response()
    print('unread 8 MB: %s, connection closed after %s' % (r[2] if r else None, c.ended(3)[0]))
    c.close()
    # The limit of a handler: 413 when it returns without an answer.
    c = Raw(port)
    c.send(req('POST', '/limit', [('Content-Length', 50)], b'l' * 50))
    print('limit 50: %s' % status(c.response()))
    c.send(req('POST', '/limit', [('Content-Length', 150)], b'l' * 150))
    r = c.response()
    print('limit 150: %s' % status(r))
    c.close()
    c = Raw(port)
    c.send(req('GET', '/silent'))
    print('silent: %s' % status(c.response()))
    c.close()
    # HTTP/1.0: no chunked, the body goes to the end of the connection.
    c = Raw(port)
    c.send(req('GET', '/gen?n=100000', version='HTTP/1.0'))
    line, hs = head_of(c)
    while c.fill(3):
        pass
    print('HTTP/1.0: %s te=%s connection=%s %d bytes, same %s' % (line, hs.get('transfer-encoding'), hs.get('connection'), len(c.buf), c.buf == pattern(0, 100000)))
    c.close()
    # Server-sent events arrive as they are made.
    c = Raw(port)
    c.send(req('GET', '/sse'))
    line, hs = head_of(c)
    times = []
    text = b''
    t0 = time.monotonic()
    while text.count(b'data:') < 5:
        if not c.fill(3):
            break
        if c.buf:
            text += c.buf
            times.append(time.monotonic() - t0)
            c.buf = b''
    print('sse: %s %s, events came over %s' % (line, hs.get('content-type'), 'time' if times and times[-1] - times[0] > 0.08 else 'no time'))
    c.close()
    # A client that goes away: the handler learns (a write fails or `cancelled`), within a few seconds.
    c = Raw(port)
    c.send(req('GET', '/forever'))
    head_of(c)
    c.fill(2)
    c.close()
    seen = '0'
    for _ in range(40):
        time.sleep(0.1)
        d = Raw(port)
        d.send(req('GET', '/cancels'))
        seen = d.response()[2]
        d.close()
        if seen != '0':
            break
    print('cancelled: %s' % ('seen' if seen != '0' else 'not seen'))


class H2:
    def __init__(self, port):
        self.c = Conn(port)
        self.c.start()
        self.win_c = 65535
        self.win_s = {}
        self.resp = {}
        # Count the DATA that arrives instead of keeping it.
        self.discard = False

    def info(self, sid):
        return self.resp.setdefault(sid, {'status': None, 'body': b'', 'trailers': {}, 'headers': {}, 'rst': None, 'end': False, 'frames': 0})

    def pump(self, wait):
        f = self.c.read_frame(wait)
        if f is None:
            return None
        kind, flags, sid, payload = f
        if kind == 4 and not flags & 1:
            self.c.send(settings([], ack=True))
        elif kind == 8:
            inc = struct.unpack('>I', payload)[0] & 0x7fffffff
            if sid == 0:
                self.win_c += inc
            else:
                self.win_s[sid] = self.win_s.get(sid, 65535) + inc
        elif kind == 1:
            fields = dict(self.c.dec.decode(payload))
            r = self.info(sid)
            if r['status'] is None:
                r['status'] = fields.get(':status')
                r['headers'] = fields
            else:
                r['trailers'] = fields
            if flags & 1:
                r['end'] = True
        elif kind == 0:
            r = self.info(sid)
            if self.discard:
                r['count'] = r.get('count', 0) + len(payload)
                if 'first' not in r and payload:
                    r['first'] = payload[:16]
            else:
                r['body'] += payload
            r['frames'] += 1
            if payload:
                # The windows are given back at once, so the server may send on.
                self.c.send(frame(8, 0, 0, struct.pack('>I', len(payload))) + frame(8, 0, sid, struct.pack('>I', len(payload))))
            if flags & 1:
                r['end'] = True
        elif kind == 3:
            self.info(sid)['rst'] = struct.unpack('>I', payload)[0]
            self.info(sid)['end'] = True
        return f

    def send_body(self, sid, data, end=True):
        sent = 0
        while sent < len(data):
            self.pump(0.0)
            n = min(16384, len(data) - sent, self.win_c, self.win_s.get(sid, 65535))
            if n <= 0:
                self.pump(2.0)
                continue
            last = end and sent + n == len(data)
            self.c.send(frame(0, 1 if last else 0, sid, data[sent:sent + n]))
            sent += n
            self.win_c -= n
            self.win_s[sid] = self.win_s.get(sid, 65535) - n
        if end and not data:
            self.c.send(frame(0, 1, sid, b''))

    def wait_end(self, sid, wait=8):
        end = time.monotonic() + wait
        while not self.info(sid)['end'] and time.monotonic() < end:
            self.pump(0.2)
        return self.info(sid)


def h2():
    port = int(sys.argv[1])
    x = H2(port)
    x.c.request(1, '/whole')
    r = x.wait_end(1)
    print('h2 whole: %s %s' % (r['status'], r['body'].decode()))
    body = pattern(0, 300000)
    x.c.request(3, '/sink', method='POST', end=False)
    x.send_body(3, body)
    r = x.wait_end(3)
    print('h2 sink: %s %s' % (r['status'], r['body'].decode()))
    # The response starts before the request ends.
    x.c.request(5, '/echo', method='POST', end=False)
    for i in range(3):
        x.send_body(5, pattern(i * 1000, 1000), end=False)
        t = time.monotonic()
        while len(x.info(5)['body']) < (i + 1) * 1000 and time.monotonic() - t < 3:
            x.pump(0.2)
    got = x.info(5)['body']
    print('h2 echo: %d bytes back before the request ended, status %s' % (len(got), x.info(5)['status']))
    x.send_body(5, b'', end=True)
    r = x.wait_end(5)
    print('  end: %d bytes, same %s, trailers %s' % (len(r['body']), r['body'] == b''.join(pattern(i * 1000, 1000) for i in range(3)), r['trailers']))
    x.c.request(7, '/gen?n=200000')
    r = x.wait_end(7)
    print('h2 gen: %s %d bytes in %s frames, same %s, trailers %s, content-length %s' % (r['status'], len(r['body']), 'many' if r['frames'] > 1 else 'one', r['body'] == pattern(0, 200000), r['trailers'], r['headers'].get('content-length')))
    x.c.request(9, '/gen?n=200000&sized=1')
    r = x.wait_end(9)
    print('h2 gen sized: %s %d bytes, content-length %s, trailers %s' % (r['status'], len(r['body']), r['headers'].get('content-length'), r['trailers']))
    x.c.request(11, '/stream')
    r = x.wait_end(11)
    print('h2 stream: %s %s x-a=%s' % (r['status'], r['body'].decode(), r['headers'].get('x-a')))
    x.c.request(13, '/silent')
    r = x.wait_end(13)
    print('h2 silent: %s' % r['status'])
    x.c.request(15, '/limit', method='POST', end=False)
    x.send_body(15, b'l' * 150)
    r = x.wait_end(15)
    print('h2 limit 150: %s rst=%s' % (r['status'], r['rst']))
    x.c.request(17, '/unread', method='POST', end=False)
    r = x.wait_end(17)
    for _ in range(5):
        x.pump(0.2)
    print('h2 unread: %s %s rst=%s' % (r['status'], r['body'].decode(), x.info(17)['rst']))
    x.c.request(19, '/sse')
    r = x.wait_end(19)
    print('h2 sse: %s %s' % (r['status'], r['body'].decode().count('data:')))
    # A stream the client resets: the handler sees it.
    x.c.request(21, '/forever')
    t = time.monotonic()
    while x.info(21)['status'] is None and time.monotonic() - t < 3:
        x.pump(0.2)
    x.c.send(frame(3, 0, 21, struct.pack('>I', 8)))
    seen = '0'
    for k in range(40):
        time.sleep(0.1)
        sid = 23 + 2 * k
        x.c.request(sid, '/cancels')
        r = x.wait_end(sid)
        seen = r['body'].decode()
        if seen != '0':
            break
    print('h2 cancelled: %s' % ('seen' if seen != '0' else 'not seen'))
    x.c.close()


def main():
    h1()
    h2()
    c = Raw(int(sys.argv[1]))
    c.send(req('GET', '/quit'))
    print('quit: %s' % status(c.response()))
    c.close()


if __name__ == '__main__':
    main()
