#!/usr/bin/env python3
"""Records and replays a PostgreSQL protocol conversation for the std.pg tests. Python 3, no third-party packages.

  pgtool.py record LISTEN_PORT TARGET_PORT OUT   a proxy for one connection: forwards both ways and writes the bytes of
                                                 the conversation to OUT as segments, `C <hex>` (client to server) and
                                                 `S <hex>` (server to client), each run of one direction merged.
  pgtool.py serve REC [tls CERT KEY | refuse]    a server for one connection that replays REC: it reads exactly the bytes
                                                 of each C segment (and says what differs, exit 1) and sends each S
                                                 segment. Prints `port N` first. With `tls` it answers an SSLRequest
                                                 with S and speaks TLS (the conversation inside is REC's); with `refuse`
                                                 it answers an SSLRequest with N; otherwise the first C segment is read
                                                 as it is.

`SIQ_PG_SERVE_STRICT=0` makes the server stop quietly at the first difference (the tests of damaged conversations).
"""
import socket, ssl, struct, sys, threading


def read_exact(s, n):
    buf = b""
    while len(buf) < n:
        chunk = s.recv(n - len(buf))
        if not chunk:
            break
        buf += chunk
    return buf


def load(path):
    segs = []
    for line in open(path, encoding="ascii"):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        who, _, hx = line.partition(" ")
        segs.append((who, bytes.fromhex(hx)))
    return segs


def record(listen_port, target_port, out):
    ls = socket.socket()
    ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    ls.bind(("127.0.0.1", listen_port))
    ls.listen(1)
    print("port", ls.getsockname()[1], flush=True)
    c, _ = ls.accept()
    t = socket.create_connection(("127.0.0.1", target_port))
    segs = []
    lock = threading.Lock()

    def add(who, data):
        with lock:
            if segs and segs[-1][0] == who:
                segs[-1] = (who, segs[-1][1] + data)
            else:
                segs.append((who, data))

    def pump(src, dst, who):
        try:
            while True:
                d = src.recv(65536)
                if not d:
                    break
                add(who, d)
                dst.sendall(d)
        except OSError:
            pass
        for s in (src, dst):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    a = threading.Thread(target=pump, args=(c, t, "C"))
    b = threading.Thread(target=pump, args=(t, c, "S"))
    a.start()
    b.start()
    a.join()
    b.join()
    with open(out, "w", encoding="ascii", newline="\n") as f:
        for who, data in segs:
            f.write("%s %s\n" % (who, data.hex()))


def serve(rec, mode, cert=None, key=None):
    strict = __import__("os").environ.get("SIQ_PG_SERVE_STRICT", "1") != "0"
    segs = load(rec)
    ls = socket.socket()
    ls.bind(("127.0.0.1", 0))
    ls.listen(1)
    print("port", ls.getsockname()[1], flush=True)
    conn, _ = ls.accept()
    conn.settimeout(30)
    if mode in ("tls", "refuse"):
        req = read_exact(conn, 8)
        if req != struct.pack(">II", 8, 80877103):
            print("serve: expected an SSLRequest, got", req.hex(), flush=True)
            return 1
        if mode == "refuse":
            conn.sendall(b"N")
        else:
            conn.sendall(b"S")
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            ctx.minimum_version = ssl.TLSVersion.TLSv1_3
            ctx.load_cert_chain(cert, key)
            try:
                conn = ctx.wrap_socket(conn, server_side=True)
            except (ssl.SSLError, OSError) as e:
                # A client that does not trust the certificate says so and leaves.
                print("serve: the TLS handshake failed:", e, flush=True)
                return 1 if strict else 0
    for who, data in segs:
        if who == "S":
            conn.sendall(data)
        else:
            got = read_exact(conn, len(data))
            if got != data:
                i = next((k for k in range(min(len(got), len(data))) if got[k] != data[k]), min(len(got), len(data)))
                print("serve: the client sent %d bytes, differing from the recording at byte %d (got %s, want %s)"
                      % (len(got), i, got[i:i + 8].hex(), data[i:i + 8].hex()), flush=True)
                return 1 if strict else 0
    # The recording ends: the client closes.
    try:
        conn.settimeout(5)
        conn.recv(1)
    except OSError:
        pass
    return 0


def main(argv):
    if len(argv) >= 5 and argv[1] == "record":
        record(int(argv[2]), int(argv[3]), argv[4])
        return 0
    if len(argv) >= 3 and argv[1] == "serve":
        mode = argv[3] if len(argv) > 3 else "plain"
        return serve(argv[2], mode, argv[4] if len(argv) > 4 else None, argv[5] if len(argv) > 5 else None)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
