// Two-pointer merge loop combining two sorted integer slices into output.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(a: &[i64], b: &[i64], out: &mut [i64]) {
    let mut i = 0usize;
    let mut j = 0usize;
    let mut k = 0usize;
    let na = a.len();
    let nb = b.len();
    while i < na && j < nb {
        if a[i] <= b[j] {
            out[k] = a[i];
            i += 1;
        } else {
            out[k] = b[j];
            j += 1;
        }
        k += 1;
    }
    while i < na {
        out[k] = a[i];
        i += 1;
        k += 1;
    }
    while j < nb {
        out[k] = b[j];
        j += 1;
        k += 1;
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(512);
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    let mut out = vec![0i64; 2 * n];
    for i in 0..n as i64 {
        a.push(i * 2);
        b.push(i * 2 + 1);
    }
    kernel(black_box(&a), black_box(&b), black_box(&mut out));
    println!("{}", out[0] + out[2 * n - 1]);
}
