// Class 7 (9.183), idiomatic Rust: `std::thread::scope` with the fixed cut of Siqod's `par_reduce` (parts of
// (n + 1023) / 1024 elements, each folded from 0.0, the partials folded in order), so the bits do not depend on the number
// of threads. The workers take the next part from an atomic counter. Threads: environment variable BR_THREADS.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn par_reduce(xs: &[f64], threads: usize) -> f64 {
    let n = xs.len();
    let size = if n <= 1024 { 1 } else { (n + 1023) / 1024 };
    let parts = (n + size - 1) / size;
    let next = AtomicUsize::new(0);
    let out = Mutex::new(vec![0.0f64; parts]);
    std::thread::scope(|s| {
        for _ in 0..threads.min(parts).max(1) {
            s.spawn(|| {
                let mut mine: Vec<(usize, f64)> = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= parts {
                        break;
                    }
                    let lo = i * size;
                    let hi = (lo + size).min(n);
                    mine.push((i, xs[lo..hi].iter().fold(0.0, |a, &b| a + b)));
                }
                let mut o = out.lock().unwrap();
                for (i, v) in mine {
                    o[i] = v;
                }
            });
        }
    });
    out.into_inner().unwrap().iter().fold(0.0, |a, &b| a + b)
}

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let threads: usize = std::env::var("BR_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 10000000 / div;
    let mut xs: Vec<f64> = Vec::with_capacity(n);
    for i in 0..n {
        xs.push(((i * 7919 + 13) % 10007) as f64 * 0.001 + 0.1);
    }
    let first = par_reduce(&xs, threads);
    for _ in 1..20 {
        let s = par_reduce(std::hint::black_box(&xs), threads);
        assert_eq!(s.to_bits(), first.to_bits());
    }
    println!("{}", first.to_bits() as i64);
}
