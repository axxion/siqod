fn dna(n: usize, seed: &mut usize) -> Vec<u8> {
    (0..n)
        .map(|_| {
            *seed = (*seed * 3877 + 29573) % 139968;
            b"ACGT"[*seed / 34992]
        })
        .collect()
}
fn main() {
    let mut left = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut state = 42;
    let mut last = None;
    let mut freq = [0usize; 20];
    while left > 0 {
        let size = left.min(100000);
        for c in dna(size, &mut state) {
            let k = match c {
                b'A' => 0,
                b'C' => 1,
                b'G' => 2,
                _ => 3,
            };
            freq[k] += 1;
            if let Some(prev) = last {
                freq[4 + prev * 4 + k] += 1
            }
            last = Some(k)
        }
        left -= size
    }
    let bases = ["A", "C", "G", "T"];
    for (i, a) in bases.iter().enumerate() {
        println!("{a} {}", freq[i])
    }
    for (i, a) in bases.iter().enumerate() {
        for (j, b) in bases.iter().enumerate() {
            println!("{a}{b} {}", freq[4 + 4 * i + j])
        }
    }
}
