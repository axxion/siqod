#!/usr/bin/env python3
"""A second implementation of HPACK (RFC 7541) and of the HTTP/2 frame head (RFC 9113 section 4.1), written for the tests of std.hpack and std.h2.

`python golden_codec.py RECORD` reads the lines `src/codec.sq` printed (expected/codec.txt) and rebuilds each of them here: the examples of appendix C
decoded by this decoder and re-encoded by this encoder, the pseudo-random sessions (the same generator) through this encoder and decoder, the frames
cut from the same pseudo-random bytes. It exits with 1 on the first line that differs. It shares nothing with std/hpack.sq but the Huffman table of RFC
7541 appendix B (copied into HUFF_CODES and HUFF_LENS, and checked here by decoding the examples of C.4 and C.6, which were written by the authors of the RFC).
"""
import sys

HUFF_CODES = [
    8184, 8388568, 268435426, 268435427, 268435428, 268435429, 268435430, 268435431, 268435432, 16777194, 1073741820, 268435433,
    268435434, 1073741821, 268435435, 268435436, 268435437, 268435438, 268435439, 268435440, 268435441, 268435442, 1073741822, 268435443,
    268435444, 268435445, 268435446, 268435447, 268435448, 268435449, 268435450, 268435451, 20, 1016, 1017, 4090,
    8185, 21, 248, 2042, 1018, 1019, 249, 2043, 250, 22, 23, 24,
    0, 1, 2, 25, 26, 27, 28, 29, 30, 31, 92, 251,
    32764, 32, 4091, 1020, 8186, 33, 93, 94, 95, 96, 97, 98,
    99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110,
    111, 112, 113, 114, 252, 115, 253, 8187, 524272, 8188, 16380, 34,
    32765, 3, 35, 4, 36, 5, 37, 38, 39, 6, 116, 117,
    40, 41, 42, 7, 43, 118, 44, 8, 9, 45, 119, 120,
    121, 122, 123, 32766, 2044, 16381, 8189, 268435452, 1048550, 4194258, 1048551, 1048552,
    4194259, 4194260, 4194261, 8388569, 4194262, 8388570, 8388571, 8388572, 8388573, 8388574, 16777195, 8388575,
    16777196, 16777197, 4194263, 8388576, 16777198, 8388577, 8388578, 8388579, 8388580, 2097116, 4194264, 8388581,
    4194265, 8388582, 8388583, 16777199, 4194266, 2097117, 1048553, 4194267, 4194268, 8388584, 8388585, 2097118,
    8388586, 4194269, 4194270, 16777200, 2097119, 4194271, 8388587, 8388588, 2097120, 2097121, 4194272, 2097122,
    8388589, 4194273, 8388590, 8388591, 1048554, 4194274, 4194275, 4194276, 8388592, 4194277, 4194278, 8388593,
    67108832, 67108833, 1048555, 524273, 4194279, 8388594, 4194280, 33554412, 67108834, 67108835, 67108836, 134217694,
    134217695, 67108837, 16777201, 33554413, 524274, 2097123, 67108838, 134217696, 134217697, 67108839, 134217698, 16777202,
    2097124, 2097125, 67108840, 67108841, 268435453, 134217699, 134217700, 134217701, 1048556, 16777203, 1048557, 2097126,
    4194281, 2097127, 2097128, 8388595, 4194282, 4194283, 33554414, 33554415, 16777204, 16777205, 67108842, 8388596,
    67108843, 134217702, 67108844, 67108845, 134217703, 134217704, 134217705, 134217706, 134217707, 268435454, 134217708, 134217709,
    134217710, 134217711, 134217712, 67108846,
]
HUFF_LENS = [
    13, 23, 28, 28, 28, 28, 28, 28, 28, 24, 30, 28, 28, 30, 28, 28, 28, 28, 28, 28, 28, 28, 30, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    6, 10, 10, 12, 13, 6, 8, 11, 10, 10, 8, 11, 8, 6, 6, 6, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 7, 8, 15, 6, 12, 10,
    13, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 7, 8, 13, 19, 13, 14, 6,
    15, 5, 6, 5, 6, 5, 6, 6, 6, 5, 7, 7, 6, 6, 6, 5, 6, 7, 6, 5, 5, 6, 7, 7, 7, 7, 7, 15, 11, 14, 13, 28,
    20, 22, 20, 20, 22, 22, 22, 23, 22, 23, 23, 23, 23, 23, 24, 23, 24, 24, 22, 23, 24, 23, 23, 23, 23, 21, 22, 23, 22, 23, 23, 24,
    22, 21, 20, 22, 22, 23, 23, 21, 23, 22, 22, 24, 21, 22, 23, 23, 21, 21, 22, 21, 23, 22, 23, 23, 20, 22, 22, 22, 23, 22, 22, 23,
    26, 26, 20, 19, 22, 23, 22, 25, 26, 26, 26, 27, 27, 26, 24, 25, 19, 21, 26, 27, 27, 26, 27, 24, 21, 21, 26, 26, 28, 27, 27, 27,
    20, 24, 20, 21, 22, 21, 21, 23, 22, 22, 25, 25, 24, 24, 26, 23, 26, 27, 26, 26, 27, 27, 27, 27, 27, 28, 27, 27, 27, 27, 27, 26,
]
STATIC = [
    (':authority', ''),
    (':method', 'GET'),
    (':method', 'POST'),
    (':path', '/'),
    (':path', '/index.html'),
    (':scheme', 'http'),
    (':scheme', 'https'),
    (':status', '200'),
    (':status', '204'),
    (':status', '206'),
    (':status', '304'),
    (':status', '400'),
    (':status', '404'),
    (':status', '500'),
    ('accept-charset', ''),
    ('accept-encoding', 'gzip, deflate'),
    ('accept-language', ''),
    ('accept-ranges', ''),
    ('accept', ''),
    ('access-control-allow-origin', ''),
    ('age', ''),
    ('allow', ''),
    ('authorization', ''),
    ('cache-control', ''),
    ('content-disposition', ''),
    ('content-encoding', ''),
    ('content-language', ''),
    ('content-length', ''),
    ('content-location', ''),
    ('content-range', ''),
    ('content-type', ''),
    ('cookie', ''),
    ('date', ''),
    ('etag', ''),
    ('expect', ''),
    ('expires', ''),
    ('from', ''),
    ('host', ''),
    ('if-match', ''),
    ('if-modified-since', ''),
    ('if-none-match', ''),
    ('if-range', ''),
    ('if-unmodified-since', ''),
    ('last-modified', ''),
    ('link', ''),
    ('location', ''),
    ('max-forwards', ''),
    ('proxy-authenticate', ''),
    ('proxy-authorization', ''),
    ('range', ''),
    ('referer', ''),
    ('refresh', ''),
    ('retry-after', ''),
    ('server', ''),
    ('set-cookie', ''),
    ('strict-transport-security', ''),
    ('transfer-encoding', ''),
    ('user-agent', ''),
    ('vary', ''),
    ('via', ''),
    ('www-authenticate', ''),
]
EOS = (0x3fffffff, 30)


def huff_encode(data: bytes) -> bytes:
    acc, n = 0, 0
    for b in data:
        acc = (acc << HUFF_LENS[b]) | HUFF_CODES[b]
        n += HUFF_LENS[b]
    pad = (8 - n % 8) % 8
    acc = (acc << pad) | ((1 << pad) - 1)
    n += pad
    return acc.to_bytes(n // 8, 'big') if n else b''


DECODE = {(HUFF_LENS[i], HUFF_CODES[i]): i for i in range(256)}


def huff_decode(data: bytes) -> bytes:
    out = bytearray()
    code, length = 0, 0
    for byte in data:
        for k in range(7, -1, -1):
            code = (code << 1) | ((byte >> k) & 1)
            length += 1
            if (length, code) in DECODE:
                out.append(DECODE[(length, code)])
                code, length = 0, 0
            elif length > 30:
                raise ValueError('no code')
    if length > 7 or code != (1 << length) - 1:
        raise ValueError('bad padding')
    return bytes(out)


def enc_int(value: int, n: int, flags: int) -> bytes:
    top = (1 << n) - 1
    if value < top:
        return bytes([flags | value])
    out = [flags | top]
    value -= top
    while value >= 128:
        out.append((value & 127) | 128)
        value >>= 7
    out.append(value)
    return bytes(out)


def dec_int(data: bytes, at: int, n: int):
    top = (1 << n) - 1
    v = data[at] & top
    at += 1
    if v < top:
        return v, at
    shift = 0
    while True:
        b = data[at]
        at += 1
        v += (b & 127) << shift
        shift += 7
        if b < 128:
            return v, at


class Table:
    def __init__(self, maxsize):
        self.ents = []  # newest first
        self.size = 0
        self.max = maxsize

    def evict(self, room):
        while self.size + room > self.max and self.ents:
            n, v = self.ents.pop()
            self.size -= len(n) + len(v) + 32

    def add(self, n: bytes, v: bytes):
        size = len(n) + len(v) + 32
        self.evict(size)
        if size <= self.max:
            self.ents.insert(0, (n, v))
            self.size += size

    def resize(self, m):
        self.max = m
        self.evict(0)


class Decoder:
    def __init__(self, table_max):
        self.t = Table(table_max)
        self.limit = table_max

    def entry(self, i):
        if i <= 61:
            n, v = STATIC[i - 1]
            return n.encode(), v.encode()
        return self.t.ents[i - 62]

    def string(self, b, at):
        huff = b[at] >= 128
        n, at = dec_int(b, at, 7)
        raw = b[at:at + n]
        assert len(raw) == n
        return (huff_decode(raw) if huff else raw), at + n

    def decode(self, b: bytes):
        out, at = [], 0
        while at < len(b):
            f = b[at]
            if f >= 128:
                i, at = dec_int(b, at, 7)
                out.append(self.entry(i))
            elif f >= 64 or f < 32:
                incr = f >= 64
                i, at = dec_int(b, at, 6 if incr else 4)
                if i == 0:
                    n, at = self.string(b, at)
                else:
                    n = self.entry(i)[0]
                v, at = self.string(b, at)
                if incr:
                    self.t.add(n, v)
                out.append((n, v))
            else:
                n, at = dec_int(b, at, 5)
                assert n <= self.limit
                self.t.resize(n)
        return [(n.decode('utf-8', 'surrogateescape'), v.decode('utf-8', 'surrogateescape')) for n, v in out]


class Encoder:
    def __init__(self, table_max, huffman=True, index=True, never=('authorization', 'proxy-authorization')):
        self.t = Table(table_max)
        self.want = table_max
        self.huffman = huffman
        self.index = index
        self.never = never
        self.updates = []

    def set_limit(self, n):
        m = min(n, self.want)
        if m != self.t.max:
            self.updates.append(m)
            if len(self.updates) > 2:
                least, last = min(self.updates), self.updates[-1]
                self.updates = [last] if least == last else [least, last]
            self.t.resize(m)

    def string(self, s: bytes) -> bytes:
        if self.huffman:
            h = huff_encode(s)
            if len(h) <= len(s):
                return enc_int(len(h), 7, 128) + h
        return enc_int(len(s), 7, 0) + s

    def find(self, name: str, value: str, full: bool) -> int:
        for i, (n, v) in enumerate(STATIC):
            if n == name and (not full or v == value):
                return i + 1
        for d, (n, v) in enumerate(self.t.ents):
            if n.decode() == name and (not full or v.decode() == value):
                return 62 + d
        return 0

    def encode(self, fields) -> bytes:
        out = b''
        for u in self.updates:
            out += enc_int(u, 5, 32)
        self.updates = []
        for name, value in fields:
            secret = name.lower() in [x.lower() for x in self.never]
            whole = 0 if secret else self.find(name, value, True)
            if whole:
                out += enc_int(whole, 7, 128)
                continue
            at = self.find(name, value, False)
            if secret:
                out += enc_int(at, 4, 16)
            elif self.index:
                out += enc_int(at, 6, 64)
                self.t.add(name.encode(), value.encode())
            else:
                out += enc_int(at, 4, 0)
            if at == 0:
                out += self.string(name.encode())
            out += self.string(value.encode())
        return out


def fields_text(fs):
    return '|'.join(f'{n}={v}' for n, v in fs)


def main():
    record = open(sys.argv[1], encoding='utf-8').read().split('\n')
    if record and record[-1] == '':
        record.pop()
    want = []

    def rfc(label, table, huffman, items):
        d = Decoder(table)
        e = Encoder(table, huffman, True, ())
        n = 0
        for h, fields in items:
            n += 1
            b = bytes.fromhex(h)
            got = d.decode(b)
            same = got == fields
            back = e.encode(fields)
            want.append(f"rfc {label}.{n}: decode {'ok' if same else 'BAD ' + repr(got)} encode {'same' if back == b else 'differs ' + back.hex()} table {d.t.size} in {len(d.t.ents)}")

    date1, date2 = 'Mon, 21 Oct 2013 20:13:21 GMT', 'Mon, 21 Oct 2013 20:13:22 GMT'
    loc = 'https://www.example.com'
    cookie = 'foo=ASDJKHQKBZXOQWEOPIUAXQWEOIU; max-age=3600; version=1'
    q1 = [(':method', 'GET'), (':scheme', 'http'), (':path', '/'), (':authority', 'www.example.com')]
    q2 = q1 + [('cache-control', 'no-cache')]
    q3 = [(':method', 'GET'), (':scheme', 'https'), (':path', '/index.html'), (':authority', 'www.example.com'), ('custom-key', 'custom-value')]
    r1 = [(':status', '302'), ('cache-control', 'private'), ('date', date1), ('location', loc)]
    r2 = [(':status', '307'), ('cache-control', 'private'), ('date', date1), ('location', loc)]
    r3 = [(':status', '200'), ('cache-control', 'private'), ('date', date2), ('location', loc), ('content-encoding', 'gzip'), ('set-cookie', cookie)]
    rfc('C.3', 4096, False, [('828684410f7777772e6578616d706c652e636f6d', q1), ('828684be58086e6f2d6361636865', q2), ('828785bf400a637573746f6d2d6b65790c637573746f6d2d76616c7565', q3)])
    rfc('C.4', 4096, True, [('828684418cf1e3c2e5f23a6ba0ab90f4ff', q1), ('828684be5886a8eb10649cbf', q2), ('828785bf408825a849e95ba97d7f8925a849e95bb8e8b4bf', q3)])
    rfc('C.5', 256, False, [('4803333032580770726976617465611d4d6f6e2c203231204f637420323031332032303a31333a323120474d546e1768747470733a2f2f7777772e6578616d706c652e636f6d', r1), ('4803333037c1c0bf', r2), ('88c1611d4d6f6e2c203231204f637420323031332032303a31333a323220474d54c05a04677a69707738666f6f3d4153444a4b48514b425a584f5157454f50495541585157454f49553b206d61782d6167653d333630303b2076657273696f6e3d31', r3)])
    rfc('C.6', 256, True, [('488264025885aec3771a4b6196d07abe941054d444a8200595040b8166e082a62d1bff6e919d29ad171863c78f0b97c8e9ae82ae43d3', r1), ('4883640effc1c0bf', r2), ('88c16196d07abe941054d444a8200595040b8166e084a62d1bffc05a839bd9ab77ad94e7821dd7f2e6c7b335dfdfcd5b3960d5af27087f3672c1ab270fb5291f9587316065c003ed4ee5b1063d5007', r3)])
    d = Decoder(4096)
    f = d.decode(bytes.fromhex('400a637573746f6d2d6b65790d637573746f6d2d686561646572'))
    want.append(f'rfc C.2.1 {fields_text(f)} table {d.t.size}')
    f = d.decode(bytes.fromhex('040c2f73616d706c652f70617468'))
    want.append(f'rfc C.2.2 {fields_text(f)} table {d.t.size}')
    f = d.decode(bytes.fromhex('100870617373776f726406736563726574'))
    want.append(f'rfc C.2.3 {fields_text(f)} never true table {d.t.size}')
    f = d.decode(bytes.fromhex('82'))
    want.append(f'rfc C.2.4 {fields_text(f)}')
    want.append(f"int C.1.1 {enc_int(10, 5, 0).hex()} {dec_int(bytes.fromhex('0a'), 0, 5)}".replace('(', '(').replace(')', ')'))
    want.append(f"int C.1.2 {enc_int(1337, 5, 0).hex()} {dec_int(bytes.fromhex('1f9a0a'), 0, 5)}")
    want.append(f"int C.1.3 {enc_int(42, 8, 0).hex()} {dec_int(bytes.fromhex('2a'), 0, 8)}")
    want.append(f"huffman {huff_encode(b'www.example.com').hex()} {huff_encode(b'no-cache').hex()} {huff_encode(b'custom-key').hex()}")
    alphabet = bytes(range(256))
    coded = huff_encode(alphabet)
    h = coded.hex()
    want.append(f"huffman alphabet {len(coded)} {len(h)} {h[:40]} {h[-40:]} back {str(huff_decode(coded) == alphabet).lower()}")
    names = [':method', ':path', 'accept', 'cookie', 'x-request-id', 'content-type', 'user-agent', 'x-long-name-for-the-table', 'authorization', 'set-cookie', 'etag', 'x-a']
    values = ['GET', '/', '/index.html', 'text/html', 'application/json', 'abc', 'a longer value, with spaces', 'Zm9vYmFy', '0', '12345', 'été 中', 'x']
    cfg = 0
    for table, huffman, index in [(4096, True, True), (4096, False, True), (256, True, True), (100, True, True), (0, True, True), (4096, True, False), (60, False, True)]:
        cfg += 1
        seed = 1000 + cfg
        e = Encoder(table, huffman, index)
        dec = Decoder(table)
        for block in range(8):
            if block == 3:
                e.set_limit(40)
                dec.limit = table
            if block == 5:
                e.set_limit(5000)
            fields = []
            seed = (seed * 1103515245 + 12345) & 2147483647
            n = 1 + (seed >> 16) % 6
            for _ in range(n):
                seed = (seed * 1103515245 + 12345) & 2147483647
                a = (seed >> 16) % len(names)
                seed = (seed * 1103515245 + 12345) & 2147483647
                b = (seed >> 16) % len(values)
                fields.append((names[a], values[b]))
            data = e.encode(fields)
            got = dec.decode(data)
            want.append(f"hpack {cfg} {block} {data.hex()} {'ok' if got == fields else 'BAD'} table {e.t.size} {len(e.t.ents)} {dec.t.size} {len(dec.t.ents)}")
    seed = 7
    for k in range(40):
        seed = (seed * 1103515245 + 12345) & 2147483647
        ln = (seed >> 16) % 24
        seed = (seed * 1103515245 + 12345) & 2147483647
        kind = (seed >> 16) % 12
        seed = (seed * 1103515245 + 12345) & 2147483647
        flags = (seed >> 16) & 255
        seed = (seed * 1103515245 + 12345) & 2147483647
        sid = ((seed >> 8) * (seed & 255)) & 4294967295
        raw = bytearray([0, 0, ln, kind, flags, (sid >> 24) & 255, (sid >> 16) & 255, (sid >> 8) & 255, sid & 255])
        have = (k % 5) * (ln + 3) // 4
        for _ in range(have):
            seed = (seed * 1103515245 + 12345) & 2147483647
            raw.append((seed >> 16) & 255)
        data = bytes(raw)
        for mx in (16384, 10):
            n = (data[0] << 16) | (data[1] << 8) | data[2]
            names_f = {0: 'DATA', 1: 'HEADERS', 2: 'PRIORITY', 3: 'RST_STREAM', 4: 'SETTINGS', 5: 'PUSH_PROMISE', 6: 'PING', 7: 'GOAWAY', 8: 'WINDOW_UPDATE', 9: 'CONTINUATION'}
            if n > mx:
                want.append(f'frame {k} {mx}: error 6')
            elif len(data) < 9 + n:
                want.append(f'frame {k} {mx}: more')
            else:
                st = ((data[5] & 127) << 24) | (data[6] << 16) | (data[7] << 8) | data[8]
                want.append(f"frame {k} {mx}: {names_f.get(data[3], 'UNKNOWN')} {data[3]} flags {data[4]} stream {st} {data[9:9 + n].hex()} end {9 + n} again true")
    if want != record:
        for i, (a, b) in enumerate(zip(want, record)):
            if a != b:
                print(f'line {i + 1} differs:\n golden: {a}\n record: {b}')
                sys.exit(1)
        print(f'the record has {len(record)} lines, the golden {len(want)}')
        sys.exit(1)
    print(f'{len(want)} lines agree')


if __name__ == "__main__":
    main()
