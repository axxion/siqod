// Repeated ordered BTreeMap lookup loop accumulating matched values.
use std::collections::BTreeMap;
use std::hint::black_box;

#[inline(never)]
pub fn kernel(m: &BTreeMap<i64, i64>, queries: &[i64]) -> i64 {
    let mut acc: i64 = 0;
    for i in 0..queries.len() {
        acc += m.get(&queries[i]).copied().unwrap_or(0);
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut m: BTreeMap<i64, i64> = BTreeMap::new();
    for i in 0..n as i64 {
        m.insert(i * 7, i + 1);
    }
    let mut queries = Vec::with_capacity(n);
    for i in 0..n as i64 {
        queries.push((i * 13) % (n as i64 * 7));
    }
    println!("{}", kernel(black_box(&m), black_box(&queries)));
}
