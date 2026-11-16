import socketserver
import sys
import threading

LOCK = threading.Lock()
STRS = {}
LISTS = {}


def bulk(items):
    return ["*%d" % len(items)] + ["$" + x for x in items]


def execute(cmd):
    name = cmd[0].upper()
    a = cmd[1:]
    wrong = ["-ERR wrong number of arguments"]
    bad_type = ["-ERR wrong type"]
    if name == "SET":
        if len(a) != 2:
            return wrong
        LISTS.pop(a[0], None)
        STRS[a[0]] = a[1]
        return ["+OK"]
    if name == "GET":
        if len(a) != 1:
            return wrong
        if a[0] in LISTS:
            return bad_type
        return ["$" + STRS[a[0]]] if a[0] in STRS else ["_"]
    if name == "DEL":
        if not a:
            return wrong
        n = 0
        for k in a:
            found = STRS.pop(k, None) is not None
            found = (LISTS.pop(k, None) is not None) or found
            n += found
        return [":%d" % n]
    if name == "EXISTS":
        if len(a) != 1:
            return wrong
        return [":1" if a[0] in STRS or a[0] in LISTS else ":0"]
    if name == "INCR":
        if len(a) != 1:
            return wrong
        if a[0] in LISTS:
            return bad_type
        try:
            n = int(STRS.get(a[0], "0")) + 1
        except ValueError:
            return ["-ERR not an integer"]
        STRS[a[0]] = str(n)
        return [":%d" % n]
    if name == "LPUSH":
        if len(a) < 2:
            return wrong
        if a[0] in STRS:
            return bad_type
        lst = LISTS.setdefault(a[0], [])
        for v in a[1:]:
            lst.insert(0, v)
        return [":%d" % len(lst)]
    if name == "LRANGE":
        if len(a) != 3:
            return wrong
        if a[0] in STRS:
            return bad_type
        try:
            lo, hi = int(a[1]), int(a[2])
        except ValueError:
            return ["-ERR not an integer"]
        lst = LISTS.get(a[0], [])
        n = len(lst)
        lo = max(lo + n if lo < 0 else lo, 0)
        hi = min(hi + n if hi < 0 else hi, n - 1)
        return bulk(lst[lo:hi + 1] if lo <= hi else [])
    if name == "KEYS":
        if a:
            return wrong
        return bulk(sorted(list(STRS) + list(LISTS)))
    return ["-ERR unknown command"]


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        for raw in self.rfile:
            cmd = raw.decode().split()
            if not cmd:
                continue
            if cmd[0].upper() == "QUIT":
                self.wfile.write(b"+OK\n")
                return
            with LOCK:
                reply = execute(cmd)
            self.wfile.write(("\n".join(reply) + "\n").encode())


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


Server(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
