import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit, parse_qs

DB = {}
STATS = {"hits": 0, "misses": 0}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def send(self, status, body="", ctype="text/plain"):
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if status != 204:
            self.wfile.write(data)

    def handle_any(self):
        u = urlsplit(self.path)
        parts = u.path.split("/")
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n).decode() if n else ""
        if u.path == "/keys":
            if self.command != "GET":
                return self.send(405, "method not allowed")
            prefix = parse_qs(u.query).get("prefix", [""])[0]
            keys = sorted(k for k in DB if k.startswith(prefix))
            return self.send(200, json.dumps(keys, separators=(",", ":")), "application/json")
        if u.path == "/stats":
            s = {"keys": len(DB), "hits": STATS["hits"], "misses": STATS["misses"]}
            return self.send(200, json.dumps(s, separators=(",", ":")), "application/json")
        if len(parts) == 3 and parts[1] == "kv" and parts[2]:
            key = parts[2]
            if self.command == "PUT":
                existed = key in DB
                DB[key] = body
                return self.send(200 if existed else 201, "ok")
            if self.command == "GET":
                if key in DB:
                    STATS["hits"] += 1
                    return self.send(200, DB[key])
                STATS["misses"] += 1
                return self.send(404, "not found")
            if self.command == "DELETE":
                if key in DB:
                    del DB[key]
                    return self.send(204)
                return self.send(404, "not found")
            return self.send(405, "method not allowed")
        self.send(404, "no route")

    do_GET = do_PUT = do_DELETE = do_POST = handle_any


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
