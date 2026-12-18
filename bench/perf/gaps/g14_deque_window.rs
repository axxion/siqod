// g14_deque_window.rs: Monotonic VecDeque sliding-window maximum over 2,000,000 ints (window k = 256)
use std::collections::VecDeque;

fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 2000000 / div;
    let k = 256usize;
    let mut vals: Vec<i64> = Vec::with_capacity(n);
    let mut s: i64 = 12345;
    for _ in 0..n {
        s = (s * 1103515245 + 12345) & 2147483647;
        vals.push(s % 100000);
    }
    let mut dq: VecDeque<usize> = VecDeque::new();
    let mut sum: i64 = 0;
    for i in 0..n {
        while let Some(&front) = dq.front() {
            if front + k <= i {
                dq.pop_front();
            } else {
                break;
            }
        }
        let v = vals[i];
        while let Some(&back) = dq.back() {
            if vals[back] <= v {
                dq.pop_back();
            } else {
                break;
            }
        }
        dq.push_back(i);
        if i >= k - 1 {
            sum += vals[*dq.front().unwrap()];
        }
    }
    println!("{}", sum);
}
