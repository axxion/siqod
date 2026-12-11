// g04_sort_strings.rs: sort 100,000 pseudo-random 12-byte ASCII strings
fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 100000 / div;
    let mut xs: Vec<String> = Vec::with_capacity(n);
    let mut s: i64 = 12345;
    for _ in 0..n {
        let mut b = [0u8; 12];
        for j in 0..12 {
            s = (s * 1103515245 + 12345) % 2147483648;
            b[j] = (97 + ((s >> 16) % 26)) as u8;
        }
        xs.push(String::from_utf8(b.to_vec()).unwrap());
    }
    xs.sort();
    let mut h: i64 = 7;
    for i in (0..n).step_by(64) {
        let bs = xs[i].as_bytes();
        h = (h * 31 + bs[0] as i64 * 256 + bs[11] as i64) % 1000000007;
    }
    println!("{}", h);
}
