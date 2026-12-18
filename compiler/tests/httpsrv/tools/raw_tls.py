#!/usr/bin/env python3
"""Streaming bodies over TLS (F-05): `python raw_tls.py PORT` against src/stream.sq started with a certificate (an `https` server): a body in with a length and chunked,
a body out sized and chunked, a connection that is silent for a moment (the server reads in slices, and TLS must not lose its place) and goes on, events as they are made.
The last asks for /quit."""
import os
import socket
import ssl
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from raw_limits import Raw  # noqa: E402
from raw_stream import CRLF, chunked_body, head_of, pattern, req, read_chunk  # noqa: E402


class Tls(Raw):
    def __init__(self, port):
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
        raw = socket.create_connection(('127.0.0.1', port), timeout=10)
        self.s = ctx.wrap_socket(raw, server_hostname='localhost')
        self.buf = b''
        self.closed = False

    def response(self, wait=90):
        # The interpreter decrypts 300 KB in seconds.
        return Raw.response(self, wait)


def main():
    port = int(sys.argv[1])
    c = Tls(port)
    c.send(req('GET', '/whole'))
    print('whole: %s' % (c.response() or ('', '', ''))[2])
    body = pattern(0, 300000)
    c.send(req('POST', '/sink', [('Content-Length', len(body))]))
    for i in range(0, len(body), 40000):
        c.send(body[i:i + 40000])
        time.sleep(0.01)
    print('sink: %s' % c.response()[2])
    # Silent for longer than a slice of the server's reads (a quarter of a second), then the next request on the same connection.
    time.sleep(0.8)
    c.send(req('POST', '/sink', [('Transfer-Encoding', 'chunked')]))
    time.sleep(0.6)
    msg = b''
    for i in range(0, 100000, 25000):
        p = pattern(i, 25000)
        msg += b'%x\r\n' % len(p) + p + CRLF
    c.send(msg[:30000])
    time.sleep(0.6)
    c.send(msg[30000:] + b'0\r\n\r\n')
    print('sink chunked after waits: %s' % c.response()[2])
    c.send(req('GET', '/gen?n=200000'))
    line, hs = head_of(c, 90)
    out, trailers, pieces = chunked_body(c, 90)
    print('gen chunked: %s %d bytes, same %s, trailers %s' % (line, len(out), out == pattern(0, 200000), trailers))
    c.send(req('GET', '/gen?n=200000&sized=1'))
    line, hs = head_of(c, 90)
    while len(c.buf) < 200000:
        if not c.fill(60):
            break
    print('gen sized: %s %s' % (line, c.buf[:200000] == pattern(0, 200000)))
    c.buf = c.buf[200000:]
    c.send(req('POST', '/echo', [('Transfer-Encoding', 'chunked')]))
    line, hs = head_of(c, 90)
    for i in range(2):
        p = pattern(i * 500, 500)
        c.send(b'%x\r\n' % len(p) + p + CRLF)
        piece = read_chunk(c, 90)
        print('echo piece %d: %s' % (i, piece == p))
    c.send(b'0\r\n\r\n')
    out, trailers, _ = chunked_body(c, 90)
    print('echo end: %s' % trailers)
    c.close()
    c = Tls(port)
    c.send(req('GET', '/sse'))
    line, hs = head_of(c, 90)
    text = b''
    while text.count(b'data:') < 5:
        if not c.fill(60):
            break
        text += c.buf
        c.buf = b''
    print('sse: %s %d events' % (line, text.count(b'data:')))
    c.close()
    c = Tls(port)
    c.send(req('GET', '/quit'))
    print('quit: %s' % (c.response() or ('none',))[0])
    c.close()


if __name__ == '__main__':
    main()
