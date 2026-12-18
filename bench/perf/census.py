"""The allocator census (9.732): per size class of the native allocator, the blocks allocated, the bytes asked for, the most blocks live at once, and what
the powers of two cost in padding, for programs built with `SIQ_ALLOC_CENSUS=1 siq build --target linux` (x86-64 Linux, one thread).

    python3 census.py [--md] [--per-class] [--name NAME] [--stdin FILE] EXE [args...]

The program runs once; when `main` returns it writes the table to standard error (the last 464 bytes after the word `SIQ1`: 14 classes of four 64-bit
words: blocks allocated, bytes asked for, blocks live, most blocks live; class 13 is the large blocks, each its own mapping). The peak resident set is the
child's `VmHWM` (read from `/proc` every 2 ms: `ru_maxrss` of a child includes what the parent held at the fork, 11 MiB for Python, so it is no use for a small program).
Nothing is downloaded and no file is written.

Definitions. A block of class c is `16 << c` bytes with a 16-byte header, so a payload of up to `(16 << c) - 16` bytes fits. For a class, `padding` is the block
bytes that are neither header nor asked for. For the heap at its peak the blocks live at the peak of each class are taken to be as padded as the class's
average over the run (the table has no live byte counts; the peaks of different classes need not be at the same moment, so the sums are an upper bound of the
small heap). `padding share` is padding over the block bytes of the small classes, `overhead share` adds the 16-byte headers, `padding of RSS` is the padding
over the peak resident set: the share of the process a finer table of classes could give back.
"""
import subprocess
import sys
import tempfile
import time

MAGIC = b"SIQ1\0\0\0\0"
CLASSES = 14


def decode(err):
    at = err.rfind(MAGIC)
    if at < 0 or len(err) - at < 16 + CLASSES * 32:
        return None
    import struct
    words = struct.unpack_from("<" + "q" * (CLASSES * 4), err, at + 16)
    return [words[i * 4:i * 4 + 4] for i in range(CLASSES)]


def summarize(rows):
    total_allocs = sum(r[0] for r in rows)
    small_allocs = sum(r[0] for r in rows[:13])
    peak_blocks = 0
    peak_bytes = 0.0
    pad_bytes = 0.0
    hdr_bytes = 0.0
    per = []
    for c, (n, asked, live, peak) in enumerate(rows):
        size = 16 << c
        if c == 13:
            # a large block is its own mapping: one header, rounded to 16 KiB; not part of the size-class question
            per.append((c, n, asked, peak, 0, 0.0, 0.0))
            continue
        if n == 0:
            per.append((c, 0, 0, peak, size, 0.0, 0.0))
            continue
        avg_asked = asked / n
        pad = size - 16 - avg_asked
        per.append((c, n, asked, peak, size, pad / size, (size - avg_asked) / size))
        peak_blocks += peak
        peak_bytes += peak * size
        pad_bytes += peak * pad
        hdr_bytes += peak * 16
    return {
        "pad_bytes": pad_bytes, "allocs": total_allocs, "small_allocs": small_allocs, "peak_blocks": peak_blocks, "peak_small_bytes": peak_bytes,
        "padding": (pad_bytes / peak_bytes) if peak_bytes else 0.0, "overhead": ((pad_bytes + hdr_bytes) / peak_bytes) if peak_bytes else 0.0,
        "le64": (sum(r[0] for r in rows[:3]) / small_allocs) if small_allocs else 0.0,
        "large_peak": rows[13][3], "per": per,
    }


def run(args, stdin):
    """Runs the program; its standard error, its status and the largest `VmHWM` seen (MiB)."""
    err = tempfile.TemporaryFile()
    p = subprocess.Popen(args, stdin=stdin, stdout=subprocess.DEVNULL, stderr=err)
    hwm = 0
    while p.poll() is None:
        try:
            with open("/proc/%d/status" % p.pid) as f:
                for line in f:
                    if line.startswith("VmHWM:"):
                        hwm = max(hwm, int(line.split()[1]))
        except OSError:
            pass
        time.sleep(0.002)
    err.seek(0)
    return err.read(), p.returncode, hwm / 1024.0


def main():
    args = sys.argv[1:]
    md = False
    per_class = False
    stdin = None
    name = None
    while args and args[0].startswith("--"):
        if args[0] == "--md":
            md = True
        elif args[0] == "--per-class":
            per_class = True
        elif args[0] == "--name":
            name = args[1]
            args = args[1:]
        elif args[0] == "--stdin":
            stdin = open(args[1], "rb")
            args = args[1:]
        args = args[1:]
    if not args:
        print(__doc__)
        return 2
    err, status, rss = run(args, stdin)
    rows = decode(err)
    if rows is None:
        print("no census in the output of %s (status %s): built without SIQ_ALLOC_CENSUS=1, or main did not return" % (args[0], status))
        return 1
    s = summarize(rows)
    name = name or args[0].rsplit("/", 1)[-1]
    if per_class:
        print("%-5s %12s %14s %10s %8s %8s" % ("class", "blocks", "asked bytes", "peak live", "padding", "overhead"))
        for c, n, asked, peak, size, pad, ov in s["per"]:
            label = ("%d B" % size) if c < 13 else "large"
            print("%-5s %12d %14d %10d %7.1f%% %7.1f%%" % (label, n, asked, peak, pad * 100, ov * 100))
    if md:
        print("| %s | %d | %.0f%% | %.1f | %.1f | %.1f%% | %.1f%% | %.1f%% |" % (name, s["allocs"], s["le64"] * 100, s["peak_small_bytes"] / 1048576.0, rss, s["padding"] * 100, s["overhead"] * 100, s["pad_bytes"] / 1048576.0 / rss * 100 if rss else 0.0))
    else:
        print("%s: %d blocks, %.0f%% of the small ones of 64 B or less, peak small heap %.1f MiB, peak RSS %.1f MiB, padding %.1f%%, with headers %.1f%%, padding of RSS %.1f%%, large blocks live at most %d"
              % (name, s["allocs"], s["le64"] * 100, s["peak_small_bytes"] / 1048576.0, rss, s["padding"] * 100, s["overhead"] * 100, s["pad_bytes"] / 1048576.0 / rss * 100 if rss else 0.0, s["large_peak"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
