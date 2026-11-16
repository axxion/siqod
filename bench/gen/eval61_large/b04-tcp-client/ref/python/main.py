import hashlib
import socket
import sys


def main(host, port, secret, path):
    with open(path) as f:
        queries = [l.strip() for l in f if l.strip() and not l.strip().startswith("#")]
    try:
        s = socket.create_connection((host, int(port)))
    except OSError:
        print("error: cannot connect")
        return
    rd = s.makefile("r", newline="\n")
    parts = (rd.readline().strip()).split(" ")
    if len(parts) != 2 or parts[0] != "HELLO":
        print("error: bad greeting")
        return
    s.sendall(("AUTH " + hashlib.sha256((parts[1] + secret).encode()).hexdigest() + "\n").encode())
    auth = rd.readline().strip()
    if auth != "OK":
        print("auth failed: " + auth)
        return
    n = errors = 0
    for q in queries:
        try:
            s.sendall((q + "\n").encode())
        except OSError:
            print("error: connection lost after %d replies" % n)
            return
        r = rd.readline()
        if not r:
            print("error: connection lost after %d replies" % n)
            return
        r = r.strip()
        n += 1
        print("%d: %s => %s" % (n, q, r))
        if r.startswith("ERR"):
            errors += 1
    s.sendall(b"QUIT\n")
    print("done: %d queries, %d errors" % (n, errors))
    s.close()


main(*sys.argv[1:5])
