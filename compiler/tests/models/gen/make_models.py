#!/usr/bin/env python3
"""Writes the test files of `compiler/tests/models` and their expected output (`expected.txt`).

An INDEPENDENT oracle for `std.mmap`, `std.safetensors` and `std.gguf`: it uses only the Python 3 standard library (struct, json, hashlib) and none
of the Siqod code. It builds small safetensors and GGUF files with known tensors, hand-built hostile files, and computes by its own formulas what a
reader must print: the tensor lists and the values (decoded by `struct` and by the formats' definitions, dequantised with every F32 operation rounded
to single as ggml's C code does without a fused multiply-add). `models_cases.sq` prints the same lines; the test compares them.

    python3 make_models.py OUTDIR        # writes OUTDIR/data/*, OUTDIR/expected.txt
"""
import hashlib
import json
import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'tools'))
import gen_kquant  # the independent K-quant reference (9.783)

MASK = (1 << 64) - 1


class Rng:
    """xorshift64*: the same numbers on every Python."""

    def __init__(self, seed):
        self.s = seed & MASK or 1

    def next(self):
        x = self.s
        x ^= x >> 12
        x ^= (x << 25) & MASK
        x ^= x >> 27
        self.s = x
        return (x * 0x2545F4914F6CDD1D) & MASK

    def below(self, n):
        return (self.next() >> 11) % n

    def uniform(self, lo, hi):
        return lo + (hi - lo) * ((self.next() >> 11) / float(1 << 53))


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def f32bits(x):
    return struct.unpack('<I', struct.pack('<f', x))[0]


def f64bits(x):
    return struct.unpack('<Q', struct.pack('<d', x))[0]


def h8(n):
    return '%08x' % (n & 0xFFFFFFFF)


def h16(n):
    return '%016x' % (n & MASK)


def fnv64(words):
    h = 0xCBF29CE484222325
    for w in words:
        for k in range(4):
            h ^= (w >> (8 * k)) & 255
            h = (h * 0x100000001B3) & MASK
    return h


# ---------------------------------------------------------------------------------------------- element types of safetensors
# name, bytes, order of the reference implementation's enumeration (the writer sorts by it, largest first)
ST = [('BOOL', 1), ('U8', 1), ('I8', 1), ('F8_E5M2', 1), ('F8_E4M3', 1), ('I16', 2), ('U16', 2), ('F16', 2), ('BF16', 2),
      ('I32', 4), ('U32', 4), ('F32', 4), ('F64', 8), ('I64', 8), ('U64', 8)]
ST_RANK = {n: i for i, (n, _) in enumerate(ST)}
ST_SIZE = dict(ST)


def decode_e4m3(b):
    s = -1.0 if b & 128 else 1.0
    e = (b >> 3) & 15
    m = b & 7
    if e == 15 and m == 7:
        return float('nan')
    if e == 0:
        return s * (m / 8.0) * 2.0 ** -6
    return s * (1 + m / 8.0) * 2.0 ** (e - 7)


def decode_e5m2(b):
    s = -1.0 if b & 128 else 1.0
    e = (b >> 2) & 31
    m = b & 3
    if e == 31:
        return s * float('inf') if m == 0 else float('nan')
    if e == 0:
        return s * (m / 4.0) * 2.0 ** -14
    return s * (1 + m / 4.0) * 2.0 ** (e - 15)


def element(dtype, raw):
    """The value of one element as printed by the cases: floats as the 16 hex digits of the double, integers in decimal."""
    if dtype == 'BOOL':
        return str(raw[0])
    if dtype == 'U8':
        return str(raw[0])
    if dtype == 'I8':
        return str(struct.unpack('<b', raw)[0])
    if dtype == 'I16':
        return str(struct.unpack('<h', raw)[0])
    if dtype == 'U16':
        return str(struct.unpack('<H', raw)[0])
    if dtype == 'I32':
        return str(struct.unpack('<i', raw)[0])
    if dtype == 'U32':
        return str(struct.unpack('<I', raw)[0])
    if dtype == 'I64':
        return str(struct.unpack('<q', raw)[0])
    if dtype == 'U64':
        # the reader gives U64 as a signed Int: bit 63 set is negative
        return str(struct.unpack('<q', raw)[0])
    if dtype == 'F64':
        x = struct.unpack('<d', raw)[0]
    elif dtype == 'F32':
        x = struct.unpack('<f', raw)[0]
    elif dtype == 'F16':
        x = struct.unpack('<e', raw)[0]
    elif dtype == 'BF16':
        x = struct.unpack('<f', b'\x00\x00' + raw)[0]
    elif dtype == 'F8_E4M3':
        x = decode_e4m3(raw[0])
    elif dtype == 'F8_E5M2':
        x = decode_e5m2(raw[0])
    else:
        raise ValueError(dtype)
    if x != x:
        return 'nan'
    return h16(f64bits(x))


def random_tensor(rng, dtype, count):
    """The bytes of `count` elements of `dtype`: finite values for the floats (a NaN has its own case)."""
    out = bytearray()
    for _ in range(count):
        if dtype == 'F64':
            out += struct.pack('<d', rng.uniform(-100, 100))
        elif dtype == 'F32':
            out += struct.pack('<f', rng.uniform(-100, 100))
        elif dtype == 'F16':
            out += struct.pack('<e', rng.uniform(-50, 50))
        elif dtype == 'BF16':
            out += struct.pack('<I', f32bits(rng.uniform(-50, 50)) & 0xFFFF0000)[2:]
        elif dtype == 'F8_E4M3':
            b = rng.below(256)
            while b & 127 == 127:
                b = rng.below(256)
            out.append(b)
        elif dtype == 'F8_E5M2':
            b = rng.below(256)
            while (b >> 2) & 31 == 31:
                b = rng.below(256)
            out.append(b)
        elif dtype == 'BOOL':
            out.append(rng.below(2))
        else:
            for _ in range(ST_SIZE[dtype]):
                out.append(rng.below(256))
    return bytes(out)


def st_file(tensors, meta=None, pad_extra=0):
    """The canonical safetensors file of [(name, dtype, shape, data)]: dtype rank descending, then name; compact JSON; padded to 8."""
    order = sorted(tensors, key=lambda t: (-ST_RANK[t[1]], t[0]))
    header = {}
    if meta:
        header['__metadata__'] = dict(sorted(meta))  # keys in byte order: the same file for the same content
    at = 0
    for name, dtype, shape, data in order:
        header[name] = {'dtype': dtype, 'shape': list(shape), 'data_offsets': [at, at + len(data)]}
        at += len(data)
    text = json.dumps(header, separators=(',', ':'), ensure_ascii=False).encode('utf-8')
    text += b' ' * ((8 - len(text) % 8) % 8 + pad_extra)
    return struct.pack('<Q', len(text)) + text + b''.join(t[3] for t in order), order


def prod(shape):
    n = 1
    for d in shape:
        n *= d
    return n


def st_lines(label, blob, order, meta):
    n = struct.unpack('<Q', blob[:8])[0]
    total = len(blob) - 8 - n
    ms = ';'.join('%s=%s' % kv for kv in meta) if meta else '-'
    lines = ['st %s tensors=%d meta=%s data=%d header=%d' % (label, len(order), ms, total, n)]
    at = 0
    for name, dtype, shape, data in order:
        size = ST_SIZE[dtype]
        vals = []
        for i in range(min(6, prod(shape))):
            vals.append(element(dtype, data[i * size:(i + 1) * size]))
        lines.append(' t %s %s [%s] %d-%d : %s' % (name, dtype, ','.join(map(str, shape)), at, at + len(data), ' '.join(vals)))
        at += len(data)
    return lines


# ---------------------------------------------------------------------------------------------- hostile safetensors
def raw_st(header_bytes, data=b'', length=None):
    return struct.pack('<Q', len(header_bytes) if length is None else length) + header_bytes + data


def pad8(s):
    b = s.encode('utf-8') if isinstance(s, str) else s
    return b + b' ' * ((8 - len(b) % 8) % 8)


def bad_safetensors():
    cases = []

    def add(label, tag, blob):
        cases.append((label, tag, blob))

    good4 = struct.pack('<4B', 1, 2, 3, 4)
    one = '{"a":{"dtype":"U8","shape":[4],"data_offsets":[0,4]}}'
    add('empty', 'TooShort', b'')
    add('seven', 'TooShort', b'\x01\x00\x00\x00\x00\x00\x00')
    add('length_2_63', 'HeaderTooLarge', struct.pack('<Q', 1 << 63) + b'{}' * 4)
    add('length_100M_plus_1', 'HeaderTooLarge', struct.pack('<Q', 100000001) + b'{' * 64)
    add('length_longer_than_file', 'HeaderLength', struct.pack('<Q', 4000) + b'{}' + b' ' * 6)
    add('length_zero', 'HeaderStart', struct.pack('<Q', 0))
    add('no_brace', 'HeaderStart', raw_st(b' {}      '))
    add('not_utf8', 'NotUtf8', raw_st(b'{"a\xff":1}   '))
    add('truncated_json', 'Json', raw_st(pad8('{"a":')))
    add('trailing_comma_json', 'Json', raw_st(pad8('{"a":1,}')))
    add('duplicate_tensor', 'DuplicateName', raw_st(pad8('{"a":{"dtype":"U8","shape":[1],"data_offsets":[0,1]},"a":{"dtype":"U8","shape":[1],"data_offsets":[1,2]}}'), b'\x00\x00'))
    add('duplicate_field', 'DuplicateName', raw_st(pad8('{"a":{"dtype":"U8","dtype":"U8","shape":[1],"data_offsets":[0,1]}}'), b'\x00'))
    add('duplicate_metadata', 'DuplicateName', raw_st(pad8('{"__metadata__":{},"__metadata__":{}}')))
    add('metadata_number', 'BadMetadata', raw_st(pad8('{"__metadata__":{"k":1}}')))
    add('metadata_list', 'BadMetadata', raw_st(pad8('{"__metadata__":[]}')))
    add('tensor_not_object', 'BadHeader', raw_st(pad8('{"a":[]}')))
    add('missing_dtype', 'BadHeader', raw_st(pad8('{"a":{"shape":[4],"data_offsets":[0,4]}}'), good4))
    add('missing_offsets', 'BadHeader', raw_st(pad8('{"a":{"dtype":"U8","shape":[4]}}'), good4))
    add('unknown_member', 'BadHeader', raw_st(pad8('{"a":{"dtype":"U8","shape":[4],"data_offsets":[0,4],"x":1}}'), good4))
    add('dtype_not_text', 'BadHeader', raw_st(pad8('{"a":{"dtype":1,"shape":[4],"data_offsets":[0,4]}}'), good4))
    add('unknown_dtype', 'UnknownDtype', raw_st(pad8('{"a":{"dtype":"F4","shape":[4],"data_offsets":[0,2]}}'), b'\x00\x00'))
    add('lowercase_dtype', 'UnknownDtype', raw_st(pad8('{"a":{"dtype":"f32","shape":[1],"data_offsets":[0,4]}}'), good4))
    add('negative_dimension', 'BadShape', raw_st(pad8('{"a":{"dtype":"U8","shape":[-1],"data_offsets":[0,0]}}')))
    add('fractional_dimension', 'BadShape', raw_st(pad8('{"a":{"dtype":"U8","shape":[2.5],"data_offsets":[0,0]}}')))
    add('shape_not_list', 'BadShape', raw_st(pad8('{"a":{"dtype":"U8","shape":4,"data_offsets":[0,4]}}'), good4))
    add('shape_65_dims', 'BadHeader', raw_st(pad8('{"a":{"dtype":"U8","shape":[' + ','.join(['1'] * 65) + '],"data_offsets":[0,1]}}'), b'\x00'))
    add('shape_nested', 'BadHeader', raw_st(pad8('{"a":{"dtype":"U8","shape":[[1]],"data_offsets":[0,1]}}'), b'\x00'))
    add('nesting_600', 'BadHeader', raw_st(pad8('{"a":' + '[' * 600 + ']' * 600 + '}')))
    add('shape_overflow', 'BadShape', raw_st(pad8('{"a":{"dtype":"U8","shape":[4294967296,4294967296,4294967296],"data_offsets":[0,0]}}')))
    add('bytes_overflow', 'BadShape', raw_st(pad8('{"a":{"dtype":"F64","shape":[1152921504606846976],"data_offsets":[0,0]}}')))
    add('offset_gap', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[2],"data_offsets":[0,2]},"b":{"dtype":"U8","shape":[2],"data_offsets":[3,5]}}'), b'\x00' * 5))
    add('offset_overlap', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[2],"data_offsets":[0,2]},"b":{"dtype":"U8","shape":[2],"data_offsets":[1,3]}}'), b'\x00' * 3))
    add('offset_not_zero', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[2],"data_offsets":[1,3]}}'), b'\x00' * 3))
    add('end_before_start', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[0],"data_offsets":[2,0]}}'), b'\x00\x00'))
    add('offset_negative', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[1],"data_offsets":[-1,0]}}')))
    add('offset_huge', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[1],"data_offsets":[0,9223372036854775808]}}')))
    add('offsets_three', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[1],"data_offsets":[0,1,2]}}'), b'\x00'))
    add('same_bytes_twice', 'BadOffsets', raw_st(pad8('{"a":{"dtype":"U8","shape":[2],"data_offsets":[0,2]},"b":{"dtype":"U8","shape":[2],"data_offsets":[0,2]}}'), b'\x00\x00'))
    add('size_too_big', 'SizeMismatch', raw_st(pad8('{"a":{"dtype":"F32","shape":[2],"data_offsets":[0,4]}}'), good4))
    add('size_too_small', 'SizeMismatch', raw_st(pad8('{"a":{"dtype":"U8","shape":[2],"data_offsets":[0,4]}}'), good4))
    add('scalar_with_two_bytes', 'SizeMismatch', raw_st(pad8('{"a":{"dtype":"U8","shape":[],"data_offsets":[0,2]}}'), b'\x00\x00'))
    add('trailing_bytes', 'Trailing', raw_st(pad8(one), good4 + b'\x00'))
    add('cut_data', 'Truncated', raw_st(pad8(one), good4[:3]))
    add('no_data', 'Truncated', raw_st(pad8(one)))
    return cases


# ---------------------------------------------------------------------------------------------- GGUF
GT = {'F32': (0, 1, 4), 'F16': (1, 1, 2), 'Q4_0': (2, 32, 18), 'Q4_1': (3, 32, 20), 'Q5_0': (6, 32, 22), 'Q5_1': (7, 32, 24),
      'Q8_0': (8, 32, 34), 'Q8_1': (9, 32, 36), 'Q2_K': (10, 256, 84), 'Q3_K': (11, 256, 110), 'Q4_K': (12, 256, 144),
      'Q5_K': (13, 256, 176), 'Q6_K': (14, 256, 210), 'Q8_K': (15, 256, 292), 'I8': (24, 1, 1), 'I16': (25, 1, 2), 'I32': (26, 1, 4),
      'I64': (27, 1, 8), 'F64': (28, 1, 8), 'BF16': (30, 1, 2)}
GT_BY_CODE = {v[0]: k for k, v in GT.items()}


def gstr(s):
    b = s.encode('utf-8') if isinstance(s, str) else s
    return struct.pack('<Q', len(b)) + b


# value type codes
V = {'u8': 0, 'i8': 1, 'u16': 2, 'i16': 3, 'u32': 4, 'i32': 5, 'f32': 6, 'bool': 7, 'str': 8, 'arr': 9, 'u64': 10, 'i64': 11, 'f64': 12}
FMT = {'u8': '<B', 'i8': '<b', 'u16': '<H', 'i16': '<h', 'u32': '<I', 'i32': '<i', 'f32': '<f', 'u64': '<Q', 'i64': '<q', 'f64': '<d'}


def gval(t, v):
    if t == 'str':
        return gstr(v)
    if t == 'bool':
        return struct.pack('<B', 1 if v else 0)
    if t == 'arr':
        et, items = v
        return struct.pack('<IQ', V[et], len(items)) + b''.join(gval(et, x) for x in items)
    return struct.pack(FMT[t], v)


def gkv(key, t, v):
    return gstr(key) + struct.pack('<I', V[t]) + gval(t, v)


def gguf_file(kvs, tensors, version=3, alignment=32, align_in_kv=True):
    """kvs: [(key, type, value)], tensors: [(name, type, dims, data)] written in this order, each padded to the alignment."""
    out = b'GGUF' + struct.pack('<IQQ', version, len(tensors), len(kvs) + (1 if align_in_kv and alignment != 32 else 0))
    for k, t, v in kvs:
        out += gkv(k, t, v)
    if align_in_kv and alignment != 32:
        out += gkv('general.alignment', 'u32', alignment)
    at = 0
    offs = []
    for name, ty, dims, data in tensors:
        out += gstr(name) + struct.pack('<I', len(dims)) + b''.join(struct.pack('<Q', d) for d in dims) + struct.pack('<IQ', GT[ty][0], at)
        offs.append(at)
        at += (len(data) + alignment - 1) // alignment * alignment
    out += b'\x00' * ((alignment - len(out) % alignment) % alignment)
    start = len(out)
    for (name, ty, dims, data) in tensors:
        out += data + b'\x00' * ((alignment - len(data) % alignment) % alignment)
    return out, start, offs


def half(b):
    return struct.unpack('<e', b)[0]


def q_block_bytes(rng, ty):
    """One random valid block of the type and the 32 (256) values it dequantises to as the F32 numbers ggml's reference code gives."""
    def scale():
        return struct.pack('<e', rng.uniform(-3, 3))
    if ty == 'Q8_0':
        d = scale()
        qs = [rng.below(256) for _ in range(32)]
        df = half(d)
        vals = [f32(((q - 256) if q >= 128 else q) * df) for q in qs]
        return d + bytes(qs), vals
    if ty == 'Q4_0':
        d = scale()
        qs = [rng.below(256) for _ in range(16)]
        df = half(d)
        vals = [0.0] * 32
        for j in range(16):
            vals[j] = f32(((qs[j] & 15) - 8) * df)
            vals[j + 16] = f32(((qs[j] >> 4) - 8) * df)
        return d + bytes(qs), vals
    if ty == 'Q4_1':
        d = scale()
        m = scale()
        qs = [rng.below(256) for _ in range(16)]
        df, mf = half(d), half(m)
        vals = [0.0] * 32
        for j in range(16):
            vals[j] = f32(f32((qs[j] & 15) * df) + mf)
            vals[j + 16] = f32(f32((qs[j] >> 4) * df) + mf)
        return d + m + bytes(qs), vals
    if ty == 'Q5_0':
        d = scale()
        qh = rng.below(1 << 32)
        qs = [rng.below(256) for _ in range(16)]
        df = half(d)
        vals = [0.0] * 32
        for j in range(16):
            x0 = ((qs[j] & 15) | (((qh >> j) & 1) << 4)) - 16
            x1 = ((qs[j] >> 4) | (((qh >> (j + 16)) & 1) << 4)) - 16
            vals[j] = f32(x0 * df)
            vals[j + 16] = f32(x1 * df)
        return d + struct.pack('<I', qh) + bytes(qs), vals
    if ty == 'Q5_1':
        d = scale()
        m = scale()
        qh = rng.below(1 << 32)
        qs = [rng.below(256) for _ in range(16)]
        df, mf = half(d), half(m)
        vals = [0.0] * 32
        for j in range(16):
            x0 = (qs[j] & 15) | (((qh >> j) & 1) << 4)
            x1 = (qs[j] >> 4) | (((qh >> (j + 16)) & 1) << 4)
            vals[j] = f32(f32(x0 * df) + mf)
            vals[j + 16] = f32(f32(x1 * df) + mf)
        return d + m + struct.pack('<I', qh) + bytes(qs), vals
    raise ValueError(ty)


def gguf_tensor(rng, ty, dims):
    """(data bytes, list of the F32 bit patterns of the dequantised elements, or None when the type is layout-only)."""
    count = prod(dims)
    code, block, nbytes = GT[ty]
    if ty in ('Q8_0', 'Q4_0', 'Q4_1', 'Q5_0', 'Q5_1'):
        data = b''
        vals = []
        for _ in range(count // block):
            b, v = q_block_bytes(rng, ty)
            data += b
            vals += v
        return data, [f32bits(v) for v in vals]
    if ty == 'F32':
        xs = [f32(rng.uniform(-10, 10)) for _ in range(count)]
        return b''.join(struct.pack('<f', x) for x in xs), [f32bits(x) for x in xs]
    if ty == 'F16':
        data = b''.join(struct.pack('<e', rng.uniform(-10, 10)) for _ in range(count))
        return data, [f32bits(struct.unpack('<e', data[2 * i:2 * i + 2])[0]) for i in range(count)]
    if ty == 'BF16':
        words = [(f32bits(rng.uniform(-10, 10)) >> 16) for _ in range(count)]
        return b''.join(struct.pack('<H', w) for w in words), [w << 16 for w in words]
    if ty == 'F64':
        xs = [rng.uniform(-1e3, 1e3) for _ in range(count)]
        return b''.join(struct.pack('<d', x) for x in xs), [f32bits(x) for x in xs]
    if ty in ('I8', 'I16', 'I32', 'I64'):
        size = nbytes
        lim = {'I8': 128, 'I16': 32768, 'I32': 1 << 31, 'I64': 1 << 62}[ty]
        xs = [rng.below(2 * lim) - lim for _ in range(count)]
        fmt = {'I8': '<b', 'I16': '<h', 'I32': '<i', 'I64': '<q'}[ty]
        return b''.join(struct.pack(fmt, x) for x in xs), [f32bits(float(x)) for x in xs]
    # layout only: random bytes of the right size
    nb = count // block * nbytes
    data = bytes(rng.below(256) for _ in range(nb))
    if ty in gen_kquant.DEQ:
        # the K-quants: the independent reference of tools/gen_kquant.py (a translation of ggml's `dequantize_row_*`)
        vals = []
        for i in range(count // block):
            vals += [gen_kquant.bits32(v) for v in gen_kquant.DEQ[ty](data[i * nbytes:(i + 1) * nbytes])]
        return data, vals
    return data, None


def render_kv(t, v):
    if t in ('u8', 'i8', 'u16', 'i16', 'u32', 'i32', 'i64'):
        return str(v)
    if t == 'u64':
        return str(struct.unpack('<q', struct.pack('<Q', v))[0])
    if t == 'f32':
        return h8(f32bits(v))
    if t == 'f64':
        return h16(f64bits(v))
    if t == 'bool':
        return 'true' if v else 'false'
    if t == 'str':
        return '"%s"' % v
    et, items = v
    shown = ','.join(render_kv(et, x) for x in items[:4])
    return '%s[%d]:%s' % (et, len(items), shown)


def gguf_lines(label, kvs, tensors, built, start, offs, version, alignment):
    lines = ['gguf %s v=%d kv=%d tensors=%d align=%d data=%d' % (label, version, len(kvs) + (1 if alignment != 32 else 0), len(tensors), alignment, start)]
    allkv = list(kvs) + ([('general.alignment', 'u32', alignment)] if alignment != 32 else [])
    for k, t, v in allkv:
        lines.append(' kv %s %s %s' % (k, t, render_kv(t, v)))
    for (name, ty, dims, data, vals), off in zip(built, offs):
        lines.append(' t %s %s [%s] %d %d' % (name, ty, ','.join(map(str, dims)), off, len(data)))
    for (name, ty, dims, data, vals), off in zip(built, offs):
        if vals is None:
            lines.append(' v %s unsupported' % name)
        else:
            first = vals[:1000]
            lines.append(' v %s n=%d fnv=%s : %s' % (name, len(first), h16(fnv64(first)), ' '.join(h8(x) for x in first[:6])))
    return lines


def bad_gguf():
    cases = []

    def add(label, tag, blob):
        cases.append((label, tag, blob))

    kv_ok = [('general.architecture', 'str', 'llama')]
    t_ok = [('w', 'F32', [4], struct.pack('<4f', 1, 2, 3, 4))]
    good, start, _ = gguf_file(kv_ok, t_ok)
    add('empty', 'Truncated', b'')
    add('magic', 'Magic', b'GGUX' + good[4:])
    add('magic_lower', 'Magic', b'gguf' + good[4:])
    add('version_1', 'Version', good[:4] + struct.pack('<I', 1) + good[8:])
    add('version_4', 'Version', good[:4] + struct.pack('<I', 4) + good[8:])
    add('version_big_endian', 'Version', good[:4] + struct.pack('>I', 3) + good[8:])
    add('tensor_count_huge', 'Count', good[:8] + struct.pack('<Q', 1 << 40) + good[16:])
    add('tensor_count_negative', 'Count', good[:8] + struct.pack('<Q', (1 << 64) - 1) + good[16:])
    add('kv_count_huge', 'Count', good[:16] + struct.pack('<Q', 1 << 30) + good[24:])
    add('cut_after_magic', 'Truncated', good[:5])
    add('cut_in_counts', 'Truncated', good[:20])
    add('cut_in_key', 'Truncated', good[:30])
    add('cut_in_tensor_info', 'Truncated', good[:90])
    add('data_cut_off', 'BadOffset', good[:start + 8])
    # one more tensor than the header holds
    add('tensor_count_one_too_many', 'BadTensor', good[:8] + struct.pack('<Q', 2) + good[16:])
    add('key_length_huge', 'BadString', good[:24] + struct.pack('<Q', 1 << 62) + good[32:])
    add('key_not_utf8', 'BadString', gguf_file([('k\xff', 'u8', 1)], [])[0].replace(b'k\xc3\xbf', b'k\xff\xfe'))
    add('duplicate_key', 'DuplicateKey', gguf_file([('a', 'u8', 1), ('a', 'u8', 2)], [])[0])
    # a value type that does not exist: replace the type word of the first key
    blob, _, _ = gguf_file([('a', 'u8', 1)], [])
    pos = 24 + 8 + 1
    add('value_type_99', 'BadValueType', blob[:pos] + struct.pack('<I', 99) + blob[pos + 4:])
    add('array_of_type_13', 'BadValueType', gguf_file([('a', 'u8', 1)], [])[0][:pos] + struct.pack('<I', 9) + struct.pack('<IQ', 13, 0) + b'\x00' * 8)
    deep_blob = b'GGUF' + struct.pack('<IQQ', 3, 0, 1) + gstr('d') + struct.pack('<I', 9) + struct.pack('<IQ', 9, 1) + struct.pack('<IQ', 9, 1) + struct.pack('<IQ', 9, 1) + struct.pack('<IQ', 9, 1) + struct.pack('<IQ', 0, 1) + b'\x01'
    add('arrays_nested_5', 'TooDeep', deep_blob + b'\x00' * 32)
    add('array_count_beyond_file', 'Count', b'GGUF' + struct.pack('<IQQ', 3, 0, 1) + gstr('a') + struct.pack('<I', 9) + struct.pack('<IQ', 0, 1 << 40))
    add('array_count_beyond_bytes', 'Truncated', b'GGUF' + struct.pack('<IQQ', 3, 0, 1) + gstr('a') + struct.pack('<I', 9) + struct.pack('<IQ', 0, 1000000) + b'\x00' * 100)
    add('array_of_strings_beyond_bytes', 'Truncated', b'GGUF' + struct.pack('<IQQ', 3, 0, 1) + gstr('a') + struct.pack('<I', 9) + struct.pack('<IQ', 8, 5000000) + b'\x00' * 100)
    add('alignment_zero', 'BadAlignment', gguf_file(kv_ok + [('general.alignment', 'u32', 0)], [], alignment=32, align_in_kv=False)[0])
    add('alignment_three', 'BadAlignment', gguf_file(kv_ok + [('general.alignment', 'u32', 3)], [], alignment=32, align_in_kv=False)[0])
    add('alignment_text', 'BadAlignment', gguf_file(kv_ok + [('general.alignment', 'str', '32')], [], alignment=32, align_in_kv=False)[0])
    add('alignment_2_pow_21', 'BadAlignment', gguf_file(kv_ok + [('general.alignment', 'u32', 1 << 21)], [], alignment=32, align_in_kv=False)[0])
    # tensors
    def with_info(name=b'w', nd=1, dims=(4,), code=0, off=0, data=b'\x00' * 16, align=32, count=1):
        body = gstr(name) + struct.pack('<I', nd) + b''.join(struct.pack('<Q', d) for d in dims) + struct.pack('<IQ', code, off)
        head = b'GGUF' + struct.pack('<IQQ', 3, count, 0) + body
        head += b'\x00' * ((align - len(head) % align) % align)
        return head + data
    add('zero_dimensions', 'BadTensor', with_info(nd=0, dims=()))
    add('five_dimensions', 'BadTensor', with_info(nd=5, dims=(1, 1, 1, 1, 1)))
    add('dimension_negative', 'BadTensor', with_info(dims=((1 << 64) - 1,)))
    add('dimensions_overflow', 'BadTensor', with_info(nd=3, dims=(1 << 31, 1 << 31, 1 << 31), data=b''))
    add('first_dim_not_block', 'BadTensor', with_info(dims=(33,), code=8, data=b'\x00' * 100))
    add('bytes_overflow', 'BadTensor', with_info(nd=2, dims=(1 << 31, 1 << 31), code=28, data=b''))
    add('unknown_type', 'UnknownType', with_info(code=99))
    add('type_removed_4', 'UnknownType', with_info(code=4))
    add('name_too_long', 'BadString', with_info(name=b'x' * 65))
    add('offset_unaligned', 'BadOffset', with_info(off=8, data=b'\x00' * 32))
    add('offset_beyond_data', 'BadOffset', with_info(off=64, data=b'\x00' * 32))
    add('size_beyond_data', 'BadOffset', with_info(dims=(8,), data=b'\x00' * 16))
    add('offset_negative', 'BadOffset', with_info(off=(1 << 63) + 32))
    add('data_missing', 'NoData', with_info(data=b'')[:60])
    two = b'GGUF' + struct.pack('<IQQ', 3, 2, 0)
    two += gstr('a') + struct.pack('<I', 1) + struct.pack('<Q', 16) + struct.pack('<IQ', 0, 0)
    two += gstr('b') + struct.pack('<I', 1) + struct.pack('<Q', 8) + struct.pack('<IQ', 0, 32)
    two += b'\x00' * ((32 - len(two) % 32) % 32)
    add('tensors_overlap', 'Overlap', two + b'\x00' * 64)
    dup = b'GGUF' + struct.pack('<IQQ', 3, 2, 0)
    dup += gstr('a') + struct.pack('<I', 1) + struct.pack('<Q', 4) + struct.pack('<IQ', 0, 0)
    dup += gstr('a') + struct.pack('<I', 1) + struct.pack('<Q', 4) + struct.pack('<IQ', 0, 32)
    dup += b'\x00' * ((32 - len(dup) % 32) % 32)
    add('duplicate_tensor', 'DuplicateKey', dup + b'\x00' * 64)
    return cases


# ---------------------------------------------------------------------------------------------- the files and the expected lines
def main():
    out = sys.argv[1]
    data_dir = os.path.join(out, 'data')
    os.makedirs(data_dir, exist_ok=True)
    rng = Rng(20261218)
    lines = []

    def write(name, blob):
        with open(os.path.join(data_dir, name), 'wb') as f:
            f.write(blob)

    # --- safetensors
    sample = [
        ('embed.weight', 'F32', [4, 3], random_tensor(rng, 'F32', 12)),
        ('layer.0.q', 'F16', [2, 3], random_tensor(rng, 'F16', 6)),
        ('layer.0.k', 'BF16', [3, 2], random_tensor(rng, 'BF16', 6)),
        ('layer.0.scale', 'F64', [3], random_tensor(rng, 'F64', 3)),
        ('layer.1.fp8a', 'F8_E4M3', [8], random_tensor(rng, 'F8_E4M3', 8)),
        ('layer.1.fp8b', 'F8_E5M2', [2, 4], random_tensor(rng, 'F8_E5M2', 8)),
        ('ids', 'I64', [5], random_tensor(rng, 'I64', 5)),
        ('ids32', 'I32', [3], random_tensor(rng, 'I32', 3)),
        ('u32s', 'U32', [3], random_tensor(rng, 'U32', 3)),
        ('shorts', 'I16', [4], random_tensor(rng, 'I16', 4)),
        ('ushorts', 'U16', [4], random_tensor(rng, 'U16', 4)),
        ('bytes_i8', 'I8', [6], random_tensor(rng, 'I8', 6)),
        ('bytes_u8', 'U8', [6], random_tensor(rng, 'U8', 6)),
        ('mask', 'BOOL', [2, 2], random_tensor(rng, 'BOOL', 4)),
        ('big_u64', 'U64', [2], struct.pack('<QQ', (1 << 64) - 1, 7)),
    ]
    meta = [('format', 'pt'), ('note', 'a test file')]
    blob, order = st_file(sample, meta)
    write('sample.safetensors', blob)
    lines += st_lines('sample.safetensors', blob, order, meta)
    lines.append('sha sample.safetensors %s' % hashlib.sha256(blob).hexdigest())
    lines.append('sha rewrite sample.safetensors %s' % hashlib.sha256(blob).hexdigest())
    # writer check: the cases write the same tensors with `safetensors.write` in another order and compare the bytes
    # scalars, an empty tensor, a tensor with a zero dimension, no metadata
    scal = [
        ('s', 'F32', [], struct.pack('<f', 2.5)),
        ('z', 'F32', [0, 7], b''),
        ('v', 'U8', [3], b'\x01\x02\x03'),
        ('z2', 'I64', [3, 0], b''),
    ]
    blob, order = st_file(scal, None)
    write('scalars.safetensors', blob)
    lines += st_lines('scalars.safetensors', blob, order, None)
    lines.append('sha scalars.safetensors %s' % hashlib.sha256(blob).hexdigest())
    blob, order = st_file([], None)
    write('empty.safetensors', blob)
    lines += st_lines('empty.safetensors', blob, order, None)
    lines.append('sha empty.safetensors %s' % hashlib.sha256(blob).hexdigest())
    # a file whose header has extra padding (any amount of spaces is legal) and a NaN, an infinity, and a subnormal of each narrow float
    special = [
        ('f16', 'F16', [4], struct.pack('<4H', 0x7C00, 0xFC00, 0x0001, 0x7BFF)),
        ('bf16', 'BF16', [3], struct.pack('<3H', 0x7F80, 0x0001, 0xFF7F)),
        ('e4m3', 'F8_E4M3', [4], bytes([0x7E, 0x01, 0xFE, 0x38])),
        ('e5m2', 'F8_E5M2', [4], bytes([0x7B, 0x01, 0xFC, 0x3C])),
        ('f32', 'F32', [3], struct.pack('<3I', 0x7F800000, 0x00000001, 0x80000000)),
    ]
    blob, order = st_file(special, None, pad_extra=16)
    write('special.safetensors', blob)
    lines += st_lines('special.safetensors', blob, order, None)
    lines.append('sha special.safetensors %s' % hashlib.sha256(blob).hexdigest())
    # hostile files, one text file: label, expected tag, hex
    rows = []
    for label, tag, b in bad_safetensors():
        rows.append('%s %s %s' % (label, tag, b.hex() or '-'))
        lines.append('bad st %s %s' % (label, tag))
    write('bad_safetensors.txt', ('\n'.join(rows) + '\n').encode())

    # --- GGUF
    kvs = [
        ('general.architecture', 'str', 'llama'),
        ('general.name', 'str', 'tiny test model'),
        ('llama.context_length', 'u32', 2048),
        ('llama.block_count', 'u32', 2),
        ('llama.rope.freq_base', 'f32', 10000.0),
        ('test.u8', 'u8', 200),
        ('test.i8', 'i8', -100),
        ('test.u16', 'u16', 60000),
        ('test.i16', 'i16', -30000),
        ('test.i32', 'i32', -2000000000),
        ('test.u64', 'u64', (1 << 64) - 1),
        ('test.i64', 'i64', -(1 << 62)),
        ('test.f64', 'f64', 3.141592653589793),
        ('test.flag', 'bool', True),
        ('tokenizer.ggml.tokens', 'arr', ('str', ['<unk>', '<s>', '</s>', 'the', ' of', 'éa', 'x'])),
        ('tokenizer.ggml.scores', 'arr', ('f32', [0.0, -1.5, 2.25, 3.0, 0.5])),
        ('tokenizer.ggml.token_type', 'arr', ('i32', [2, 3, 3, 1, 1])),
        ('test.nested', 'arr', ('arr', [('u8', [1, 2]), ('u8', [3])])),
    ]
    specs = [
        ('token_embd.weight', 'Q8_0', [64, 8]),
        ('blk.0.attn_q.weight', 'F16', [32, 4]),
        ('blk.0.attn_norm.weight', 'F32', [32]),
        ('blk.0.ffn_gate.weight', 'Q4_0', [64, 4]),
        ('blk.0.ffn_up.weight', 'Q4_1', [32, 4]),
        ('blk.1.q5_0', 'Q5_0', [32, 2]),
        ('blk.1.q5_1', 'Q5_1', [64, 2]),
        ('blk.1.bf16', 'BF16', [16]),
        ('blk.1.q4_k', 'Q4_K', [256, 2]),
        ('blk.1.q6_k', 'Q6_K', [256]),
        ('blk.1.f64', 'F64', [5]),
        ('blk.1.i8', 'I8', [7]),
        ('blk.1.i16', 'I16', [5]),
        ('blk.1.i32', 'I32', [5]),
        ('blk.1.i64', 'I64', [3]),
        ('output.weight', 'Q8_0', [2048]),
    ]

    def build(label, kvs, specs, version=3, alignment=32, seed=1):
        r = Rng(seed)
        tensors = []
        built = []
        for name, ty, dims in specs:
            data, vals = gguf_tensor(r, ty, dims)
            tensors.append((name, ty, dims, data))
            built.append((name, ty, dims, data, vals))
        blob, start, offs = gguf_file(kvs, tensors, version, alignment)
        write(label, blob)
        return gguf_lines(label, kvs, tensors, built, start, offs, version, alignment)
    lines += build('tiny.gguf', kvs, specs, 3, 32, 1)
    lines += build('align64.gguf', kvs[:3], specs[:4] + specs[5:6], 2, 64, 2)
    lines += build('align1.gguf', kvs[:2], specs[1:3], 3, 1, 3)
    rows = []
    for label, tag, b in bad_gguf():
        rows.append('%s %s %s' % (label, tag, b.hex() or '-'))
        lines.append('bad gguf %s %s' % (label, tag))
    write('bad_gguf.txt', ('\n'.join(rows) + '\n').encode())

    # the contents of a mapped file: length, a few reads, the hash of a copy
    blob = open(os.path.join(data_dir, 'sample.safetensors'), 'rb').read()
    lines.append('map sample.safetensors len=%d u8=%d u16=%d u32=%d i64=%d f32=%s f64=%s sha=%s' % (
        len(blob), blob[8], struct.unpack_from('<H', blob, 8)[0], struct.unpack_from('<I', blob, 8)[0], struct.unpack_from('<q', blob, 0)[0],
        h8(f32bits(struct.unpack_from('<f', blob, len(blob) - 4)[0])), h16(f64bits(struct.unpack_from('<d', blob, len(blob) - 8)[0])),
        hashlib.sha256(blob).hexdigest()))
    with open(os.path.join(out, 'expected.txt'), 'w', newline='\n') as f:
        f.write('\n'.join(lines) + '\n')
    total = sum(os.path.getsize(os.path.join(data_dir, n)) for n in os.listdir(data_dir))
    print('wrote %d files, %d bytes of data, %d expected lines' % (len(os.listdir(data_dir)), total, len(lines)))


if __name__ == '__main__':
    main()
