fn main() {
    let mut parts = Vec::new();
    for i in 0..20000 { parts.push(format!("word{} and some filler text, ", i % 97)); }
    let text = std::hint::black_box(parts.join(""));
    let mut n = 0usize;
    for r in 0..300usize { n += std::hint::black_box(&text).split("word42 ").count() + r % 2; }
    println!("{}", n);
}
