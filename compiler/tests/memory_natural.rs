//! 9.793: the memory of the natural forms. What the library holds beside the data it is given: `chacha20` writes into a packed buffer (it built a list of
//! 8-byte numbers, 9 bytes for each byte of data) (`join` of a long list joins 4096 pieces at a time, so it does not hold a second list of its slots: a peak, not a count of bytes, measured in `docs/performance.md`). The counter is the bytes the program asked
//! the allocator for (`siq bench`), not the resident set, so the figures are the same on every run.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use common::json::{self, Value};

fn num(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Num(x)) => *x,
        other => panic!("{key}: {other:?} in {v:?}"),
    }
}

const SOURCE: &str = r#"use std.crypto
use std.bench
fn data(n: Int) -> Bytes {
    var b: Buf[U8] = Buf.new(n)
    for i in 0..n {
        b[i] = (i * 7 % 251).to[U8]()
    }
    b.to_bytes()
}
bench "chacha20 of 64 KiB" {
    let key = Bytes.of([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32])
    let nonce = Bytes.of([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])
    let d = data(65536)
    let out = crypto.chacha20(key, nonce, 1, d)
    bench.black_box(out.len())
}
"#;

#[test]
fn chacha20_asks_for_bytes_in_proportion_to_its_data() {
    let dir = common::program("memory_natural.sq", SOURCE);
    let o = common::siq_in(&dir, &["bench", "memory_natural.sq", "--json", "--millis", "100"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("not JSON:\n{}\n{}", o.stdout, o.stderr));
    let get = |name: &str| doc.get("benches").and_then(|b| b.as_array()).unwrap().iter().find(|b| b.get("name").and_then(|n| n.as_str()) == Some(name)).unwrap().clone();
    // 64 KiB in, 64 KiB out, the data (64 KiB) and the buffer of the bench's own: 165 KB measured, 821 KB with the list of numbers.
    let c = get("chacha20 of 64 KiB");
    assert!(num(&c, "bytes_per_op") < 400.0 * 1000.0, "{c:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `join` in chunks: the same text for every length around the chunk (4096) and with and without a separator.
const JOIN: &str = r#"for n in [0, 1, 2, 4095, 4096, 4097, 8191, 8192, 8193, 12288, 12289] {
    var l: List[Str] = []
    var plain = ""
    var comma = ""
    for i in 0..n {
        l.push("{i % 10}")
        plain += "{i % 10}"
        comma += if i == 0 { "{i % 10}" } else { ",{i % 10}" }
    }
    print("{n} {l.join("") == plain} {l.join(",") == comma}")
}
print([1, 2, 3].join("-"))
"#;

#[test]
fn join_of_a_long_list_is_the_text_it_always_was() {
    let dir = common::program("memory_join.sq", JOIN);
    let o = common::siq_in(&dir, &["run", "memory_join.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let want: String = [0, 1, 2, 4095, 4096, 4097, 8191, 8192, 8193, 12288, 12289].iter().map(|n| format!("{n} true true\n")).collect::<String>() + "1-2-3\n";
    assert_eq!(o.stdout.replace("\r\n", "\n"), want);
    let _ = std::fs::remove_dir_all(&dir);
}
