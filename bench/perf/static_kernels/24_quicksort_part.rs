// Lomuto partition loop used as the inner kernel of quicksort.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &mut [i64], lo: usize, hi: usize) -> usize {
    let pivot = xs[hi];
    let mut i = lo;
    for j in lo..hi {
        if xs[j] <= pivot {
            let tmp = xs[i];
            xs[i] = xs[j];
            xs[j] = tmp;
            i += 1;
        }
    }
    let tmp = xs[i];
    xs[i] = xs[hi];
    xs[hi] = tmp;
    i
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push((i * 193 + 17) % 1009);
    }
    let p = kernel(black_box(&mut xs), black_box(0), black_box(n - 1));
    println!("{} {}", p, xs[p]);
}
