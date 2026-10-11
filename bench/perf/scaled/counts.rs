use std::collections::BTreeMap;
fn main() {
    let mut words: Vec<String> = Vec::new();
    for i in 0..3000000u64 { words.push(format!("w{}", (i * 7919) % 5003)); }
    let mut c: BTreeMap<&str, i64> = BTreeMap::new();
    for w in &words { *c.entry(w.as_str()).or_insert(0) += 1; }
    println!("{}", c.len());
    println!("{}", c.get("w1").copied().unwrap_or(0));
}
