# Topic: cbor

`std.cbor`: CBOR (RFC 8949), the compact binary form of the JSON data model with byte strings, tags and the full 64-bit integers (`use std.cbor`). A `cbor.Value` is `Null`, `Undefined`, `Boolean(b)`, `Integer(n)`, `Wide(negative, n)` (the integers `Int` cannot hold: 2^63 to 2^64 - 1 and the same below zero; `n` is the 64-bit argument as the bits of an `Int`), `Number(x)`, `Blob(bytes)`, `Text(s)`, `Items(list)`, `Pairs(list of (key, value))` (keys can be any item), `Tagged(tag, item)` and `Simple(n)`.

```siqod run
use std.cbor

fn main() {
    let doc = cbor.Value.Pairs([
        (cbor.Value.Text("b"), cbor.Value.Items([cbor.Value.Integer(2), cbor.Value.Number(1.5)])),
        (cbor.Value.Text("a"), cbor.Value.Integer(-500)),
    ])
    let bytes = cbor.encode(doc).unwrap()
    print(bytes.hex())
    print(cbor.diagnostic(cbor.decode(bytes).unwrap()))
    print(cbor.decode(Bytes.of([0x83, 1, 2])).show())
}
```

```output
a261613901f361628202f93e00
{"a": -500, "b": [2, 1.5]}
err(Truncated)
```

```
cbor.encode(v)->Res[Bytes, cbor.Err]          the deterministic encoding (RFC 8949 4.2.1)
cbor.decode(data)->Res[cbor.Value, cbor.Err]  any well-formed item, nothing after it
cbor.decode_strict(data)                      only what encode writes: encode(decode_strict(b)) == b
cbor.decode_at(data, at)->Res[(Value, Int), Err]   one item of a sequence and the offset after it
cbor.from_json(json.Value)->Value   cbor.to_json(v)->Res[json.Value, Err]   cbor.diagnostic(v)->Str   cbor.MAX_DEPTH (256)
Err: Truncated  Bad(offset, why)  Trailing(n)  TooDeep(offset)  Unfit(why)
```

## What `encode` writes

The shortest head for every integer, tag and length; definite lengths only; the shortest of half, single and double precision that keeps a float's value (`1.5` is `f93e00`, `1.1` needs eight bytes, every NaN is `f97e00`, `-0.0` is `f98000`); the keys of a map sorted by their encodings, bytewise (the key `10` is `0a`, `-1` is `20` and `"a"` is `6161`, so they come in that order: by the bytes, not by the values). A map with the same key twice (two keys that encode alike) is `Unfit`, a nesting past `MAX_DEPTH` is `TooDeep`, a simple value of 20 to 31 or a negative tag is `Unfit`. The same value always gives the same bytes, so the bytes can be hashed or signed.

## What the decoders refuse

`decode` reads any well-formed item, indefinite lengths (`9f ... ff`, chunked strings) and heads longer than they need to be (`1800` is 0) included, and refuses: data that ends inside an item (`Truncated`), bytes after the item (`Trailing(n)`), a text that is not UTF-8, a map with the same key twice, a `break` (`ff`) outside an indefinite item, reserved additional information (28 to 30), a simple value written in two bytes below 32, a tag number of 2^63 or more, nesting past `MAX_DEPTH` (`TooDeep`). `decode_strict` also refuses what `encode` would not write: a longer head than needed, an indefinite length, a float that is not in its shortest form (`fa3fc00000` for 1.5), keys out of order or twice. No input traps: a length is compared with the bytes left before anything is made from it, a declared length of 2^64 - 1 with 3 bytes of data is `Truncated`, and nothing is reserved for a declared length.

## Cases

- Integers beyond `Int` are `Wide(negative, n)`: `18446744073709551615` is `Wide(false, -1)`; `Integer` is used whenever the value fits. The bignum tags 2 and 3 are `Tagged(2, Blob(..))`.
- A float comes back as the same bits, except that every NaN is the one NaN. `Number(1.0)` and `Integer(1)` are different items (`f93c00` and `01`).
- `Text` is checked to be UTF-8 in both directions (a `Str` always is). A map keeps its pairs in the order of the data when read; `==` of two maps ignores the order of the pairs (`encode` sorts them), and a `nan` equals a `nan`.
- `from_json` makes an object a map with text keys, in the order written; `to_json` gives `Unfit` for what JSON cannot say (bytes, tags, simple values, non-text keys, `Wide`).
- `diagnostic(v)` is the RFC's notation (`h'0102'`, `1(1363896240)`, `simple(16)`, `Infinity`), floats as `Float.show` writes them.
- `siq fuzz` has `fuzz` blocks on `decode` and `decode_strict` in `compiler/tests/cbor/src/cbor_props.sq`: no crash in 700,000 inputs.
