# Topic: text

`Str` is immutable UTF-8. Slices `s[a..b]` count characters and panic when out of bounds; `s[i]` is the character `i` (a `Char`, `s.chars()[i]`: the text is walked, so a loop over a long text should use `for c in s`). Floats print shortest (`0.1`, `1.0`, `1e16`). When two shortest digit strings are equally close to the float, the larger prints (Rust's `{:?}`); Python's `repr` rounds such ties to even, so about 1 in 10,000 floats differs from it in the last digit.

```siqod run
let s="Hello, World"
print(s.upper())
print(s.chars().filter(_.is_upper()).len())
print("a  b c".split("").join("-"))
print("{s.len()} {s.find("World").unwrap()}")
print("x=\{1}")
print("1,2,3".split(",").ints().sum())
print("snake_case".replace("_"," ").swapcase())
```

```output
HELLO, WORLD
2
a-b-c
12 7
x={1}
6
SNAKE CASE
```

```
Str:  len() (characters; `byte_len()` is the bytes: `"h\u{e9}llo".len()` is 5, its `byte_len()` 6; `s.chars().len()` also counts characters, `find`, `s[a..b]` and `chars()` too; the offsets of `std.regex` are bytes) is_empty() contains(s) upper() lower() trim() split(sep)->List[Str] lines()->List[Str] chars()->List[Char] rev() swapcase() int() parse_int()->Opt
      int_or(d) parse_float()->Opt (`"1e999"` gives `some(inf)`; `json.parse` refuses it) float_or(d) starts_with(s) ends_with(s) replace(from,to) repeat(n) find(s)->Opt[Int] s[a..b] to_bytes()
Char: is_digit() is_alpha() is_space() is_whitespace() is_upper() is_lower() upper() lower() swapcase() digit()->Int code()->Int Char.from_code(n)->Char Char.try_from_code(n)->Opt[Char]
```

- `split("")` splits on runs of whitespace. `trim`, `upper`, `lower` act on ASCII (`"I".lower()` is `i`, `ş` and `ı` are not changed); `is_space` is ASCII, `is_whitespace` Unicode White_Space (NBSP, U+3000); all of Unicode is `unicode.upper(s)`, `unicode.upper_tr(s)`, `unicode.nfc(s)`, `unicode.graphemes(s)` (`siq topic unicode`); Turkish case is also `i18n.upper("tr", "ışık")` (`IŞIK`) and `i18n.lower("tr", "İSTANBUL")`, Unicode's default `i18n.upper("en", s)` (`siq topic i18n`); Turkish text on screen: `siq topic glyph`.
- `lines()` splits at line feeds, drops a `\r` before each (Windows files) and the empty piece after the last one (`"a\r\nb\n".lines()` is `["a", "b"]`; `"".lines()` is `[]`). `split("\n")` keeps both, and `fs.read_text` returns the file as it is, so a column, a length or a comparison counts the `\r` unless the text went through `lines()` or `replace("\r", "")`.
- `for w in text.split_iter(sep)` and `for line in text.lines_iter()` give the pieces of `split` and `lines()` one at a time, without the list (a 50 MiB text of 9 million words is 9 million small texts as a list, 690 MB, and 54 MB when each is dropped after its turn).
- Interpolation: `"total: {a+b}"`; strings inside braces need no escaping (`"{xs.join(", ")}"`; a written `\"` there is read as `"` with the warning W0011, fix: remove the backslashes); `\{` is a literal brace (also in regex counts: `"a\{2,5}"`; `{{` is not an escape). A `{` that opens an expression ends at its `}` on the same line; a count like `{2,5}` is E0006, and an empty `{}` is the two characters with the warning W0013 (E0222 in edition 2028; fix `\{`; a value goes inside the braces, nothing fills `{}`). No format specs: `{x:.2f}`, `{n:5}`, `{n:03}` are E0100 whose fix is the methods (`x.fixed(2)`, `n.to_str().pad_left(5)`, `.zfill(3)`). A `{` that no `}` closes on its line (`c == "{"`), or that starts a JSON member (`"{\"a\":1}"`), is the character, with the warning W0012 (fix `\{`).
- Escapes: `\n \r \t \0 \a \b \f \v \\ \" \' \/ \{ \}`, `\xHH` (below 128) and `\u{1F600}`. A backslash that starts no escape in a text (`"\d+"`, `"C:\path"`) stays a character with a warning (W0010, fix `\\`; E0221 in a package of edition 2028); the backslash char is `'\\'` (`'\'` is read as it with W0008). A writer that prints escapes as text (JSON, TOML) needs the backslash itself: `"\\n"` is two characters, a backslash and `n`; `"\n"` is the line feed. A text cannot span lines: a line feed inside the quotes is E0002 (fix: `\n`).
- `+` joins two `Str`; `s*n` repeats; use interpolation for numbers. A literal takes the type that is wanted: `c == "-"` with `c: Char` compares characters, `s == '-'` with `s: Str` compares texts (also `let c: Char = "x"`; not for values: `c == other_text` is E0400).
- An `Opt` or `Res` is not interpolated (E0482): `"{n.unwrap()}"`, `"{n.unwrap_or(0)}"`, or `"{n.show()}"` for `some(3)`.
- `Int` and every fixed-width integer: `n.radix(2)` (base 2 to 36), `n.bin()`, `n.hex()` (`-` and the digits of the absolute value, also for the smallest: `-8000000000000000`), `n.digits()`, `s.parse_radix(16)`; `Float` prints shortest, `n.to[Float]()` converts.
- `s.parse_int()`, `int()` and `int_or(d)` read decimal digits only; `s.parse_int_prefixed()` reads what a literal spells: a sign, then `0x`, `0o` or `0b` (lowercase) and digits, or decimal digits, with one `_` between two digits (`"-0xFF_FF"`, `"1_000"`); `none` for any other character, a `_` at either end or doubled, a bare prefix, `0X`, spaces and a value outside `Int` (`"0xFFFFFFFFFFFFFFFF"` too). `parse_radix(16)` takes digits with no prefix and no `_`.
- `std.json` writes a whole `Float` with no fraction (`2.0`) as `2` by design: JSON has one number kind, `json.parse("2")` is an `Integer` and `decode[T]` reads it into a `Float` field as `2.0`. a value above 2^53 prints as the shortest `Float` text (`1e16`).
- Layout: `s.pad_left(8)`, `s.pad_right(8)` (spaces), `pad_left_with(8,'*')`, `"7".zfill(3)` is `007`; `3.14159.fixed(2)` is `"3.14"` (exact, ties to even); `x.floor() ceil() round()` give a `Float`; `x ** 0.5`, `x.powf(y)`, `x.ln()`, `x.exp()`, `x.sqrt()`, `x.sin()` (`siq topic math`).
- Input and output: `io.read_line() -> Opt[Str]` (`none` at the end; without its line end), `io.lines() -> List[Str]` (all that is left), `io.read_all() -> Str`, `io.read_bytes() -> Bytes`; `io.write(s)` prints without a newline (`io.flush()` does nothing: output is not buffered). Needs `!io`; `freestanding` has no input. Input read ahead stays buffered, so `--check-leaks` reports a program that stops before the end of its input.
- Parts: `trim_start() trim_end()`, `s.strip_prefix("v")` and `strip_suffix` give an `Opt[Str]`.

- `@derive(Json)` is not needed: a type whose parts have a JSON form has one.

Other text modules (`siq api std.x` lists each): `std.regex` (`compile`, `find`, `replace`; a pattern is a plain string: write each backslash twice (`"\\d"`; a single `\d` is kept as it is, with the warning W0010) and a count as `\{4}`: `regex.compile("\\d\{4}")` matches `2024`, while `{4}` unescaped in the text of `regex.compile` is E0006 (as `{2,5}` is in any text), with the fix `\{`; in another text `{4}` interpolates the number 4 (W0007); there is no raw string form), `std.csv` (`parse`, `write`, `parse_lines(text)`: `(first line from 1, fields)` for each record), `std.toml` (TOML 1.0 `parse`/`write`: `siq topic toml`), `std.json` (`parse`, `print`, `pretty(v, indent)` (one member a line, `indent` spaces a level, `{}` and `[]` when empty, keys in the value's order, 0 is `print`; parses back to the same value), `encode`, `decode[T]` with `@derive(Json)`: fields of numbers, `Bool`, `Str`, `Opt`, `List`, tuples, other derived types, `Map`/`OrdMap` (objects for `Str` keys, lists of `[key, value]` pairs otherwise) and `Set` (arrays); `json.Value` is `Null`, `Boolean(b)`, `Integer(n)` (a number written without fraction or exponent that fits `Int`: exact to the last digit, 2^53+1 and the extremes of `Int` survive parse, print, `encode` and `decode`; `U64` above `Int`'s range is a `Number`), `Number(x)` (the others: fractions, exponents, integers beyond `Int`; `Number(x)` still builds, but a `match` that lists every case needs an `Integer(n)` arm and a `Number` arm no longer sees integer text; `as_float()` and `as_int()` cover both; JSON has no infinity or NaN: `parse` refuses a number past 1.8e308, `print` and `encode` write `null` for a non-finite `Number`, `try_print` and `try_encode` give `Shape(path, ..)` instead, `save_json` is `Bad`), `Text(s)`, `Items(xs)`, `Fields(members)` with `get(key)`, `at(i)`, `as_int()`, `as_float()`, `as_text()`, `as_bool()`), `std.url` (`parse` refuses control bytes, space and `\` in the authority: percent-encode them), `std.base64`, `std.date` (`parse`, `iso()`), `std.template` (`render(text, data)`; tags `[[x.y]]`, `[[for x in xs]]`, `[[if x]]`, `[[else]]`, `[[end]]`; in a run of `[` the tag opens at the last two, so `[[[x]]:0]` is a `[`, the tag and `:0]`; `[['[[']]` writes `[[`), `std.cli` (`parse(spec, args())`), `std.log` (one line per call: line breaks and other control characters of a message are written `\n`, `\r`, `\u{..}`; 8 KiB at most, the rest is counted).

```siqod
use std.json
@derive(Json,Show)
struct User{
name:Str
age:Int
}
fn roundtrip()->Res[User,json.Err]{
let text=json.encode(User{name:"ann",age:30})
json.decode[User](text)
}
```
