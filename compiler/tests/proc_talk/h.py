import os
import sys
import time

mode = sys.argv[1]
inp = sys.stdin.buffer
out = sys.stdout.buffer
err = sys.stderr.buffer


def say(stream, data):
    stream.write(data)
    stream.flush()


if mode == "serve":
    # A tool server: one reply on standard output and one log line on standard error for each request.
    say(err, b"ready\n")
    while True:
        line = inp.readline()
        if not line:
            break
        line = line.rstrip(b"\r\n")
        say(err, b"log " + line + b"\n")
        say(out, b"got " + line + b"\n")
    say(out, b"bye\n")
elif mode == "echo":
    while True:
        data = inp.read1(65536)
        if not data:
            break
        say(out, data)
elif mode == "errflood":
    # Much on standard error before the answer.
    for i in range(int(sys.argv[2])):
        err.write(b"e %d\n" % i)
    err.flush()
    say(out, b"done\n")
elif mode == "outflood":
    for i in range(int(sys.argv[2])):
        out.write(b"o %d\n" % i)
    out.flush()
    say(err, b"after\n")
elif mode == "flood_then_read":
    # Both pipes are filled before anything is read.
    block = (b"y" * 99 + b"\n") * 10000
    say(out, block)
    say(err, block)
    n = len(inp.read())
    say(out, b"read %d\n" % n)
elif mode == "cut":
    # More output than the reader keeps, then it waits for a request.
    for i in range(2000):
        out.write(b"o %d\n" % i)
    out.flush()
    time.sleep(0.5)
    say(err, b"wrote\n")
    while True:
        line = inp.readline()
        if not line:
            break
        say(out, b"got " + line)
elif mode == "exit":
    sys.exit(0)
elif mode == "close_in":
    # Closes its input and goes on.
    os.close(0)
    say(out, b"closed\n")
    time.sleep(60)
elif mode == "deaf":
    say(out, b"here\n")
    time.sleep(60)
elif mode == "count":
    say(out, b"%d\n" % len(inp.read()))
