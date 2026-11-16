fn main() {
    let mut v: Vec<i64> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    v.sort();
    let s: Vec<String> = v.iter().map(|x| x.to_string()).collect();
    println!("{}", s.join(" "));
}
