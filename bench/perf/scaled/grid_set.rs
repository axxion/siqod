fn main() {
    let n: usize = std::hint::black_box(1000);
    let mut g: Vec<Vec<i64>> = Vec::new();
    for i in 0..n {
        let mut row: Vec<i64> = Vec::new();
        for j in 0..n { row.push((i ^ j) as i64); }
        g.push(row);
    }
    for r in 0..5i64 {
        for i in 0..n { for j in 0..n { g[i][j] = g[i][j] + r + 1; } }
    }
    let mut t = 0i64;
    for i in 0..n { for j in 0..n { t += g[i][j]; } }
    println!("{}", t);
}
