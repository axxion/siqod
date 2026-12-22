# Topic: tz

`std.tz`: time zones (`use std.tz`; `std.date` has UTC only). An instant has one offset from UTC in a zone; a wall-clock reading has one instant, two (the clocks went back) or none (they went forward). `tz` keeps the rules in a table in the library (IANA names, daylight saving time as the IANA database writes it), reads no file and no clock, and gives the same answers on the interpreter, every native target and `wasm`. Instants are Unix seconds (`offset_at`, `abbrev_at`, `is_dst_at`, `date_at`: `z.date_at(ms / 1000)`), except `z.at(millis)` and `Stamp.millis`; offsets are seconds east of UTC.

```siqod run
use std.tz

fn main() {
    let ny = tz.zone("America/New_York").unwrap()
    print(ny.offset_at(1710053999))
    print(ny.offset_at(1710054000))
    print(ny.abbrev_at(1710054000))
    print(ny.at(1710054000000).iso())
    for t in ny.transitions(date.of(2024, 1, 1).unix(), date.of(2025, 1, 1).unix()) {
        print("{t.at} {t.before} -> {t.offset} {t.abbrev}")
    }
    let gap = date.parse("2024-03-10T02:30:00").unwrap()
    print(ny.lookup(gap))
    print(ny.resolve(gap, tz.Policy.Earlier).unwrap().iso())
    print(ny.resolve(gap, tz.Policy.Later).unwrap().iso())
    print(ny.resolve(gap, tz.Policy.Strict).is_err())
    let twice = date.parse("2024-11-03T01:30:00").unwrap()
    print(ny.resolve(twice, tz.Policy.Earlier).unwrap().iso())
    print(ny.resolve(twice, tz.Policy.Later).unwrap().iso())
    print(ny.resolve(twice, tz.Policy.Strict).is_err())
    let noon = ny.resolve(date.parse("2024-03-09T12:00:00").unwrap(), tz.Policy.Strict).unwrap()
    let next = ny.plus_days(noon, 1, tz.Policy.Strict).unwrap()
    print("{next.iso()} {(next.millis - noon.millis) / 3600000} hours later")
    let s = tz.parse("2024-03-10T07:30:00.5Z").unwrap()
    print(s.with_offset(19800).iso())
    print(tz.zone("Asia/Kathmandu").unwrap().at(s.millis).iso())
    print(tz.zone("+05:30").unwrap().at(s.millis).iso())
    print(tz.zone("Mars/Base").is_err())
}
```

```output
-18000
-14400
EDT
2024-03-10T03:00:00-04:00
1710054000 -18000 -> -14400 EDT
1730613600 -14400 -> -18000 EST
Gap(1710052200, 1710055800)
2024-03-10T01:30:00-05:00
2024-03-10T03:30:00-04:00
true
2024-11-03T01:30:00-04:00
2024-11-03T01:30:00-05:00
true
2024-03-10T12:00:00-04:00 23 hours later
2024-03-10T13:00:00.500+05:30
2024-03-10T13:15:00.500+05:45
2024-03-10T13:00:00.500+05:30
true
```

## Zones

```
tz.zone(name) -> Res[Zone, Str]   an IANA name (tz.names(), 171), an old name (tz.aliases(): US/Eastern, Asia/Calcutta), UTC, Z, GMT,
                                  Etc/UTC, Etc/GMT+5 (five hours WEST, the database's way), or an offset: "+05:30", "-0300"
tz.utc()   tz.fixed(offset_secs) -> Zone   one offset for ever (|offset| < 24 h)       tz.names()  tz.aliases()
z.name()  z.is_fixed()  z.exact_since() -> Int   the instant from which the table is right (a Jan 1; see below)
z.offset_at(t)  z.abbrev_at(t)  z.is_dst_at(t)  z.date_at(t) -> date.Date   (the wall clock)    z.at(millis) -> Stamp
z.transitions(from, to) -> List[Transition]   changes in (from, to]; Transition{at, before, offset, abbrev, dst}
z.next_transition(t)  z.prev_transition(t) -> Opt[Transition]   within four years
tz.offset_text(secs) "+05:30"      tz.parse_offset(text) -> Res[Int, Str]   Z, +05:30, -0300, +05
```

## A wall-clock reading

```
z.lookup(date.Date) -> Local     One(t)  Twice(first, second)  Gap(earlier, later)     (z.lookup_secs(local_secs))
The payloads are Unix seconds (`Int`), not `Stamp`s: `z.at(t * 1000)` makes one.
z.resolve(date.Date, policy) -> Res[Stamp, Str]     Policy: Earlier | Later | Strict
```

Twice: `Earlier` is the first instant, `Later` the second. A gap has no instant: the reading is tried with the offset before the change and with the one after it, which are two instants; `Earlier` takes the earlier (02:30 in the gap 02:00 to 03:00 shows 01:30), `Later` the later (03:30, the usual way forward). `Strict` is an `Err` that says which.

`z.plus_days(stamp, n, policy)` and `z.plus_months(stamp, n, policy)` add to the wall clock and resolve the result, so a day across a change is 23 or 25 hours. The `date.Date` of a reading has no zone; it is the wall clock itself.

## RFC 3339

```
Stamp{millis, offset}   s.iso() "2024-03-10T03:30:00-04:00" (".mmm" when not 0, "Z" for offset 0)   s.local() s.utc() -> date.Date   s.unix()  s.with_offset(o)
tz.parse(text) -> Res[Stamp, Str]   date, T or t or a space, hh:mm:ss, optional fraction (kept to milliseconds), Z or +hh:mm; a leap second :60 reads as :59
z.parse(text, policy) -> Res[Stamp, Str]   with an offset or Z it is that instant, without one the reading is resolved in z
```

## What is in the table

171 zones and 22 old names. Each zone line says the year from which the table matches the IANA database (`exact_since`, 1967 for the United States, 1977 to 1997 for Europe, 1970 for zones that never changed and for those added for Windows and the decree zones, later for others); before it the first era's rules are used as they are, and the answers can be wrong (local mean time is not there). To the end of 2037 the instants of every change, the offsets, the abbreviations (`EST`, `CEST`, `+03`) and the daylight saving flag are the same as Python's `zoneinfo` gives (`compiler/tests/tz` compares every change of every zone, 300 random instants and 136 readings). Zones whose rules follow a calendar or a decree (Brazil, Chile, Morocco, Iran, Paraguay, Greenland, Lebanon, Syria, Jordan, Cuba, Fiji) are in it as the database of 2026f lists their years: a later decree is not. Not there: the other IANA zones, the history before 1967 and local mean time.

Rules that are announced later are not here until the library is updated; read the database instead (next section). For a time that must not depend on a table, store the instant and the offset (`Stamp`), not the zone alone.

## TZif files (the system's database)

```
tz.from_tzif(name, bytes) -> Res[Zone, Str]     a TZif file (RFC 8536, versions 1 to 4)
tz.load(name, path) -> Res[Zone, Str] !fs        read one file          tz.system(name)  the first of tz.system_dirs() that has it
tz.load_dir(dirs, name) -> Res[Zone, Str] !fs    /usr/share/zoneinfo, /usr/lib/zoneinfo, /usr/share/lib/zoneinfo, /etc/zoneinfo
```

The zone has every method above, answering from the file: the kind of time of the last change at or before the instant, the kind before the first change (the first one that is not daylight saving time, as Python's `zoneinfo` does), and after the last change the POSIX rule of the footer (`EST5EDT,M3.2.0,M11.1.0`, also `<+03>-3`, `/-2` and `/24` times, `Jn` and `n` days). Both "slim" files (`zic` default: the footer holds the future) and "fat" files (every change to 2037) are read; `is_dst_at` is the file's flag (so Dublin's winter is daylight saving time, as the database writes it, where the built-in table has the summer). A file that is cut short, has times out of order, an index or count out of range, or a footer it cannot read is an `Err`, never a trap. `tz.system` is an `Err` where the machine has no database (Windows) and for a name with `..`, `\` or a leading `/`; `exact_since()` of a file zone is year 1. After the year 90,000 the footer rule is read as of that year. `tz.zones_in(dirs) -> List[Str] !fs` lists the zones of databases (files that begin with `TZif`; not `posix/`, `right/`, `localtime`, names with a dot), `tz.db_version(dirs) -> Opt[Str] !fs` is `2026f` (`tzdata.zi` or `+VERSION`). A "right" file counts leap seconds in its times: they are read as Unix time (`z.leaps() -> List[Leap{at, total}]` lists them; `zic` writes no footer in such a file). Left: history before 1967.

## The local zone

```
tz.local() -> Res[Zone, Str] !env !fs      the zone the machine is set to
tz.local_with(tz_var, localtime, timezone_file, dirs)   the same with the places named (tests)
tz.windows_zone("Turkey Standard Time") -> Opt[Str]  "Europe/Istanbul"     tz.windows_names()   (143 names, CLDR `windowsZones`)
tz.from_posix(name, "EST5EDT,M3.2.0,M11.1.0") -> Res[Zone, Str]   a zone from a POSIX TZ rule (no history)
tz.zone_name_of_path("/usr/share/zoneinfo/Europe/Paris") -> Opt[Str]   "Europe/Paris"
```

Linux and macOS: `TZ` first (empty is UTC; `:` is dropped; a name from the databases or the table, a path to a TZif file, or a POSIX rule; one that names nothing is an `Err`), then `/etc/localtime` (a TZif file, named by its link's target in a native program, else by `/etc/timezone`, else `Local`), then `/etc/timezone`, else UTC (as the C library). Windows: `GetDynamicTimeZoneInformation` (the value of `TimeZoneKeyName` in the registry) is mapped to an IANA name, read from a database or the table, else built from the rule Windows reports (this year's, not the past's); `TZ` counts only if it names a zone. The interpreter on Windows is an `Err` (the call needs a native program). The Windows table was made from the machine's ICU (`tests/tz/tools/gen_windows_zones.py`).
