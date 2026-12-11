// Class 7 expert Rust: persistent worker pool via thread::scope + Barrier + AtomicU64 partials (spawn once for all 20 rounds, zero unsafe!)
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Barrier;

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let threads: usize = std::env::var("BR_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 10000000 / div;
    let mut xs: Vec<f64> = Vec::with_capacity(n);
    for i in 0..n {
        xs.push(((i * 7919 + 13) % 10007) as f64 * 0.001 + 0.1);
    }
    let size = if n <= 1024 { 1 } else { (n + 1023) / 1024 };
    let parts = (n + size - 1) / size;
    let t = threads.min(parts).max(1);
    let per = (parts + t - 1) / t;
    let mut first_bits = 0u64;

    if t == 1 {
        let mut partial = vec![0.0f64; parts];
        for r in 0..20 {
            let slice = std::hint::black_box(xs.as_slice());
            for (i, p) in partial.iter_mut().enumerate() {
                let lo = i * size;
                *p = slice[lo..(lo + size).min(n)].iter().fold(0.0, |a, &b| a + b);
            }
            let s = partial.iter().fold(0.0, |a, &b| a + b);
            if r == 0 { first_bits = s.to_bits(); } else { assert_eq!(s.to_bits(), first_bits); }
        }
    } else {
        let partial: Vec<AtomicU64> = (0..parts).map(|_| AtomicU64::new(0)).collect();
        let b_start = Barrier::new(t);
        let b_end = Barrier::new(t);
        let slice = xs.as_slice();
        std::thread::scope(|sc| {
            for k in 1..t {
                let p_lo = k * per;
                let p_hi = (p_lo + per).min(parts);
                let bs = &b_start;
                let be = &b_end;
                let pref = partial.as_slice();
                sc.spawn(move || {
                    for _ in 0..20 {
                        bs.wait();
                        let sref = std::hint::black_box(slice);
                        for p in p_lo..p_hi {
                            let lo = p * size;
                            let v = sref[lo..(lo + size).min(n)].iter().fold(0.0, |a, &b| a + b);
                            pref[p].store(v.to_bits(), Ordering::Relaxed);
                        }
                        be.wait();
                    }
                });
            }
            let p_hi = per.min(parts);
            for r in 0..20 {
                b_start.wait();
                let sref = std::hint::black_box(slice);
                for p in 0..p_hi {
                    let lo = p * size;
                    let v = sref[lo..(lo + size).min(n)].iter().fold(0.0, |a, &b| a + b);
                    partial[p].store(v.to_bits(), Ordering::Relaxed);
                }
                b_end.wait();
                let mut s = 0.0f64;
                for p in &partial {
                    s += f64::from_bits(p.load(Ordering::Relaxed));
                }
                if r == 0 { first_bits = s.to_bits(); } else { assert_eq!(s.to_bits(), first_bits); }
            }
        });
    }
    println!("{}", first_bits as i64);
}
