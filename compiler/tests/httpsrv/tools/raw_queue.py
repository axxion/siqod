#!/usr/bin/env python3
"""A server that has no place left: `python raw_queue.py PORT` against src/queue.sq (two places, a line of two that waits 4 s). A connection that comes waits for a place and gets it in the order of the
line; one more than the line takes is told 503 at once, one that waited too long after its time; a shutdown does not leave anybody in the line."""
import sys
import time

sys.path.insert(0, __file__.rsplit('/', 1)[0] if '/' in __file__ else '.')
sys.path.insert(0, __file__.rsplit('\\', 1)[0] if '\\' in __file__ else '.')
from h2raw import Conn  # noqa: E402
from raw_limits import Raw, get  # noqa: E402


def line(r):
    return '%s %s' % (r[0].split(' ')[1], r[2]) if r else 'no answer'


def held(port, path=b'/'):
    c = Raw(port)
    c.send(get(path))
    return c, c.response()


def waiting(port):
    """A connection that has sent its request and has no answer yet; the pause keeps the order of the line."""
    c = Raw(port)
    c.send(get(b'/'))
    time.sleep(0.15)
    return c


def main():
    port = int(sys.argv[1])
    a, ra = held(port)
    b, rb = held(port)
    print('two places: %s / %s' % (line(ra), line(rb)))
    c, d = waiting(port), waiting(port)
    a.send(get(b'/'))
    print('two in line: %s' % line(a.response()))
    t = time.monotonic()
    e, re = held(port)
    print('a third in line: %s, retry-after %s, at once %s' % (line(re), re[1].get('retry-after'), time.monotonic() - t < 3))
    e.close()
    a.close()
    print('a place is free: the first gets it: %s; the second waits on: %s' % (line(c.response()), d.response(0.3) is None))
    # The second waited since before the first was served: its time ends.
    r = d.response(10)
    print('the second after its time: %s' % line(r))
    d.close()
    # Three places given one after the other keep the count right.
    for k in range(6):
        x = waiting(port)
        (b if k % 2 == 0 else c).close()
        r = line(x.response())
        if k % 2 == 0:
            b = x
        else:
            c = x
        if r != '200 2 open, 0 wait':
            print('  place %d: %s' % (k, r))
    print('six handed on')
    # HTTP/2 waits the same way; a connection in line that goes away gives its place on.
    gone = waiting(port)
    gone.close()
    h = Conn(port)
    h.start()
    h.request(1, '/')
    time.sleep(0.15)
    b.close()
    print('after one that hung up, HTTP/2: %s' % (h.response(1)[0:3],))
    h.close()
    time.sleep(0.3)
    b, rb = held(port)
    print('a free place is taken at once: %s' % line(rb))
    x = waiting(port)
    t = time.monotonic()
    c.send(get(b'/drain'))
    r = x.response()
    print('the server stops: the one in line gets %s, before its time %s' % (line(r), time.monotonic() - t < 3))
    print('  the answer in progress: %s' % line(c.response()))
    for k in (b, c, x):
        k.close()


main()
