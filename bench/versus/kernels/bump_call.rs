fn bump(xs: &mut [f64; 4], k: usize) {
    xs[k % 4] += 0.25;
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut g = [[0.0f64; 4]; 2];
    for i in 0..n {
        bump(&mut g[1], i);
    }
    println!("{} {} {} {}", g[1][0].to_bits(), g[1][1].to_bits(), g[1][2].to_bits(), g[1][3].to_bits());
}
