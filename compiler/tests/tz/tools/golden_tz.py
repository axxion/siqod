#!/usr/bin/env python3
"""The lines `src/main.sq` prints, made with Python's `zoneinfo` (the IANA database of the machine, `tzdata` or the system's) and
`datetime`: the independent check of `std.tz` (6.6b). It reads only the *names* and the `since` years of the zones from the table
in `compiler/std/tz.sq` (the lines that start with `Z `, and the `L ` links), never the rules; everything else is asked of
`zoneinfo`. `python3 golden_tz.py` prints the lines; `src/main.sq` prints the same ones, and `expected.txt` holds them. The table was measured
with database 2026f: with an older one, with Python before 3.11, or when a zone or link is missing (recent Debian keeps the old names in
`tzdata-legacy`) it prints why on stderr and exits with 77, which the test reads as "skipped".

A change of the clocks is found the way a person would: the state (offset, abbreviation, daylight saving or not) is read every
day and bisected to the second where it changes. A wall-clock reading is placed with PEP 495's `fold`: the instants of fold 0
and fold 1, and whether the clocks of the zone show the same reading there (`utcoffset` at that instant)."""
import datetime
import hashlib
import os
import sys
import zoneinfo

END = 2145916800  # 2038-01-01T00:00:00Z
UTC = datetime.timezone.utc
EPOCH = datetime.datetime(1970, 1, 1, tzinfo=UTC)
NAIVE_EPOCH = datetime.datetime(1970, 1, 1)
HERE = os.path.dirname(os.path.abspath(__file__))
TABLE = os.path.join(HERE, "..", "..", "..", "std", "tz.sq")


def load():
    zones = {}
    links = []
    for line in open(TABLE, encoding="utf8"):
        line = line.strip().rstrip(",").strip('"')
        w = line.split(" ")
        if w[0] == "Z" and len(w) > 3:
            zones[w[1]] = int(w[2])
        elif w[0] == "L" and len(w) == 3:
            links.append((w[2], w[1]))
    return zones, sorted(links)


def unix_of(y, m, d):
    return int((datetime.datetime(y, m, d, tzinfo=UTC) - EPOCH).total_seconds())


def state(z, name, t):
    d = (EPOCH + datetime.timedelta(seconds=t)).astimezone(z)
    ab = d.tzname()
    # Ireland writes its winter as the saving (a negative one): the clocks are forward in summer, `IST`.
    dst = (1 if ab == "IST" else 0) if name == "Europe/Dublin" else (1 if d.dst() else 0)
    # Morocco from 2018-10-28 likewise: the main form of the database has Ramadan as a negative saving, the rearguard form the rest of the year as +01.
    if name == "Africa/Casablanca" and t >= 1540692000:
        dst = 1 if ab == "+01" else 0
    # Namibia 1994 to 2017: the same two forms (the winter a negative saving, or the summer a saving).
    if name == "Africa/Windhoek" and 764200800 <= t < 1508796000:
        dst = 1 if ab == "CAT" else 0
    return (int(d.utcoffset().total_seconds()), ab, dst)


def changes(z, name, start, end):
    """(at, before offset, offset, abbreviation, dst) for every change in (start, end]."""
    out = []
    t = start
    cur = state(z, name, t)
    while t < end:
        n = min(t + 86400, end)
        nxt = state(z, name, n)
        if nxt != cur:
            lo, hi = t, n
            while hi - lo > 1:
                mid = (lo + hi) // 2
                if state(z, name, mid) == cur:
                    lo = mid
                else:
                    hi = mid
            out.append((hi, cur[0], nxt[0], nxt[1], nxt[2]))
            cur = nxt
        t = n
    return out


def rnd(s):
    s = (s * 6364136223846793005 + 1442695040888963407) & 0xFFFFFFFFFFFFFFFF
    return s, (s >> 33) & 0x7FFFFFFF


def digest(lines):
    return hashlib.sha256(";".join(lines).encode()).hexdigest()[:10]


def off_text(secs):
    if secs == 0:
        return "Z"
    sign = "+" if secs > 0 else "-"
    a = abs(secs)
    return "%s%02d:%02d" % (sign, a // 3600, a // 60 % 60)


def iso(z, ms):
    d = (EPOCH + datetime.timedelta(milliseconds=ms)).astimezone(z)
    off = int(d.utcoffset().total_seconds())
    frac = ".%03d" % (ms % 1000) if ms % 1000 else ""
    return d.strftime("%Y-%m-%dT%H:%M:%S") + frac + off_text(off)


def local_kind(z, name, local):
    ldt = NAIVE_EPOCH + datetime.timedelta(seconds=local)
    o0 = ldt.replace(tzinfo=z, fold=0).utcoffset()
    o1 = ldt.replace(tzinfo=z, fold=1).utcoffset()
    u0 = local - int(o0.total_seconds())
    u1 = local - int(o1.total_seconds())
    if u0 == u1:
        return "one", u0, u0
    v0 = state(z, name, u0)[0] == int(o0.total_seconds())
    v1 = state(z, name, u1)[0] == int(o1.total_seconds())
    a, b = sorted((u0, u1))
    if v0 and v1:
        return "twice", a, b
    if not v0 and not v1:
        return "gap", a, b
    u = u0 if v0 else u1
    return "one", u, u


FEATURED = ["America/New_York", "Europe/London", "Australia/Sydney", "Pacific/Auckland", "Asia/Jerusalem", "America/St_Johns", "Africa/Cairo", "Europe/Dublin"]
FORMATS = ["America/New_York", "Europe/London", "Australia/Sydney", "Asia/Kolkata", "Asia/Kathmandu", "Pacific/Auckland", "UTC"]
FORMAT_MS = [1710053999000, 1710054000000, 1730613599999, 1730613600000, 1751328000500, 1000000000123]
PARSES = [
    "2024-03-10T03:30:00-04:00",
    "2024-03-10T07:30:00Z",
    "2024-03-10T07:30:00.5Z",
    "2024-03-10T07:30:00.123456+00:00",
    "2024-03-10t12:00:00+05:45",
    "2024-03-10 12:00:00+05:45",
    "1999-12-31T23:59:59-23:59",
    "2000-02-29T00:00:00+14:00",
    "2024-13-01T00:00:00Z",
    "2024-02-30T00:00:00Z",
    "2024-03-10T25:00:00Z",
    "garbage",
]


def parse(text):
    try:
        d = datetime.datetime.fromisoformat(text)
    except ValueError:
        return None
    if d.tzinfo is None:
        return None
    ms = int((d - EPOCH).total_seconds()) * 1000 + d.microsecond // 1000
    # `total_seconds` of a timedelta with microseconds is a float: take the whole seconds from the integer parts
    delta = d - EPOCH
    ms = (delta.days * 86400 + delta.seconds) * 1000 + d.microsecond // 1000
    return ms, int(d.utcoffset().total_seconds())


MEASURED_WITH = "2026f"
SKIP = 77


def skip(why):
    sys.stderr.write("skipped: %s\n" % why)
    sys.exit(SKIP)


def database_version():
    """The version of the database `zoneinfo` reads: the system's (`tzdata.zi` in the first directory of `TZPATH` that has the zone) or the `tzdata` package's."""
    for d in zoneinfo.TZPATH:
        if os.path.exists(os.path.join(d, "Europe", "Paris")):
            try:
                with open(os.path.join(d, "tzdata.zi")) as f:
                    first = f.readline().split()
                if first[:2] == ["#", "version"]:
                    return first[2]
            except OSError:
                pass
            return None
    try:
        import tzdata
        return tzdata.IANA_VERSION
    except ImportError:
        return None


def main():
    if sys.version_info < (3, 11):
        skip("Python 3.11 or later is needed (`datetime.fromisoformat` of RFC 3339 text)")
    version = database_version()
    if version is None:
        skip("the version of the time zone database is not known")
    if version < MEASURED_WITH:
        skip("the time zone database is %s; the table was measured with %s or later (Vancouver and Edmonton changed in 2026f)" % (version, MEASURED_WITH))
    zones, links = load()
    try:
        for old, _target in links:
            zoneinfo.ZoneInfo(old)
        for name in zones:
            zoneinfo.ZoneInfo(name)
    except zoneinfo.ZoneInfoNotFoundError as e:
        skip("the database lacks a zone (%s)" % e)
    names = sorted(zones)
    out = []
    for idx, name in enumerate(names):
        z = zoneinfo.ZoneInfo(name)
        since = unix_of(zones[name], 1, 1)
        s = state(z, name, since)
        out.append("Z %s %d %d %s %d" % (name, since, s[0], s[1], s[2]))
        ts = changes(z, name, since, END)
        lines = ["%d %d %s %d" % (t[0], t[2], t[3], t[4]) for t in ts]
        out.append("H %s %d %s" % (name, len(lines), digest(lines)))
        for t in changes(z, name, 1704067199, 1767225599):
            out.append("T %s %d %d %s %d" % (name, t[0], t[2], t[3], t[4]))
        seed = 1000 + idx * 7919
        span = END - since
        probes = []
        for k in range(300):
            seed, r = rnd(seed)
            t = since + r % span
            st = state(z, name, t)
            probes.append("%d %d %s %d" % (t, st[0], st[1], st[2]))
        for p in probes[:4]:
            out.append("O %s %s" % (name, p))
        out.append("OH %s %s" % (name, digest(probes)))
        picks = []
        n = len(ts)
        if n:
            picks = sorted(set(j * (n - 1) // 7 for j in range(8))) if n >= 8 else list(range(n))
        lls = []
        for j in picks:
            t = ts[j]
            for k in range(-8, 9):
                local = t[0] + t[1] + k * 900
                kind, a, b = local_kind(z, name, local)
                line = "%d %s %d %d" % (local, kind, a, b)
                lls.append(line)
                if name in FEATURED and kind != "one":
                    out.append("L %s %s" % (name, line))
        out.append("LH %s %d %s" % (name, len(lls), digest(lls)))
    for name in FORMATS:
        z = zoneinfo.ZoneInfo(name) if name != "UTC" else UTC
        for ms in FORMAT_MS:
            out.append("F %s %d %s" % (name, ms, iso(z, ms)))
    for text in PARSES:
        r = parse(text)
        out.append("P %s %s" % (text, "error" if r is None else "%d %d" % r))
    for old, target in links:
        z = zoneinfo.ZoneInfo(old)
        since = unix_of(zones[target], 1, 1)
        samples = []
        for j in range(12):
            t = since + j * (END - since) // 12
            st = state(z, target, t)
            samples.append("%d %d %s %d" % (t, st[0], st[1], st[2]))
        out.append("A %s %s %s" % (old, target, digest(samples)))
    sys.stdout.write("\n".join(out) + "\n")


main()
