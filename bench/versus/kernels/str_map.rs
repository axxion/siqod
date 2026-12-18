use std::collections::HashMap;
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut m: HashMap<String, usize> = HashMap::new();
    for i in 0..n {
        m.insert(format!("key{}", i), i);
    }
    let (mut sum, mut miss) = (0usize, 0usize);
    for i in 0..n {
        let k = (i * 7919) % n;
        sum += m.get(&format!("key{}", k)).copied().unwrap_or(0);
        if m.get(&format!("miss{}", i)).is_some() {
            miss += 1;
        }
    }
    println!("{} {} {}", m.len(), sum, miss);
}
