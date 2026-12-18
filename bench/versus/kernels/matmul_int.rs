fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut a: Vec<Vec<i64>> = Vec::new();
    let mut b: Vec<Vec<i64>> = Vec::new();
    for i in 0..n {
        let mut ra = Vec::new();
        let mut rb = Vec::new();
        for j in 0..n {
            ra.push(((i * 17 + j * 3) % 11) as i64);
            rb.push(((i * 5 + j * 7) % 13) as i64);
        }
        a.push(ra);
        b.push(rb);
    }
    let mut c: Vec<Vec<i64>> = Vec::new();
    let mut sum = 0i64;
    for i in 0..n {
        let mut row = Vec::new();
        for j in 0..n {
            let mut s = 0i64;
            for k in 0..n {
                s += a[i][k] * b[k][j];
            }
            row.push(s);
            sum += s;
        }
        c.push(row);
    }
    println!("{} {} {}", sum, c[0][0], c[n - 1][n - 1]);
}
