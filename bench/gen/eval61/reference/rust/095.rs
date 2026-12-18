fn solve(row: usize, n: usize, cols: &mut Vec<usize>) -> u32 {
    if row == n {
        return 1;
    }
    let mut count = 0;
    for c in 0..n {
        let safe = (0..row).all(|r| cols[r] != c && (cols[r] as i64 - c as i64).abs() != (row - r) as i64);
        if safe {
            cols[row] = c;
            count += solve(row + 1, n, cols);
        }
    }
    count
}

fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    println!("{}", solve(0, n, &mut vec![0; n]));
}
