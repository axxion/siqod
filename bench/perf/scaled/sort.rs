fn main() {
    let mut x = 12345i64;
    let mut xs: Vec<i64> = Vec::new();
    for _ in 0..3000000 { x = (x * 1103515245 + 12345) % 2147483648; xs.push(x); }
    let mut s = xs.clone();
    s.sort();
    println!("{}", s[0]);
    println!("{}", s[1500000]);
}
