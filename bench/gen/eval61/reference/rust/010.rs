use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, u32> = BTreeMap::new();
    for a in std::env::args().skip(1) {
        *m.entry(a).or_insert(0) += 1;
    }
    let parts: Vec<String> = m.iter().map(|(k, v)| format!("{}:{}", k, v)).collect();
    println!("{}", parts.join(" "));
}
