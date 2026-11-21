#!/usr/bin/env python3
"""Makes the fixtures of compiler/tests/ogg: short Ogg Vorbis files (made by ffmpeg's libvorbis and by its native Vorbis encoder from
signals made here) and the reference samples, decoded by libvorbis (`ffmpeg -flags2 +skip_manual -c:a libvorbis -i FILE -f f32le`: the reference decoder, which then gives the last block whole)
and rounded to 16 bits, cut to the length the last page's granule position says. Usage: `make_fixtures.py DIR` (needs ffmpeg with
libvorbis and numpy). The test compares `std.ogg`'s samples with `DIR/ref/NAME.pcm`: within 1 LSB, as libvorbis computes in single
precision and `std.ogg` in double. The files are committed; run this only to change them."""
import os, struct, subprocess, sys, wave
import numpy as np

out = sys.argv[1]
os.makedirs(out + "/ref", exist_ok=True)
os.makedirs(out + "/wav", exist_ok=True)
rng = np.random.default_rng(20261121)


def write_wav(name, rate, data):
    pcm = (np.clip(data, -1, 1) * 32767).astype("<i2")
    with wave.open(f"{out}/wav/{name}.wav", "wb") as w:
        w.setnchannels(1 if data.ndim == 1 else data.shape[1])
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(pcm.tobytes())


def sweep(rate, secs, f0, f1):
    t = np.arange(int(rate * secs)) / rate
    return np.sin(2 * np.pi * (f0 * t + (f1 - f0) * t * t / (2 * secs)))


def clicks(rate, secs, every):
    n = int(rate * secs)
    x = np.zeros(n)
    for i in range(0, n, every):
        m = min(80, n - i)
        x[i:i + m] += rng.standard_normal(m) * np.exp(-np.arange(m) / 15.0)
    return x


def tone(rate, secs, f):
    return np.sin(2 * np.pi * f * np.arange(int(rate * secs)) / rate)


def ffmpeg(*args):
    subprocess.run(["ffmpeg", "-v", "error", "-y", *args], check=True)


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


fixtures = []
# mono 22.05 kHz: a sweep with a tone and noise
x = 0.5 * sweep(22050, 0.3, 150, 3000) + 0.2 * tone(22050, 0.3, 440) + 0.02 * rng.standard_normal(int(22050 * 0.3))
write_wav("mono", 22050, x * 0.8)
fixtures.append(("mono", ["-c:a", "libvorbis", "-q:a", "3"]))
# stereo 44.1 kHz with clicks: short and long blocks, coupling
n = int(44100 * 0.3)
l = 0.5 * sweep(44100, 0.3, 300, 3000) + 0.3 * clicks(44100, 0.3, 5000)
r = 0.5 * sweep(44100, 0.3, 300, 3300) + 0.2 * tone(44100, 0.3, 1000)
c = 0.3 * tone(44100, 0.3, 220)
write_wav("stereo", 44100, np.stack([l + c, r + 0.7 * c], 1) * 0.8)
fixtures.append(("stereo", ["-c:a", "libvorbis", "-q:a", "5"]))
fixtures.append(("stereo_hi", ["-c:a", "libvorbis", "-q:a", "9"]))
fixtures.append(("stereo_nat", ["-c:a", "vorbis", "-strict", "-2"]))
# six channels
n6 = int(44100 * 0.1)
six = np.stack([0.3 * tone(44100, 0.1, f) for f in (220, 330, 440, 55, 550, 660)], 1)
write_wav("six", 44100, six)
fixtures.append(("six", ["-c:a", "libvorbis", "-q:a", "4"]))
# a loud one at 48 kHz, close to clipping
t = np.arange(int(48000 * 0.2)) / 48000
loud = np.stack([1.2 * np.sin(2 * np.pi * 523 * t) + 0.5 * np.sin(2 * np.pi * 7000 * t), 1.1 * np.sin(2 * np.pi * 659 * t) + 0.4 * rng.standard_normal(len(t))], 1)
write_wav("loud", 48000, loud * 0.9)
fixtures.append(("loud", ["-c:a", "libvorbis", "-q:a", "6"]))
# a short loop, with the tags of RPG Maker style
lp = 0.6 * tone(11025, 0.5, 330) + 0.3 * tone(11025, 0.5, 495) * np.linspace(1, 0, int(11025 * 0.5))
write_wav("loop", 11025, lp)
fixtures.append(("loop", ["-c:a", "libvorbis", "-q:a", "4", "-metadata", "LOOPSTART=1500", "-metadata", "LOOPLENGTH=3000", "-metadata", "TITLE=A loop"]))

for name, opts in fixtures:
    src = f"{out}/wav/{name.split('_')[0]}.wav"
    dst = f"{out}/{name}.ogg"
    ffmpeg("-i", src, *opts, dst)
    ffmpeg("-flags2", "+skip_manual", "-c:a", "libvorbis", "-i", dst, "-f", "f32le", f"{out}/ref/{name}.f32")
    ref = np.fromfile(f"{out}/ref/{name}.f32", "<f4").astype(np.float64)
    ch = 6 if name == "six" else (1 if name in ("mono", "loop") else 2)
    g = granule(dst)
    ref = ref[:g * ch]
    pcm = np.clip(np.floor(ref * 32768 + 0.5), -32768, 32767).astype("<i2")
    pcm.tofile(f"{out}/ref/{name}.pcm")
    os.remove(f"{out}/ref/{name}.f32")
    print(name, os.path.getsize(dst), "bytes,", g, "frames,", ch, "channels")
