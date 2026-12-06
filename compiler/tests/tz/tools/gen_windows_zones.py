#!/usr/bin/env python3
"""The table `windows_table()` of `compiler/std/tz.sq`: the IANA name of each Windows zone name (6.6b3).

Made on a Windows machine from what it has, nothing downloaded: the zone names are the keys under
`HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Time Zones`, the IANA name of each is what the system's ICU (`icu.dll`,
`ucal_getTimeZoneIDForWindowsID`, the CLDR table `windowsZones.xml`, territory `001`) answers. A name the ICU of the machine
does not know yet (new zones of Windows 11) is taken from the `tzlocal` package's copy of the same CLDR table when it has
it, else it is left out.

    python gen_windows_zones.py            print the lines of the table, `Windows name|IANA name`
    python gen_windows_zones.py --check    compare them with the table in tz.sq (status 1 when they differ)

`Kamchatka Standard Time` (a name older Windows versions have) is written here by hand: neither source has it. `Mid-Atlantic
Standard Time` (UTC-02, gone from CLDR) is left out: `tz.local()` reads such a zone from the rule Windows reports.
"""
import ctypes
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def registry_names():
    import winreg

    names = []
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones") as k:
        i = 0
        while True:
            try:
                names.append(winreg.EnumKey(k, i))
            except OSError:
                break
            i += 1
    return sorted(names)


def icu_zone(name):
    icu = ctypes.WinDLL("icu.dll")
    fn = icu.ucal_getTimeZoneIDForWindowsID
    fn.argtypes = [ctypes.c_wchar_p, ctypes.c_int32, ctypes.c_char_p, ctypes.c_wchar_p, ctypes.c_int32, ctypes.POINTER(ctypes.c_int32)]
    fn.restype = ctypes.c_int32
    buf = ctypes.create_unicode_buffer(128)
    status = ctypes.c_int32(0)
    n = fn(name, -1, None, buf, 128, ctypes.byref(status))
    return buf.value if status.value <= 0 and n > 0 else ""


# Names the machine has that neither the ICU nor `tzlocal` knows.
MANUAL = {"Kamchatka Standard Time": "Asia/Kamchatka"}


def table():
    try:
        import tzlocal.windows_tz as w

        fallback = w.win_tz
    except ImportError:
        fallback = {}
    out = []
    for name in registry_names():
        iana = icu_zone(name) or fallback.get(name, "") or MANUAL.get(name, "")
        if iana:
            out.append((name, iana))
        else:
            sys.stderr.write("no IANA name for %r\n" % name)
    return out


def main():
    rows = table()
    lines = ["%s|%s" % r for r in rows]
    if "--check" in sys.argv:
        src = open(os.path.join(HERE, "..", "..", "..", "std", "tz.sq"), encoding="utf-8").read()
        have = re.findall(r'^"([^"|\n]+\|[^"|\n]+)",?$', src.split("fn windows_table()")[1].split("\n]\n")[0], re.M)
        same = have == lines
        sys.stderr.write("%d rows here, %d in tz.sq: %s\n" % (len(lines), len(have), "equal" if same else "DIFFERENT"))
        sys.exit(0 if same else 1)
    print("\n".join(lines))


if __name__ == "__main__":
    main()
