#!/usr/bin/env python3
"""The lines of src/codec.sq from a second implementation (RFC 6455 read again, hashlib, zlib, codecs' incremental UTF-8
decoder). `golden_codec.py` prints them; `golden_codec.py expected.txt` compares and exits 1 on the first difference."""
import base64, codecs, hashlib, sys, zlib

M64 = (1 << 64) - 1


class Rng:
    def __init__(self, x):
        self.x = x & M64

    def next(self):
        self.x = (self.x * 6364136223846793005 + 1442695040888963407) & M64
        return (self.x >> 33) & 0x7FFFFFFF

    def pick(self, n):
        return self.next() % n

    def bytes(self, n):
        return bytes(self.next() & 255 for _ in range(n))


def pat(n, seed):
    return bytes((i * 7 + seed) & 255 for i in range(n))


TABLE = ["a", "Z", "0", " ", "é", "ö", "☃", "€", "\U0001f600", "\U0010ffff", "߿", "ࠀ", "￿", "\U00010000"]


def utext(r, n):
    return b"".join(TABLE[r.pick(len(TABLE))].encode() for _ in range(n))


def tag(b):
    return "%d/%08x" % (len(b), zlib.crc32(b))


def lower(b):
    return b.hex()


def encode(fin, op, payload, key):
    n = len(payload)
    out = bytearray([(0x80 if fin else 0) | op])
    m = 0x80 if key is not None else 0
    if n < 126:
        out.append(m | n)
    elif n < 65536:
        out += bytes([m | 126]) + n.to_bytes(2, "big")
    else:
        out += bytes([m | 127]) + n.to_bytes(8, "big")
    if key is not None:
        out += key + bytes(c ^ key[i & 3] for i, c in enumerate(payload))
    else:
        out += payload
    return bytes(out)


class Err(Exception):
    def __init__(self, kind):
        self.kind = kind


def parse(data, at, from_client, maxlen):
    """None while incomplete; (fin, op, payload, end); raises Err('protocol'|'toobig')."""
    avail = len(data) - at
    if avail < 2:
        return None
    b0, b1 = data[at], data[at + 1]
    if (b0 >> 4) & 7:
        raise Err("protocol")
    op = b0 & 15
    if 3 <= op <= 7 or op >= 11:
        raise Err("protocol")
    masked = b1 >> 7
    if bool(masked) != from_client:
        raise Err("protocol")
    l7 = b1 & 127
    ext = 2 if l7 == 126 else 8 if l7 == 127 else 0
    if avail < 2 + ext:
        return None
    n = l7
    if ext == 2:
        n = int.from_bytes(data[at + 2:at + 4], "big")
        if n < 126:
            raise Err("protocol")
    elif ext == 8:
        n = int.from_bytes(data[at + 2:at + 10], "big")
        if n >> 63:
            raise Err("protocol")
        if n < 65536:
            raise Err("protocol")
    fin = bool(b0 >> 7)
    if op >= 8 and (not fin or n > 125):
        raise Err("protocol")
    if n > maxlen:
        raise Err("toobig")
    size = 2 + ext + (4 if masked else 0)
    if avail < size or avail < size + n:
        return None
    key = data[at + 2 + ext:at + size]
    body = data[at + size:at + size + n]
    if masked:
        body = bytes(c ^ key[i & 3] for i, c in enumerate(body))
    return fin, op, body, at + size + n


def frames(r):
    lines = []
    for i in range(500):
        op = [0, 1, 2, 1, 2, 8, 9, 10][r.pick(8)]
        fin = r.pick(5) != 0
        n = [0, 1, 5, 100, 124, 125, 126, 127, 300, 1000, 65535, 65536, 70000, 70001][r.pick(14)]
        payload = pat(n, r.pick(256))
        masked = r.pick(2) == 1
        key = r.bytes(4)
        f = encode(fin, op, payload, key if masked else None)
        mutation = r.pick(8)
        if mutation == 4:
            at = r.pick(2)
            bit = r.pick(8)
            f = bytearray(f)
            f[at] ^= 1 << bit
            f = bytes(f)
        elif mutation == 5:
            f = f[:r.pick(len(f) + 1)]
        elif mutation == 6:
            f = bytearray(f)
            f[0] ^= 1 << (4 + r.pick(3))
            f = bytes(f)
        elif mutation == 7:
            f = bytearray(f)
            f[1] = (f[1] & 128) | [0, 1, 125, 126, 127][r.pick(5)]
            f = bytes(f)
        skip = r.pick(4)
        data = bytes([1, 2, 3][:skip]) + f
        for client in (True, False):
            try:
                got = parse(data, skip, client, 70000)
                if got is None:
                    res = "incomplete"
                else:
                    res = "frame fin %s op %d %s end %d" % (str(got[0]).lower(), got[1], tag(got[2]), got[3])
            except Err as e:
                res = "error " + e.kind
            lines.append("A %d client %s: %s" % (i, str(client).lower(), res))
    return lines


VALID_CLOSE = lambda c: 1000 <= c <= 1003 or 1007 <= c <= 1014 or 3000 <= c <= 4999


class Asm:
    def __init__(self, maxlen):
        self.max = maxlen
        self.kind = 0
        self.parts = []
        self.total = 0
        self.dec = None

    def push(self, fin, op, p):
        if op >= 8:
            if op == 9:
                return ("ping", p)
            if op == 10:
                return ("pong", p)
            if not p:
                return ("close", 1005, b"")
            if len(p) == 1:
                raise Err("protocol")
            code = int.from_bytes(p[:2], "big")
            if not VALID_CLOSE(code):
                raise Err("protocol")
            try:
                p[2:].decode("utf-8")
            except UnicodeDecodeError:
                raise Err("badtext")
            return ("close", code, p[2:])
        if op == 0:
            if self.kind == 0:
                raise Err("protocol")
        elif self.kind != 0:
            raise Err("protocol")
        if self.total + len(p) > self.max:
            raise Err("toobig")
        kind = self.kind if op == 0 else op
        dec = self.dec
        if kind == 1:
            if dec is None:
                dec = codecs.getincrementaldecoder("utf-8")("strict")
            try:
                dec.decode(p, final=fin)
            except UnicodeDecodeError:
                raise Err("badtext")
        self.dec = dec
        self.kind = kind
        self.total += len(p)
        self.parts.append(p)
        if not fin:
            return None
        whole = b"".join(self.parts)
        self.kind, self.parts, self.total, self.dec = 0, [], 0, None
        return ("text" if kind == 1 else "binary", whole)


def show(m):
    if m[0] == "close":
        return "close %d %s" % (m[1], tag(m[2]))
    return "%s %s" % (m[0], tag(m[1]))


def control(r):
    which = r.pick(5)
    if which == 0:
        return (True, 9, r.bytes(r.pick(6)))
    if which == 1:
        return (True, 10, r.bytes(r.pick(6)))
    shape = r.pick(8)
    if shape == 0:
        return (True, 8, b"")
    if shape == 1:
        return (True, 8, bytes([r.pick(256)]))
    codes = [1000, 1001, 1002, 1003, 1007, 1008, 1009, 1010, 1011, 1012, 3000, 4999, 0, 999, 1004, 1005, 1006, 1015, 1016, 2999, 5000, 65535]
    code = codes[r.pick(len(codes))]
    rk = r.pick(4)
    rn = r.pick(5) if rk == 0 else r.pick(4)
    reason = r.bytes(rn) if rk == 0 else utext(r, rn)
    return (True, 8, bytes([code >> 8, code & 255]) + reason)


def messages(r):
    lines = []
    for i in range(600):
        text = r.pick(3) != 0
        if r.pick(6) == 0:
            whole = r.bytes(r.pick(30))
        elif r.pick(3) == 0:
            whole = utext(r, r.pick(60))
        else:
            whole = utext(r, r.pick(8))
        cuts = [0]
        for _ in range(r.pick(4)):
            cuts.append(r.pick(len(whole) + 1))
        cuts.sort()
        cuts.append(len(whole))
        seq = []
        for k in range(len(cuts) - 1):
            last = k == len(cuts) - 2
            op = (1 if text else 2) if k == 0 else 0
            seq.append((last, op, whole[cuts[k]:cuts[k + 1]]))
            if not last and r.pick(3) == 0:
                seq.append(control(r))
        if r.pick(3) == 0:
            seq.append(control(r))
        damage = r.pick(10)
        if damage == 0 and len(seq) > 1:
            seq.pop(0)
        elif damage == 1:
            where = r.pick(len(seq) + 1)
            f1 = r.pick(2) == 0
            o1 = [0, 1, 2][r.pick(3)]
            n1 = r.pick(4)
            seq.insert(where, (f1, o1, r.bytes(n1)))
        asm = Asm(200)
        for j, (fin, op, p) in enumerate(seq):
            try:
                m = asm.push(fin, op, p)
                res = "pending" if m is None else show(m)
            except Err as e:
                lines.append("B %d %d: error %s" % (i, j, e.kind))
                break
            lines.append("B %d %d: %s" % (i, j, res))
    return lines


def encoding(r):
    lines = []
    for i in range(200):
        op = [0, 1, 2, 8, 9, 10][r.pick(6)]
        n = [0, 1, 100, 125, 126, 127, 300, 65535, 65536, 70000][r.pick(10)]
        payload = pat(n, r.pick(256))
        fin = r.pick(2) == 0
        key = r.bytes(4)
        masked = r.pick(2) == 1
        f = encode(fin, op, payload, key if masked else None)
        lines.append("C %d: %s %s" % (i, tag(f), f[:16].hex()))
    return lines


def accept(k):
    return base64.b64encode(hashlib.sha1((k + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()


def keys(r):
    lines = ["D rfc: " + accept("dGhlIHNhbXBsZSBub25jZQ==")]
    for i in range(200):
        n = i if i < 150 else r.pick(300)
        key = base64.b64encode(r.bytes(16 if i % 2 == 0 else n)).decode()
        k = "k" * n if i % 5 == 0 else key
        lines.append("D %d: %s" % (i, accept(k)))
    return lines


def main():
    seed = 20261206
    a = frames(Rng(seed))
    b = messages(Rng(seed + 1))
    c = encoding(Rng(seed + 2))
    d = keys(Rng(seed + 3))
    lines = a + b + c + d + ["lines %d %d %d %d" % (len(a), len(b), len(c), len(d))]
    return lines


if __name__ == "__main__":
    lines = main()
    if len(sys.argv) > 1:
        want = open(sys.argv[1], encoding="utf-8").read().replace("\r\n", "\n").split("\n")
        if want and want[-1] == "":
            want.pop()
        for i, (x, y) in enumerate(zip(lines, want)):
            if x != y:
                print("line %d differs:\n got:  %s\n want: %s" % (i + 1, x, y))
                sys.exit(1)
        if len(lines) != len(want):
            print("different number of lines: %d and %d" % (len(lines), len(want)))
            sys.exit(1)
        print("ok: %d lines agree" % len(lines))
    else:
        sys.stdout.write("\n".join(lines) + "\n")
