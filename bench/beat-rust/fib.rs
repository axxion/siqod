// Class 8 (control, 9.183), idiomatic Rust: the doubly recursive function (the text parameter is there to match the Siqod program).
fn fib(n: i64, tag: &str) -> i64 {
    if n < 2 { n } else { fib(n - 1, tag) + fib(n - 2, tag) }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: i64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = std::hint::black_box(if div > 1 { 24 } else { 40 });
    println!("{}", fib(n, &a[0]));
}
