# Topic: text

`Str` is immutable UTF-8. Slices `s[a..b]` count characters and panic when out of bounds. Floats print shortest (`0.1`, `1.0`, `1e16`).

```siqod run
let s="Hello, World"
print(s.upper())
print(s.chars().filter(_.is_upper()).len())
print("a  b c".split("").join("-"))
print("{s.len()} {s.find("World")}")
print("x=\{1}")
print("1,2,3".split(",").ints().sum())
print("snake_case".replace("_"," ").swapcase())
```

```output
HELLO, WORLD
2
a-b-c
12 some(7)
x={1}
6
SNAKE CASE
```

```
Str:  len() is_empty() contains(s) upper() lower() trim() split(sep)->List[Str] chars()->List[Char] rev() swapcase() int() parse_int()->Opt
      int_or(d) parse_float()->Opt float_or(d) starts_with(s) ends_with(s) replace(from,to) repeat(n) find(s)->Opt[Int] s[a..b] to_bytes()
Char: is_digit() is_alpha() is_space() is_upper() is_lower() upper() lower() swapcase() digit()->Int code()->Int Char.from_code(n)->Opt[Char]
```

- `split("")` splits on runs of whitespace. `trim`, `upper`, `lower` act on ASCII.
- Interpolation: `"total: {a+b}"`; strings inside braces need no escaping (`"{xs.join(", ")}"`); `\{` is a literal brace (also in regex counts: `"a\{2,5}"`).
- `+` joins two `Str`; `s*n` repeats; use interpolation for numbers.
- `Int`: `n.radix(2)`, `n.bin()`, `n.hex()`, `n.digits()`; `Float` prints shortest, `n.to[Float]()` converts.

Other text modules (`siq api std.x` lists each): `std.regex` (`compile`, `find`, `replace`), `std.csv`, `std.json` (`parse`, `print`, `encode`, `decode[T]` with `@derive(Json)`; `json.Value` is `Null`, `Boolean(b)`, `Number(x)`, `Text(s)`, `Items(xs)`, `Fields(members)` with `get(key)`, `at(i)`, `as_int()`, `as_float()`, `as_text()`, `as_bool()`), `std.url`, `std.base64`, `std.date` (`parse`, `iso()`), `std.template` (`render(text, data)`; tags `[[x.y]]`, `[[for x in xs]]`, `[[if x]]`, `[[else]]`, `[[end]]`), `std.cli` (`parse(spec, args())`), `std.log`.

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
