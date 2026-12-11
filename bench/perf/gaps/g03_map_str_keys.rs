// g03_map_str_keys.rs: HashMap<String, i64> twin (default SipHash)
use std::collections::HashMap;

fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 200000 / div;
    let mut keys: Vec<String> = Vec::with_capacity(10000);
    for i in 0..10000 {
        keys.push(format!("key_{:06}_val_{}", i, i % 10));
    }
    let mut m: HashMap<String, i64> = HashMap::new();
    let mut s: i64 = 12345;
    let mut acc: i64 = 0;
    for i in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        let k = &keys[(s % 10000) as usize];
        if (i & 7) == 0 {
            let v = m.remove(k.as_str()).unwrap_or(0);
            acc = (acc + v) % 1000000007;
        } else {
            let e = m.entry(k.clone()).or_insert(0);
            *e += 1;
            acc = (acc + *e) % 1000000007;
        }
    }
    println!("{} {}", m.len(), acc);
}
