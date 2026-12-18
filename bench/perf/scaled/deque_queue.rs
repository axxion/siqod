use std::collections::VecDeque;
fn main() {
    let mut d: VecDeque<i64> = VecDeque::new();
    let mut sum = 0i64;
    let mut i = 0i64;
    while i < std::hint::black_box(20000000i64) {
        for j in 0..1000 { d.push_back(i + j); }
        for _ in 0..1000 { sum += d.pop_front().unwrap(); }
        i += 1000;
    }
    println!("{}", sum);
}
