// g13_revcomp.rs: Reverse-complement of a 32 MiB DNA sequence in Vec<u8>
fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = (32 * 1024 * 1024) / div;
    let bases: [u8; 4] = [65, 67, 71, 84];
    let mut lut = [0u8; 256];
    lut[65] = 84;
    lut[84] = 65;
    lut[67] = 71;
    lut[71] = 67;
    let mut dna = vec![0u8; n];
    let mut s: i64 = 12345;
    for i in 0..n {
        s = (s * 1103515245 + 12345) & 2147483647;
        dna[i] = bases[((s >> 16) & 3) as usize];
    }
    let mut lo = 0;
    let mut hi = n - 1;
    while lo < hi {
        let a = dna[lo] as usize;
        let b = dna[hi] as usize;
        dna[lo] = lut[b];
        dna[hi] = lut[a];
        lo += 1;
        hi -= 1;
    }
    if lo == hi {
        dna[lo] = lut[dna[lo] as usize];
    }
    let mut h: i64 = 7;
    let mut i = 0;
    while i < n {
        h = (h * 31 + dna[i] as i64) % 1000000007;
        i += 64;
    }
    println!("{}", h);
}
