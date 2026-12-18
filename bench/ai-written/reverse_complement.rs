fn dna(n: usize, seed: &mut usize) -> Vec<u8> {
    (0..n)
        .map(|_| {
            *seed = (*seed * 3877 + 29573) % 139968;
            b"ACGT"[*seed / 34992]
        })
        .collect()
}
fn rc(s: &[u8]) -> Vec<u8> {
    s.iter()
        .rev()
        .map(|c| match c {
            b'A' => b'T',
            b'T' => b'A',
            b'C' => b'G',
            _ => b'C',
        })
        .collect()
}
fn main() {
    let mut seed = 42;
    let mut remaining = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut checksum = 0u64;
    while remaining > 0 {
        let n = remaining.min(100000);
        let result = rc(&dna(n, &mut seed));
        for c in result {
            checksum = (checksum * 31 + c as u64) % 1000000007
        }
        remaining -= n
    }
    println!("{checksum}")
}
