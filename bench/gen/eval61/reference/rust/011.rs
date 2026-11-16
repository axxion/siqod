fn main() {
    let args: Vec<String> = std::env::args().collect();
    let k: u8 = args[1].parse().unwrap();
    let out: String = args[2]
        .chars()
        .map(|c| if c.is_ascii_lowercase() { (((c as u8 - b'a' + k) % 26) + b'a') as char } else { c })
        .collect();
    println!("{}", out);
}
