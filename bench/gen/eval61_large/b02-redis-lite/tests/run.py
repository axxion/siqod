import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
import socket
import threading
import atexit

_SH = []


def shared():
    if not _SH:
        srv = Server()
        srv.__enter__()
        atexit.register(srv.__exit__)
        _SH.append(srv)
    return _SH[0]


def talk(port, lines, extra=0):
    return tcp_lines(port, lines, read_n=len(lines) + extra)


@test("strings: SET GET DEL EXISTS")
def t1():
    if True:
        s = shared()
        got = talk(s.port, ["SET a hello", "GET a", "GET b", "EXISTS a", "EXISTS b", "SET a world", "GET a", "DEL a b", "GET a", "DEL a"])
        check_eq("\n".join(got), "+OK\n$hello\n_\n:1\n:0\n+OK\n$world\n:1\n_\n:0")


@test("INCR starts at zero and rejects non-numbers")
def t2():
    if True:
        s = shared()
        got = talk(s.port, ["INCR n", "INCR n", "SET n 41", "INCR n", "SET w abc", "INCR w", "SET neg -5", "INCR neg"])
        check_eq("\n".join(got), ":1\n:2\n+OK\n:42\n+OK\n-ERR not an integer\n+OK\n:-4")


@test("lists: LPUSH puts each value at the front, LRANGE is inclusive")
def t3():
    if True:
        s = shared()
        got = talk(s.port, ["LPUSH l a b c", "LPUSH l d", "LRANGE l 0 -1"], extra=4)
        check_eq("\n".join(got), ":3\n:4\n*4\n$d\n$c\n$b\n$a")
        got = talk(s.port, ["LRANGE l 1 2", "LRANGE l -2 -1", "LRANGE l 2 99", "LRANGE l 3 1", "LRANGE nope 0 -1", "LRANGE l -100 0"], extra=7)
        check_eq("\n".join(got), "*2\n$c\n$b\n*2\n$b\n$a\n*2\n$b\n$a\n*0\n*0\n*1\n$d")


@test("KEYS lists strings and lists in order")
def t4():
    with Server() as s:
        got = talk(s.port, ["SET zeta 1", "LPUSH mid x", "SET alpha 2", "KEYS", "DEL mid", "KEYS"], extra=3 + 2)
        check_eq("\n".join(got), "+OK\n:1\n+OK\n*3\n$alpha\n$mid\n$zeta\n:1\n*2\n$alpha\n$zeta")


@test("errors: type, arity, unknown command, case, blank lines")
def t5():
    if True:
        s = shared()
        got = talk(s.port, ["SET s5 1", "LPUSH l5 x", "GET l5", "LPUSH s5 y", "LRANGE s5 0 1", "INCR l5", "SET onlykey", "GET", "LPUSH l5", "LRANGE l5 a 1", "FLUSH", "get s5", "", "set s5 2", "KEYS extra"], extra=-1)
        check_eq("\n".join(got), "+OK\n:1\n-ERR wrong type\n-ERR wrong type\n-ERR wrong type\n-ERR wrong type\n-ERR wrong number of arguments\n-ERR wrong number of arguments\n-ERR wrong number of arguments\n-ERR not an integer\n-ERR unknown command\n$1\n+OK\n-ERR wrong number of arguments")


@test("a SET replaces a list")
def t6():
    if True:
        s = shared()
        got = talk(s.port, ["LPUSH k a", "SET k v", "GET k", "LPUSH k b"])
        check_eq("\n".join(got), ":1\n+OK\n$v\n-ERR wrong type")


@test("pipelined batch in one write, replies in order")
def t7():
    if True:
        s = shared()
        c = socket.create_connection(("127.0.0.1", s.port), timeout=5)
        batch = "".join("INCR counter\n" for _ in range(50)) + "GET counter\nQUIT\n"
        c.sendall(batch.encode())
        data = b""
        while True:
            chunk = c.recv(4096)
            if not chunk:
                break
            data += chunk
        c.close()
        lines = data.decode().split("\n")
        exp = [":%d" % i for i in range(1, 51)] + ["$50", "+OK"]
        check(lines[:-1] == exp, "replies differ: %r ..." % (lines[:3],))
        check(lines[-1] == "", "connection should close after QUIT")


@test("a command split over two writes")
def t8():
    if True:
        s = shared()
        c = socket.create_connection(("127.0.0.1", s.port), timeout=5)
        f = c.makefile("rb")
        c.sendall(b"SET k")
        time.sleep(0.2)
        c.sendall(b" value\nGE")
        time.sleep(0.2)
        c.sendall(b"T k\n")
        check(f.readline() == b"+OK\n", "first reply")
        check(f.readline() == b"$value\n", "second reply")
        c.close()


@test("clients share one store; concurrent INCR loses nothing")
def t9():
    if True:
        s = shared()
        errs = []

        def worker():
            try:
                talk(s.port, ["INCR hits"] * 25)
            except Fail as e:
                errs.append(str(e))

        ts = [threading.Thread(target=worker) for _ in range(4)]
        [t.start() for t in ts]
        [t.join() for t in ts]
        check(not errs, str(errs[:1]))
        got = talk(s.port, ["GET hits"])
        check_eq("\n".join(got), "$100")


main("b02-redis-lite")
