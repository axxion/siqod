use std::collections::HashMap;
fn main() {
    let mut m: HashMap<i64, i64> = HashMap::new();
    let mut x = 1i64;
    for i in 0..1000000i64 { x = (x * 1103515245 + 12345) % 2147483648; m.insert(x, i); }
    let mut t = 0i64;
    x = 1;
    for _ in 0..1000000i64 { x = (x * 1103515245 + 12345) % 2147483648; t += m.get(&x).copied().unwrap_or(0); }
    println!("{}", m.len());
    println!("{}", t);
}
