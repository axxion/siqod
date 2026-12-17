fn entry(i: usize, j: usize) -> f64 {
    1. / (((i + j) * (i + j + 1) / 2 + i + 1) as f64)
}
fn mul(x: &[f64], trans: bool) -> Vec<f64> {
    (0..x.len())
        .map(|i| {
            x.iter()
                .enumerate()
                .map(|(j, v)| v * if trans { entry(j, i) } else { entry(i, j) })
                .sum()
        })
        .collect()
}
fn main() {
    let mut u = vec![1.; std::env::args().nth(1).unwrap().parse::<usize>().unwrap()];
    let mut v = u.clone();
    for _ in 0..10 {
        v = mul(&mul(&u, false), true);
        u = mul(&mul(&v, false), true)
    }
    let uv: f64 = u.iter().zip(&v).map(|(a, b)| a * b).sum();
    let vv: f64 = v.iter().map(|a| a * a).sum();
    println!("{:.9}", (uv / vv).sqrt())
}
