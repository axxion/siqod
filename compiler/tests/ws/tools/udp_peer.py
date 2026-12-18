#!/usr/bin/env python3
"""The other end of src/udp.sq, on Python's `socket`: `udp_peer.py` binds 127.0.0.1:0, prints `port N` and answers
the commands datagrams carry until `quit` or `close`:
  echo:TEXT     -> ECHO:TEXT              size:N  -> N bytes of a pattern          burst:K -> K datagrams "0".."K-1"
  stray         -> "stray" from a second socket, then "real" from the main one      quit / close -> the end
Output: `peer:` lines, deterministic."""
import socket, sys, zlib


def pattern(n):
    return bytes((i * 13 + 5) & 255 for i in range(n))


def main():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("127.0.0.1", 0))
    s.settimeout(120)
    other = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    other.bind(("127.0.0.1", 0))
    print("port", s.getsockname()[1], flush=True)
    seen = 0
    while True:
        data, addr = s.recvfrom(70000)
        seen += 1
        loop = addr[0] == "127.0.0.1"
        cmd = data.split(b":", 1)[0]
        if cmd == b"echo":
            print("peer: echo %d bytes crc %08x from loopback %s" % (len(data), zlib.crc32(data), loop), flush=True)
            s.sendto(b"ECHO:" + data[5:], addr)
        elif cmd == b"size":
            n = int(data[5:])
            s.sendto(pattern(n), addr)
            print("peer: sent %d bytes" % n, flush=True)
        elif cmd == b"burst":
            k = int(data[6:])
            for i in range(k):
                s.sendto(b"%d" % i, addr)
            print("peer: burst of %d" % k, flush=True)
        elif cmd == b"stray":
            other.sendto(b"stray", addr)
            s.sendto(b"real", addr)
            print("peer: stray from another port, then real", flush=True)
        elif cmd == b"empty":
            s.sendto(b"", addr)
            print("peer: an empty datagram", flush=True)
        elif cmd == b"big":
            print("peer: got %d bytes crc %08x" % (len(data), zlib.crc32(data)), flush=True)
            s.sendto(b"big ok", addr)
        elif cmd == b"close":
            s.close()
            other.close()
            print("peer: closed the port", flush=True)
            break
        elif cmd == b"quit":
            print("peer: %d datagrams" % seen, flush=True)
            break
        else:
            print("peer: unknown %r" % data[:10], flush=True)


main()
