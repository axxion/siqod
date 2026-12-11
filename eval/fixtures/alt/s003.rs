fn main() {
    let t = std::fs::read_to_string("data.txt").unwrap();
    let n = t.lines().filter(|l| !l.trim().is_empty()).count();
    std::fs::write("count.txt", format!("{}\n", n)).unwrap();
    println!("done");
}
