// Class 8 (control, 9.183), hand-tuned Rust: the second call written as a loop by hand (what LLVM does to `fib`
// anyway), the same additions.
fn fib(mut n: i64, tag: &str) -> i64 {
    let mut acc = 0;
    while n >= 2 {
        acc += fib(n - 1, tag);
        n -= 2;
    }
    acc + n
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: i64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = std::hint::black_box(if div > 1 { 24 } else { 40 });
    println!("{}", fib(n, &a[0]));
}
