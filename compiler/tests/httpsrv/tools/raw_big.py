#!/usr/bin/env python3
"""A body too big to keep (F-05): `python raw_big.py PORT MEGABYTES` uploads MEGABYTES MiB to the server of src/stream.sq and downloads as many, over HTTP/1.1
(content-length and chunked, in both directions) and over HTTP/2, without keeping any of it. The test that runs this measures the memory of the server: it must stay
small while the bytes pass. The last asks for /quit."""
import struct
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import frame  # noqa: E402
from raw_limits import Raw  # noqa: E402
from raw_stream import CRLF, H2, head_of, pattern, req  # noqa: E402

MIB = 1 << 20


def expected(frm, n):
    cyc = pattern(0, 251)
    k = frm % 251
    return (cyc * (n // 251 + 3))[k:k + n]


def upload_h1(port, total, chunked):
    c = Raw(port, wait=120)
    piece = pattern(0, MIB)
    if chunked:
        c.send(req('POST', '/sink', [('Transfer-Encoding', 'chunked')]))
        sent = 0
        while sent < total:
            n = min(MIB, total - sent)
            c.send(b'%x\r\n' % n + expected(sent, n) + CRLF)
            sent += n
        c.send(b'0\r\n\r\n')
    else:
        c.send(req('POST', '/sink', [('Content-Length', total)]))
        sent = 0
        while sent < total:
            n = min(MIB, total - sent)
            c.send(expected(sent, n))
            sent += n
    r = c.response(120)
    c.close()
    return r[2] if r else None


def download_h1(port, total, sized):
    c = Raw(port, wait=120)
    c.send(req('GET', '/gen?n=%d%s' % (total, '&sized=1' if sized else '')))
    line, hs = head_of(c, 120)
    got, bad = 0, 0
    if sized:
        while got < total:
            if not c.buf and not c.fill(120):
                break
            b = c.buf
            c.buf = b''
            if b[:16] != expected(got, 16)[:len(b[:16])]:
                bad += 1
            got += len(b)
    else:
        # Chunks: a size line, the data, a line end; the last is empty.
        while True:
            while CRLF not in c.buf:
                if not c.fill(120):
                    return got, bad
            line_, c.buf = c.buf.split(CRLF, 1)
            n = int(line_.split(b';')[0], 16)
            if n == 0:
                break
            left = n + 2
            first = True
            while left > 0:
                if not c.buf and not c.fill(120):
                    return got, bad
                b = c.buf[:left]
                c.buf = c.buf[left:]
                if first and b[:16] != expected(got, 16)[:len(b[:16])]:
                    bad += 1
                first = False
                take = min(len(b), max(0, left - 2))
                got += take
                left -= len(b)
    c.close()
    return got, bad


def big_h2(port, total):
    x = H2(port)
    x.c.request(1, '/sink', method='POST', end=False)
    sent = 0
    while sent < total:
        n = min(MIB, total - sent)
        x.send_body(1, expected(sent, n), end=sent + n == total)
        sent += n
    answer = x.wait_end(1, 120)['body'].decode()
    x.discard = True
    x.c.request(5, '/gen?n=%d&sized=1' % total)
    r = x.wait_end(5, 120)
    ok = r.get('first', b'') == expected(0, 16)
    x.c.close()
    return r.get('count', 0), ok, answer


def main():
    port = int(sys.argv[1])
    mb = int(sys.argv[2])
    total = mb * MIB
    t = time.monotonic()
    print('upload with a length: %s' % upload_h1(port, total, False))
    print('upload chunked: %s' % upload_h1(port, total, True))
    got, bad = download_h1(port, total, True)
    print('download sized: %d of %d bytes, %d pieces started wrong' % (got, total, bad))
    got, bad = download_h1(port, total, False)
    print('download chunked: %d of %d bytes, %d chunks started wrong' % (got, total, bad))
    got, ok, answer = big_h2(port, total)
    print('h2 upload: %s' % answer)
    print('h2 download: %d of %d bytes, start right %s' % (got, total, ok))
    c = Raw(port)
    c.send(req('GET', '/quit'))
    c.response()
    c.close()
    print('seconds %s' % ('few' if time.monotonic() - t < 600 else 'many'))


if __name__ == '__main__':
    main()
