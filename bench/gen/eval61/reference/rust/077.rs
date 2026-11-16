fn main() {
    let mut n: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut out: Vec<String> = Vec::new();
    let mut d = 2;
    while d * d <= n {
        while n % d == 0 {
            out.push(d.to_string());
            n /= d;
        }
        d += 1;
    }
    if n > 1 {
        out.push(n.to_string());
    }
    println!("{}", out.join(" "));
}
