fn record(n: usize, letters: &[u8], p: &[f64], seed: &mut usize) -> String {
    let mut limits = Vec::new();
    let mut sum = 0.;
    for w in p {
        sum += w;
        limits.push(sum)
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for i in 0..n {
        let mut k = i % letters.len();
        if !limits.is_empty() {
            *seed = (*seed * 3877 + 29573) % 139968;
            let f = *seed as f64 / 139968.;
            k = 0;
            while f >= limits[k] {
                k += 1
            }
        }
        line.push(letters[k] as char);
        if i % 60 == 59 || i + 1 == n {
            lines.push(line);
            line = String::new()
        }
    }
    lines.join("\n")
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut seed = 42;
    let one=record(n/5,b"GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGACCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCAGCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCCAGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA",&[],&mut seed);
    let two = record(
        n * 3 / 10,
        b"acgtBDHKMNRSVWY",
        &[
            0.27, 0.12, 0.12, 0.27, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02,
            0.02,
        ],
        &mut seed,
    );
    let three = record(
        n - n / 5 - n * 3 / 10,
        b"acgt",
        &[
            0.302954942668,
            0.1979883004921,
            0.1975473066391,
            0.3015094502008,
        ],
        &mut seed,
    );
    println!(">ONE Homo sapiens alu\n{one}\n>TWO IUB ambiguity codes\n{two}\n>THREE Homo sapiens frequency\n{three}")
}
