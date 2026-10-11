use std::collections::BTreeMap;
use std::hint::black_box;
fn main() {
    let mut m: BTreeMap<i64, i64> = BTreeMap::new();
    for i in 0..5000i64 { m.insert(i * 7, i); }
    let mut t = 0i64;
    for i in 0..10000000i64 { t += m.get(&black_box((i * 13) % 35000)).copied().unwrap_or(0); }
    println!("{}", t);
}
