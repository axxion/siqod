#!/usr/bin/env python3
"""Copies the zone files `tests/tzif` reads into `../zones` (they are data, committed: no zoneinfo directory is needed to run the test).

`slim/` comes from the `tzdata` Python package (what `zic` writes by default: only the changes it has to, the rest is the
footer rule), `fat/` from a system zoneinfo directory (`--fat DIR`; every change to 2037 written out). Three files are made
from those: `v1` (a version 1 file: 32-bit times, no footer), `nofooter` (a version 2 file whose footer is empty) and
`badfooter` pieces are made by the test itself. Usage: `python make_zones.py [--fat /usr/share/zoneinfo]`.
"""
import os
import shutil
import struct
import subprocess
import sys
import tempfile

SLIM = [
    "America/New_York", "America/St_Johns", "America/Sao_Paulo", "America/Santiago", "America/Nuuk", "Europe/London", "Europe/Dublin",
    "Europe/Moscow", "Africa/Cairo", "Africa/Casablanca", "Asia/Tokyo", "Asia/Kolkata", "Asia/Kathmandu", "Asia/Tehran",
    "Australia/Sydney", "Australia/Lord_Howe", "Pacific/Auckland", "Pacific/Apia", "Antarctica/Troll", "Etc/GMT+5", "UTC",
]
FAT = ["America/New_York", "Europe/Berlin", "Europe/Dublin", "Australia/Sydney", "Australia/Lord_Howe", "Asia/Kolkata"]
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "zones")


def tzdata_dir():
    import tzdata
    return os.path.join(os.path.dirname(tzdata.__file__), "zoneinfo")


def v1_only(data):
    """The version 1 block of a file, as a file of version 0."""
    counts = struct.unpack(">6l", data[20:44])
    isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt = counts
    size = timecnt * 5 + typecnt * 6 + charcnt + leapcnt * 8 + isstdcnt + isutcnt
    return data[:4] + b"\x00" + data[5:44 + size]


def empty_footer(data):
    assert data[4:5] >= b"2"
    end = data.rfind(b"\n", 0, len(data) - 1)
    return data[:end + 1] + b"\n"


def put(rel, data):
    path = os.path.join(OUT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


RIGHT = ["UTC", "Europe/Paris", "America/New_York", "Asia/Kolkata"]


def zic_files(src):
    """`plain/` and `right/`: the same zones written by one `zic` run (`-b fat`) without and with the leap seconds (`-L leapseconds`), so that
    the test can compare the two (the right file's times count the leap seconds, the plain file's do not)."""
    for kind, extra in (("plain", []), ("right", ["-L", os.path.join(src, "leapseconds")])):
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(["zic", "-b", "fat"] + extra + ["-d", tmp, os.path.join(src, "tzdata.zi")], check=True)
            for name in RIGHT:
                with open(os.path.join(tmp, *name.split("/")), "rb") as f:
                    put(kind + "/" + name, f.read())


def main():
    fat = "/usr/share/zoneinfo"
    if "--fat" in sys.argv:
        fat = sys.argv[sys.argv.index("--fat") + 1]
    shutil.rmtree(OUT, ignore_errors=True)
    for name in SLIM:
        with open(os.path.join(tzdata_dir(), *name.split("/")), "rb") as f:
            put("slim/" + name, f.read())
    if os.path.isdir(fat):
        for name in FAT:
            with open(os.path.join(fat, *name.split("/")), "rb") as f:
                data = f.read()
            put("fat/" + name, data)
            if name == "America/New_York":
                put("synthetic/v1", v1_only(data))
        with open(os.path.join(tzdata_dir(), "America", "New_York"), "rb") as f:
            put("synthetic/nofooter", empty_footer(f.read()))
    else:
        sys.stderr.write("no system zoneinfo at %s: fat files and v1 left out\n" % fat)
    if shutil.which("zic") and os.path.exists(os.path.join(fat, "leapseconds")) and os.path.exists(os.path.join(fat, "tzdata.zi")):
        zic_files(fat)
    else:
        sys.stderr.write("no zic, leapseconds or tzdata.zi in %s: plain/ and right/ left out
" % fat)
    print("wrote", sum(len(fs) for _, _, fs in os.walk(OUT)), "files")


if __name__ == "__main__":
    main()
