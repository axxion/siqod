import json
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LOCK = threading.Lock()
BY_URL = {}
URLS = {}
HITS = {}
ORDER = []

DIGITS = "0123456789abcdefghijklmnopqrstuvwxyz"


def base36(n):
    s = ""
    while n:
        s = DIGITS[n % 36] + s
        n //= 36
    return s


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def send(self, status, body="", headers=None):
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def error(self, status, msg):
        self.send(status, json.dumps({"error": msg}))

    def shorten(self, body):
        try:
            url = json.loads(body)["url"]
            assert isinstance(url, str)
        except Exception:
            return self.error(400, "invalid json")
        rest = url.split("://", 1)[1] if url.startswith(("http://", "https://")) else ""
        if not rest or " " in url:
            return self.error(400, "invalid url")
        with LOCK:
            fresh = url not in BY_URL
            if fresh:
                code = base36(len(ORDER) + 1)
                BY_URL[url] = code
                URLS[code] = url
                HITS[code] = 0
                ORDER.append(code)
            code = BY_URL[url]
        self.send(201 if fresh else 200, json.dumps({"code": code}))

    def handle_any(self):
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n).decode() if n else ""
        path = self.path.split("?")[0]
        parts = path.split("/")
        if path == "/shorten":
            if self.command != "POST":
                return self.error(405, "method not allowed")
            return self.shorten(body)
        if path == "/stats":
            if self.command != "GET":
                return self.error(405, "method not allowed")
            with LOCK:
                ranked = sorted(ORDER, key=lambda c: -HITS[c])[:3]
                stats = {"urls": len(ORDER), "hits": sum(HITS.values()), "top": [{"code": c, "hits": HITS[c]} for c in ranked]}
            return self.send(200, json.dumps(stats))
        if len(parts) == 3 and parts[1] in ("s", "info"):
            code = parts[2]
            with LOCK:
                url = URLS.get(code)
                if url is None:
                    return self.error(404, "not found")
                if self.command != "GET":
                    return self.error(405, "method not allowed")
                if parts[1] == "s":
                    HITS[code] += 1
                    return self.send(302, "", {"Location": url})
                return self.send(200, json.dumps({"code": code, "url": url, "hits": HITS[code]}))
        self.error(404, "not found")

    do_GET = do_POST = do_PUT = do_DELETE = handle_any


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
