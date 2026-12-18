import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
import hashlib
import socketserver
import threading

SECRET = "s3cret"


class Mock:
    def __init__(self, challenge="c4f1a9", secret=SECRET, drop_after=None, split=False):
        self.challenge = challenge
        self.secret = secret
        self.drop_after = drop_after
        self.split = split
        self.received = []
        self.done = threading.Event()
        mock = self

        class H(socketserver.StreamRequestHandler):
            def out(self, text):
                data = (text + "\n").encode()
                if mock.split and len(data) > 3:
                    self.wfile.write(data[:3])
                    self.wfile.flush()
                    time.sleep(0.05)
                    self.wfile.write(data[3:])
                else:
                    self.wfile.write(data)
                self.wfile.flush()

            def handle(self):
                try:
                    self.out("HELLO " + mock.challenge)
                    replies = 0
                    for raw in self.rfile:
                        line = raw.decode().rstrip("\r\n")
                        mock.received.append(line)
                        if len(mock.received) == 1:
                            want = hashlib.sha256((mock.challenge + mock.secret).encode()).hexdigest()
                            if line != "AUTH " + want:
                                self.out("ERR auth")
                                return
                            self.out("OK")
                            continue
                        if line == "QUIT":
                            self.out("BYE")
                            return
                        if mock.drop_after is not None and replies >= mock.drop_after:
                            return
                        replies += 1
                        self.out(self.answer(line))
                except OSError:
                    pass
                finally:
                    mock.done.set()

            def answer(self, line):
                w = line.split(" ")
                try:
                    if w[0] == "ADD" and len(w) == 3:
                        return "OK %d" % (int(w[1]) + int(w[2]))
                    if w[0] == "UPPER" and len(w) >= 2:
                        return "OK " + " ".join(w[1:]).upper()
                    if w[0] == "REV" and len(w) == 2:
                        return "OK " + w[1][::-1]
                except ValueError:
                    return "ERR bad arguments"
                if w[0] in ("ADD", "UPPER", "REV"):
                    return "ERR bad arguments"
                return "ERR unknown command"

        class S(socketserver.ThreadingTCPServer):
            allow_reuse_address = True
            daemon_threads = True

        self.srv = S(("127.0.0.1", 0), H)
        self.port = self.srv.server_address[1]

    def __enter__(self):
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        return self

    def __exit__(self, *a):
        self.srv.shutdown()
        self.srv.server_close()


def go(m, queries_text, secret=SECRET, wd=None):
    with Workdir() as w:
        q = w.file("queries.txt", queries_text)
        out = run_ok(["127.0.0.1", m.port, secret, q])
    m.done.wait(2)
    return out


@test("handshake and queries")
def t1():
    with Mock() as m:
        out = go(m, "ADD 2 3\nUPPER hello world\nREV abc\n")
        check_eq(out, "1: ADD 2 3 => OK 5\n2: UPPER hello world => OK HELLO WORLD\n3: REV abc => OK cba\ndone: 3 queries, 0 errors")
        want = ["AUTH " + hashlib.sha256(("c4f1a9" + SECRET).encode()).hexdigest(), "ADD 2 3", "UPPER hello world", "REV abc", "QUIT"]
        check(m.received == want, "the server received %r, want %r" % (m.received, want))


@test("the challenge changes the digest")
def t2():
    with Mock(challenge="zz-77") as m:
        out = go(m, "ADD 1 1\n")
        check_eq(out, "1: ADD 1 1 => OK 2\ndone: 1 queries, 0 errors")
        check(m.received[0] == "AUTH " + hashlib.sha256(("zz-77" + SECRET).encode()).hexdigest(), "wrong digest %r" % m.received[0])


@test("blank lines and comments in the query file are skipped; ERR replies are counted")
def t3():
    with Mock() as m:
        out = go(m, "# first\n\n  ADD 1 x  \nFROB 1\n\n# end\nADD 40 2\n")
        check_eq(out, "1: ADD 1 x => ERR bad arguments\n2: FROB 1 => ERR unknown command\n3: ADD 40 2 => OK 42\ndone: 3 queries, 2 errors")
        check(m.received[1:] == ["ADD 1 x", "FROB 1", "ADD 40 2", "QUIT"], "received %r" % m.received)


@test("an empty query file still says QUIT")
def t4():
    with Mock() as m:
        out = go(m, "\n# nothing\n")
        check_eq(out, "done: 0 queries, 0 errors")
        check(m.received[-1:] == ["QUIT"], "received %r" % m.received)


@test("a wrong secret stops after the AUTH reply")
def t5():
    with Mock() as m:
        out = go(m, "ADD 1 2\n", secret="nope")
        check_eq(out, "auth failed: ERR auth")
        check(len(m.received) == 1, "queries were sent after a failed AUTH: %r" % m.received)


@test("a connection dropped in the middle")
def t6():
    with Mock(drop_after=2) as m:
        out = go(m, "ADD 1 1\nADD 2 2\nADD 3 3\nADD 4 4\n")
        check_eq(out, "1: ADD 1 1 => OK 2\n2: ADD 2 2 => OK 4\nerror: connection lost after 2 replies")


@test("replies and greeting arrive in pieces")
def t7():
    with Mock(split=True) as m:
        out = go(m, "UPPER piecemeal reply\nREV abcdef\n")
        check_eq(out, "1: UPPER piecemeal reply => OK PIECEMEAL REPLY\n2: REV abcdef => OK fedcba\ndone: 2 queries, 0 errors")


@test("nothing listens")
def t8():
    with Workdir() as w:
        q = w.file("q.txt", "ADD 1 1\n")
        out = run_ok(["127.0.0.1", free_port(), SECRET, q])
    check_eq(out, "error: cannot connect")


main("b04-tcp-client")
