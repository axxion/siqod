#!/usr/bin/env python3
"""A raw HTTP/2 server for the retry after GOAWAY of std.http (6.6e2): `python goaway_server.py` prints `port N`, then serves on h2c (prior knowledge):
connection 1 reads four requests (stream 1, 3, 5 and 7), answers the first, and sends GOAWAY with last stream 1 and closes, so that streams 3, 5 and 7
were not processed; connection 3 allows one stream at a time, answers its first request, and says GOAWAY when it gets its second (then answers it), so that
the client's requests that wait for a stream were never written; every other
connection answers each request with `path@connection number` (a POST with the length of its body) until a request for /quit. It prints one line for
each request it gets and for each GOAWAY, and ends at /quit. Connection 5 answers its first request and closes the connection a moment later (a client that keeps it
finds it dead); connection 6 announces extended CONNECT and echoes the bytes of a tunnel until the client ends its side."""
import socket
import struct
import sys
import threading
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from golden_codec import Decoder, Encoder  # noqa: E402

PREFACE = b'PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n'
lock = threading.Lock()
done = threading.Event()
# Set once the end of the tunnel on connection 6 is in the log. The client does not wait for the server's end of it (`H2Tunnel.end`: the stream is no longer
# read), so its next request on connection 2 may come first: its line waits for this one.
tunnel_over = threading.Event()


def say(text):
    with lock:
        print(text, flush=True)


def frame(kind, flags, sid, payload=b''):
    n = len(payload)
    return bytes([n >> 16, (n >> 8) & 255, n & 255, kind, flags]) + struct.pack('>I', sid & 0x7fffffff) + payload


class Conn:
    def __init__(self, s, number):
        self.s = s
        self.n = number
        self.buf = b''
        self.dec = Decoder(4096)
        self.enc = Encoder(4096, huffman=False, index=False)

    def read(self, k):
        while len(self.buf) < k:
            more = self.s.recv(65536)
            if not more:
                raise EOFError
            self.buf += more
        out, self.buf = self.buf[:k], self.buf[k:]
        return out

    def frame(self):
        h = self.read(9)
        n = (h[0] << 16) | (h[1] << 8) | h[2]
        return h[3], h[4], struct.unpack('>I', h[5:9])[0] & 0x7fffffff, self.read(n)

    def finish(self):
        # Closing a socket with unread input resets the connection and the peer loses the GOAWAY: say nothing more, read what comes, then close.
        try:
            self.s.shutdown(socket.SHUT_WR)
            self.s.settimeout(1.0)
            while self.s.recv(65536):
                pass
        except OSError:
            pass
        self.s.close()

    def answer(self, sid, body):
        self.s.sendall(frame(1, 4, sid, self.enc.encode([(':status', '200'), ('content-length', str(len(body)))])) + frame(0, 1, sid, body))

    def run(self):
        try:
            self.read(len(PREFACE))
            limit = 1 if self.n == 3 else 100
            self.s.sendall(frame(4, 0, 0, struct.pack('>HI', 3, limit) + (struct.pack('>HI', 8, 1) if self.n in (5, 6) else b'')))
            tunnel = 0
            reqs = {}
            order = []
            want = 4 if self.n == 1 else 0
            count = 0
            while True:
                kind, flags, sid, payload = self.frame()
                if kind == 4 and not flags & 1:
                    self.s.sendall(frame(4, 1, 0))
                elif kind == 0 and sid == tunnel and tunnel:
                    if payload:
                        self.s.sendall(frame(0, 0, sid, payload))
                    if flags & 1:
                        say(f'connection {self.n}: tunnel ended')
                        tunnel_over.set()
                        self.s.sendall(frame(0, 1, sid, b''))
                        tunnel = 0
                    continue
                elif kind == 1:
                    fields = dict(self.dec.decode(payload))
                    if self.n == 6 and ':protocol' in fields:
                        say(f'connection {self.n}: CONNECT {fields[":protocol"]} {fields[":path"]}')
                        self.s.sendall(frame(1, 4, sid, self.enc.encode([(':status', '200')])))
                        tunnel = sid
                        continue
                    reqs[sid] = [fields, 0, bool(flags & 1)]
                    order.append(sid)
                elif kind == 0 and sid in reqs:
                    reqs[sid][1] += len(payload)
                    if flags & 1:
                        reqs[sid][2] = True
                else:
                    continue
                whole = [i for i in order if reqs[i][2]]
                if want:
                    if len(whole) < want:
                        continue
                    say(f'connection {self.n}: ' + ', '.join(f'{reqs[i][0][":method"]} {reqs[i][0][":path"]}' for i in order))
                    first = order[0]
                    # Every line is said before the frames that let the client go on, so the log is in the order of the client's steps.
                    say(f'connection {self.n}: answered {first}, GOAWAY last stream {first}')
                    self.answer(first, f'{reqs[first][0][":path"]}@{self.n}'.encode())
                    self.s.sendall(frame(7, 0, 0, struct.pack('>II', first, 0)))
                    self.finish()
                    return
                for i in whole:
                    f, size, _ = reqs[i]
                    order.remove(i)
                    del reqs[i]
                    path = f[':path']
                    if path == '/h':
                        tunnel_over.wait(15)
                    say(f'connection {self.n}: {f[":method"]} {path}' + (f' ({size} bytes)' if f[':method'] == 'POST' else ''))
                    count += 1
                    if self.n == 5:
                        say(f'connection {self.n}: closed after one answer')
                        self.answer(i, f'{path}@{self.n}'.encode())
                        time.sleep(0.2)
                        self.finish()
                        return
                    if self.n == 3 and count == 2:
                        # The GOAWAY goes first (this stream is the last one handled), then its answer: the client has read it before it opens another stream.
                        say(f'connection {self.n}: GOAWAY last stream {i}')
                        self.s.sendall(frame(7, 0, 0, struct.pack('>II', i, 0)))
                    self.answer(i, (f'{path}@{self.n}' if path != '/quit' else 'bye').encode())
                    if self.n == 3 and count == 2:
                        self.finish()
                        return
                    if path == '/quit':
                        say('quit')
                        done.set()
                        return
        except (EOFError, OSError):
            return


def main():
    srv = socket.socket()
    srv.bind(('127.0.0.1', 0))
    srv.listen(8)
    print(f'port {srv.getsockname()[1]}', flush=True)
    srv.settimeout(0.2)
    number = 0
    while not done.is_set():
        try:
            s, _ = srv.accept()
        except socket.timeout:
            continue
        number += 1
        threading.Thread(target=Conn(s, number).run, daemon=True).start()
    time.sleep(0.2)


main()
