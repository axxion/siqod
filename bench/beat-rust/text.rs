// Class 2 (9.183), idiomatic Rust: `String`, `format!`, `split(' ')` into a `Vec<&str>`, `HashMap<String, i64>` (SipHash),
// `join`. The keys of the map are owned `String`s made for every lookup, as a straightforward port would make them.
use std::collections::HashMap;

fn lines(div: i64) -> i64 {
    let mut words: Vec<String> = Vec::new();
    let mut s: i64 = 12345;
    for _ in 0..4096 {
        let mut w = String::new();
        for _ in 0..8 {
            s = (s * 1103515245 + 12345) % 2147483648;
            w.push((97 + ((s >> 8) % 26) as u8) as char);
        }
        words.push(w);
    }
    let mut counts: HashMap<String, i64> = HashMap::new();
    let mut total_len: i64 = 0;
    let mut hits: i64 = 0;
    for _ in 0..(500000 / div) {
        s = (s * 1103515245 + 12345) % 2147483648;
        let a = s % 10000000;
        s = (s * 1103515245 + 12345) % 2147483648;
        let b = s % 100000000;
        let line = format!(
            "{:07} {} {} {} {:08}",
            a,
            words[((s >> 4) % 4096) as usize],
            words[((s >> 9) % 4096) as usize],
            words[((s >> 14) % 4096) as usize],
            b
        );
        let parts: Vec<&str> = line.split(' ').collect();
        *counts.entry(parts[1].to_string()).or_insert(0) += 1;
        let joined = [parts[3], parts[2], parts[1], parts[0]].join(",");
        total_len += (line.len() + joined.len() + parts.len()) as i64;
        if joined.contains("aa") {
            hits += 1;
        }
    }
    let sq: i64 = counts.values().map(|v| v * v).sum();
    counts.len() as i64 * 1000003 + sq + total_len + hits * 31
}

fn keys(div: i64) -> i64 {
    let mut counts: HashMap<String, i64> = HashMap::new();
    for i in 0..(2000000 / div) {
        let key = format!("k{}", (i * 7919) % 50021);
        *counts.entry(key).or_insert(0) += 1;
    }
    let sq: i64 = counts.iter().map(|(k, v)| v * v + k.len() as i64).sum();
    counts.len() as i64 * 1000003 + sq
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: i64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    if a[0] == "lines" {
        println!("{}", lines(div));
    } else {
        println!("{}", keys(div));
    }
}
