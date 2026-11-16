fn main() {
    let mut v: Vec<String> = std::env::args().skip(1).collect();
    v.reverse();
    println!("{}", v.join(" "));
}
