// Naive byte-by-byte substring search returning the first match offset.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(hay: &str, needle: &str) -> i64 {
    let h = hay.as_bytes();
    let nd = needle.as_bytes();
    let n = h.len();
    let m = nd.len();
    if m == 0 || m > n {
        return -1;
    }
    let limit = n - m + 1;
    let first = nd[0];
    for i in 0..limit {
        if h[i] == first {
            let mut j = 1;
            while j < m && h[i + j] == nd[j] {
                j += 1;
            }
            if j == m {
                return i as i64;
            }
        }
    }
    -1
}

fn main() {
    let reps: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(64);
    let mut text = "abracadabra xylophone ".repeat(reps);
    text.push_str("needle_target");
    println!("{}", kernel(black_box(&text), black_box("needle")));
}
