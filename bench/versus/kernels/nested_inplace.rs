fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut g = [[0.0f64; 4]; 2];
    for i in 0..n {
        g[0][1] += 0.25;
        g[1][2] += g[0][1] * 0.5;
        g[1][3] += (i % 4) as f64 * 0.5;
    }
    println!("{} {} {}", g[0][1].to_bits(), g[1][2].to_bits(), g[1][3].to_bits());
}
