# Topic: toml

`std.toml`: TOML 1.0 and 1.1, read and written (`use std.toml`). `toml.parse(text)` (1.0) gives the root table as a `toml.Value` or an `Err` with the line and column; `toml.write(value)` gives text that reads back as the same value. Pure Siqod, the same answers on the interpreter, every native target and `wasm`. Any text, any size, any nesting is answered: a mistake is an `Err`, never a trap.

```siqod run
use std.toml

fn main() {
    let text = "title = \"demo\"\nports = [8000, 8001]\nwhen = 2024-03-10T03:00:00-04:00\n\n[owner]\nname = \"Ann\"\nborn = 1990-05-17\n\n[[server]]\nhost = \"a\"\n\n[[server]]\nhost = \"b\"\ntags = \{ zone = \"eu\", weight = 2.5 }\n"
    match toml.parse(text) {
        ok(doc) => {
            print(doc.get("title").unwrap())
            print(doc.get("ports").unwrap().at(1).unwrap().as_int().unwrap())
            print(doc.get("owner").unwrap().get("born").unwrap().kind())
            print(doc.get("when").unwrap())
            let second = doc.get("server").unwrap().at(1).unwrap()
            print(second.get("tags").unwrap().get("weight").unwrap().as_float().unwrap())
            print(toml.write(doc).unwrap())
        }
        err(e) => print(e.text())
    }
    print(toml.parse("a = 1\nb = [1, 2\nc = 3").unwrap_err().text())
    print(toml.parse("[a]\nx = 1\n[a]\n").unwrap_err())
}
```

```output
Text("demo")
8001
local date
Stamp(2024-03-10T03:00:00-04:00)
2.5
title = "demo"
ports = [8000, 8001]
when = 2024-03-10T03:00:00-04:00

[owner]
name = "Ann"
born = 1990-05-17

[[server]]
host = "a"

[[server]]
host = "b"

[server.tags]
zone = "eu"
weight = 2.5

line 3, column 1: expected `,` or `]` in the array
toml.Err { line: 3, col: 3, message: "the table `a` is defined twice" }
```

In a Siqod string a `{` starts an interpolation: TOML text with an inline table or a `{` in a string is written `\{` (as above), or read from a file.

## Values

```
toml.Value:  Text(Str)  Integer(Int)  Big(bigint.Big)  Number(Float)  Boolean(Bool)
             Stamp(tz.Stamp)  DateTime(date.Date)  StampNs(tz.Stamp, Int)  DateTimeNs(date.Date, Int)  Day(date.Date)  Clock(toml.Time)
             Items(List[Value])  Table(List[(Str, Value)])         (Eq; Show prints Table({"a": Integer(1)}))
toml.Time{hour, minute, second, nano}
v.get(key) -> Opt[Value]   v.at(i) -> Opt[Value]   v.as_text() as_int() as_float() (an Integer too) as_big() (an Integer too) as_bool() as_items() as_table()
v.nanos() -> Opt[Int]   the fraction of the second of a date-time or time, 0 to 999999999
v.kind() -> Str    "string" "integer" "float" "boolean" "offset date-time" "local date-time" "local date" "local time" "array" "table"
toml.parse(text) -> Res[Value, toml.Err]       toml.parse_with(text, toml.Edition.V10 | V11)       toml.Err{line, col, message}   e.text() "line 3, column 1: message"
toml.write(v) -> Res[Str, Str]                  v must be a Table
```

- `toml.decode[T](text) -> Res[T, toml.DecodeError]` reads a document into a struct with `@derive(Json)`: a table is a struct, an array of tables a `List`, a missing key is an error unless the field is an `Opt`, an unnamed key is ignored, a date or time is its text. `Toml(e)` is a syntax error, `Wrong(path, what)` a shape error with the path: `columns.1.ty: expected a value (the field is missing)`, `columns.0.ty: expected a string` (`e.text()`). `toml.decode_value[T](v)` reads a `Value`.
- A table keeps its keys in the order written (dotted keys and headers in the order they first appear). A table of a header that is only a step on the way (`[a.b.c]` makes `a` and `a.b`) is placed where it first appears.
- An integer that fits 64 bits is an `Integer`, a bigger one (`0x`, `0o`, `0b` too) a `Big`, up to 2^14284 (about 4300 digits, as Python's `int`), beyond it an `Err`; `write` makes a `Big` decimal text, which reads back as the same `Big`; floats keep `inf`, `nan` (`NaN` when shown) and `-0.0`; `1e400` is `inf`.
- Dates map onto the library: an offset date-time is a `tz.Stamp` (the instant and its offset, `s.iso()`, `s.utc()`; `Z`, `z`, `+00:00` read the same), a local date-time a `date.Date`, a local date a `date.Date` at 00:00:00, a local time a `toml.Time`. `date.Date` and `tz.Stamp` hold milliseconds: digits below the millisecond make a `StampNs(stamp, sub)` or `DateTimeNs(date, sub)`, `sub` 1 to 999999 nanoseconds, never 0 (a fraction to the millisecond is a `Stamp` or `DateTime`; `nanos()` gives the whole fraction, `toml.Time` keeps nine digits); digits beyond the ninth are dropped. A leap second `:60` is read as `:59` (a `toml.Time` keeps 60). The year is 0000 to 9999.
- CRLF line ends are read as LF (also inside multi-line strings); a lone CR is an `Err`. A byte order mark is an `Err` (as in Python's `tomllib`).

## What is accepted, what is refused

TOML 1.0 as written: bare and quoted keys, dotted keys with spaces around the dots, basic and literal strings in one line and in three-quote form (the first line feed dropped, a `\` at the end of a line dropping the white space after it, up to two quotes before the closing three), the escapes `\b \t \n \f \r \" \\ \uXXXX \UXXXXXXXX` (a surrogate or a value above U+10FFFF is an `Err`; `\e` and `\x41` are TOML 1.1, below), underscores between digits, arrays of any mix with comments and a trailing comma, inline tables on one line without a trailing comma, `[table]` and `[[array of tables]]` headers. The rules of tables are the specification's:

- a key twice in a table, a table declared twice, a table declared by a dotted key and again by a header (`a.b = 1` then `[a]`, or `[fruit] apple.color = 1` then `[fruit.apple]`), an inline table or a static array added to, a header or key through a value that is not a table, `[[a]]` after `[a]` or after `a = [..]`: all an `Err`;
- a header may come after the tables below it (`[a.b.c]` then `[a]`), a dotted key may add to a table a header made only on the way, and a header may add sub-tables to a table made by dotted keys (`[a.b.d]` after `a.b.c = 1`).
- Control characters (U+0000 to U+001F except tab, and U+007F) are refused in strings and comments. Nesting deeper than 200 (arrays, inline tables, and tables reached by long headers or dotted keys) is an `Err`: `a = [[[[...` of any depth, a megabyte of `[` or a million keys cannot exhaust the stack.
- An `Err` has the line and the column (in characters) of the place the mistake was seen: the character that does not fit, the end of the header or the start of the key that repeats. The text of the message may change; the position is what tools should use.

## TOML 1.1

`toml.parse` reads 1.0 and stays so. `toml.parse_with(text, toml.Edition.V11)` reads what 1.1 added and all of 1.0: the escapes `\xHH` (U+00HH, two hex digits) and `\e` (U+001B) in basic strings and quoted keys; a time or date-time without seconds (`07:32`, `1979-05-27 07:32Z`, read as `:00`; a fraction needs seconds); inline tables over several lines, with comments between the parts and a trailing comma (`{ a = 1,\n # c\n b = 2, }`; a key stays on one line with its `=` and value, `{,}` and `,,` are errors). In `V10` each of them is an `Err`. `toml.write` writes 1.0 text, which both read.

## Writing

`toml.write` puts the scalars of a table first, then its sub-tables as `[a.b]` headers and arrays whose elements are all tables as `[[a.b]]`; every other array and table nested in an array is written inline (`[1, {x = 1}]`). Keys are bare when they can be (`A-Za-z0-9_-`), else a basic string; strings are basic strings with `\"`, `\\`, `\n`, `\t`, `\r`, `\b`, `\f` and `\u00XX` for other control characters, the rest raw UTF-8. Floats are the shortest text that reads back (`1e21`, `100.0`, `inf`, `-inf`, `nan`), an offset date-time keeps its offset (`Z` for 0), a local time prints the fraction without trailing zeros. Writing and reading again gives the same text and an equal value: `==` of two tables ignores the order of keys (scalars move before sub-tables), and `nan` equals `nan`. An `Err` says what TOML cannot hold: a root that is not a `Table`, a key twice in a table, a date or time out of range (month 13, year 10000, an offset of a day or more).

## Checked

`compiler/tests/toml`: 2,954 documents (the examples of the specification, one document per rule and per kind of mistake, 700 random valid documents, 2,200 mutations of them, hostile shapes) read by `std.toml` and by Python's `tomllib` agree on which are valid and on every value; what `toml.write` makes is read back by `tomllib` as the same value. Differences from `tomllib`, on purpose: an integer beyond 2^14284 is refused, a fraction is kept to nine digits (`tomllib` to six), a leap second is read (`tomllib` refuses it), the year 0000 is read, nesting beyond 200 is refused. With `V11`, `cases.json` and 424 documents of 1.1 (`cases11.json`) agree with a `tomllib` of Python 3.15 or later (it reads 1.1; on an older one that part is skipped). The fuzz block `toml` of `examples/fuzz/parsers.sq` found no crash.
