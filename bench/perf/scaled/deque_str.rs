use std::collections::VecDeque;
fn main() {
    let mut d: VecDeque<String> = VecDeque::new();
    let mut sum = 0usize;
    let mut i = 0i64;
    while i < std::hint::black_box(3000000i64) {
        for j in 0..1000 { d.push_back(format!("k{}", (i + j) % 100000)); }
        for _ in 0..1000 { sum += d.pop_front().unwrap().len(); }
        i += 1000;
    }
    println!("{}", sum);
}
