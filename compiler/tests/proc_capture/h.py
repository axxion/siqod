import os
import subprocess
import sys
import time

mode = sys.argv[1]
out = sys.stdout.buffer
err = sys.stderr.buffer

if mode == "exit":
    sys.exit(int(sys.argv[2]))
elif mode == "signal":
    os.kill(os.getpid(), 9)
elif mode == "both":
    out.write(b"out-text\n")
    out.flush()
    err.write(b"err-text\n")
    err.flush()
elif mode == "order":
    for i in range(5):
        out.write(("o%d\n" % i).encode())
        out.flush()
        err.write(("e%d\n" % i).encode())
        err.flush()
elif mode == "big":
    n = int(sys.argv[2])
    block = b"x" * 65536
    sent = 0
    while sent < n:
        k = min(65536, n - sent)
        err.write(block[:k])
        err.flush()
        out.write(block[:k])
        out.flush()
        sent += k
elif mode == "stdin":
    # Writes to standard error before it reads anything: a reader that waits for the input to be written first would stall.
    err.write(b"e" * int(sys.argv[2]))
    err.flush()
    data = sys.stdin.buffer.read()
    out.write(data)
    out.flush()
elif mode == "stdin_ignored":
    pass
elif mode == "env":
    out.write(os.environ.get(sys.argv[2], "<unset>").encode())
elif mode == "envkeys":
    out.write(",".join(sorted(os.environ.keys())).encode())
elif mode == "cwd":
    out.write(("marker=%s" % os.path.exists("marker.txt")).encode())
elif mode == "argv":
    out.write("|".join(sys.argv[2:]).encode())
elif mode == "raw":
    out.write(bytes([255, 254, 0, 65]))
    out.flush()
elif mode == "flood":
    out.write(b"y" * int(sys.argv[2]))
    out.flush()
elif mode == "eof":
    out.write(("stdin=%d" % len(sys.stdin.buffer.read())).encode())
elif mode == "tree":
    # A grandchild that beats a file, then this program waits for ever with a pipe held open by both.
    beat = sys.argv[2]
    code = "import time,sys\nend=time.time()+120\nwhile time.time()<end:\n    open(sys.argv[1],'a').write('b')\n    time.sleep(0.05)\n"
    subprocess.Popen([sys.executable, "-c", code, beat])
    # Ready when the grandchild has beaten once (a slow start must not make the time limit hit too early).
    waited = 0
    while waited < 200 and (not os.path.exists(beat) or os.path.getsize(beat) == 0):
        time.sleep(0.1)
        waited += 1
    out.write(b"started")
    out.flush()
    time.sleep(120)
elif mode == "hang":
    out.write(b"partial")
    out.flush()
    err.write(b"partial-err")
    err.flush()
    time.sleep(120)
elif mode == "lines":
    for i in range(int(sys.argv[2])):
        out.write(b"line %d\n" % i)
elif mode == "mixed":
    # A carriage return, an empty line, bytes that are not UTF-8 and a last line without a newline.
    out.write(b"crlf\r\n\n\xe9t\xe9\nlast")
elif mode == "noise":
    # Much on standard error before anything on standard output.
    err.write(b"n" * int(sys.argv[2]))
    err.flush()
    out.write(b"done\n")
elif mode == "nap":
    out.write(b"awake\n")
    out.flush()
    time.sleep(float(sys.argv[2]))
    out.write(b"woke\n")
elif mode == "beat":
    # Writes "ready", then beats a file until it is killed (at most 120 s).
    end = time.time() + 120
    open(sys.argv[2], "ab").write(b"b")
    out.write(b"ready\n")
    out.flush()
    while time.time() < end:
        open(sys.argv[2], "ab").write(b"b")
        time.sleep(0.05)
elif mode == "daemon":
    # Leaves a grandchild that keeps the pipes open after this program ends.
    code = "import time\ntime.sleep(8)\n"
    subprocess.Popen([sys.executable, "-c", code])
    out.write(b"parent-done")
    out.flush()
