#!/usr/bin/env python3
"""Checks `std.ogg` against two independent decoders: for each fixture of compiler/tests/ogg/data the samples `std.ogg` gives (written by
tools/dump.sq, run by the `siq` named in the argument) are compared with libvorbis (`ffmpeg -c:a libvorbis`, the reference decoder) and with
ffmpeg's own Vorbis decoder (`-c:a vorbis`), both in 32-bit float (libvorbis whole, the other one without its last block) and rounded here to 16 bits the way `std.ogg` rounds: no sample differs
by more than 1 (the two decoders and `std.ogg` differ in how they round: float against double), the length is the granule position of the
last page, and the CRC-32 in `expected.txt` is the CRC-32 of the file written. Usage: `check_ogg.py PATH/TO/siq`."""
import os, re, struct, subprocess, sys, tempfile, zlib
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
data = os.path.join(here, "..", "data")
siq = sys.argv[1]
expected = open(os.path.join(here, "..", "expected.txt")).read()
tmp = tempfile.mkdtemp()


def granule(path):
    d = open(path, "rb").read()
    at, g = 0, 0
    while at < len(d):
        n = d[at + 26]
        total = sum(d[at + 27:at + 27 + n])
        v = struct.unpack("<q", d[at + 6:at + 14])[0]
        if v >= 0:
            g = v
        at += 27 + n + total
    return g


def ref(path, dec):
    out = os.path.join(tmp, "ref.f32")
    # libvorbis with `+skip_manual` gives the last block whole; ffmpeg's own decoder stops a block early, so only the length it gives is compared.
    flags = ["-flags2", "+skip_manual"] if dec == "libvorbis" else []
    subprocess.run(["ffmpeg", "-v", "error", "-y", *flags, "-c:a", dec, "-i", path, "-f", "f32le", out], check=True)
    return np.fromfile(out, "<f4").astype(np.float64)


bad = 0
for name in ["mono", "stereo", "stereo_hi", "stereo_nat", "six", "loud", "loop"]:
    f = os.path.join(data, name + ".ogg")
    pcm = os.path.join(tmp, name + ".pcm")
    r = subprocess.run([siq, "run", os.path.join(here, "dump.sq"), "--", f, pcm], capture_output=True, text=True, cwd=here)
    ch, rate, n = map(int, r.stdout.split())
    mine = np.fromfile(pcm, "<i2").astype(np.int64)
    assert len(mine) == n and n == granule(f) * ch, (name, "length", n, granule(f) * ch)
    m = re.search(rf"^{name} \d+ch \d+Hz \d+ frames crc (\d+) ", expected, re.M)
    assert m and int(m.group(1)) == zlib.crc32(mine.astype("<i2").tobytes()), (name, "crc")
    # ffmpeg's own decoder gives more than two channels in the order of a WAV file, not of Vorbis: only libvorbis is compared for `six`.
    for dec in (("libvorbis",) if name == "six" else ("libvorbis", "vorbis")):
        x = ref(f, dec)
        k = min(len(x), n)
        xi = np.clip(np.floor(x[:k] * 32768 + 0.5), -32768, 32767).astype(np.int64)
        d = np.abs(mine[:k] - xi)
        print(f"{name:11s} {dec:10s} samples {k}/{n} max diff {d.max()} differing {int((d > 0).sum())}")
        if d.max() > 1:
            bad += 1
sys.exit(1 if bad else 0)
