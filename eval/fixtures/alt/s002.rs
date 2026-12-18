use std::io::Read;
fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    for line in s.lines() {
        let w: Vec<&str> = line.split_whitespace().rev().collect();
        println!("{}", w.join(" "));
    }
}
