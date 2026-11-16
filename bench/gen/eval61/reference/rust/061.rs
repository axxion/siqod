fn main() {
    let mut st: Vec<i64> = Vec::new();
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "+" | "-" | "*" | "/" => {
                let b = st.pop().unwrap();
                let x = st.pop().unwrap();
                st.push(match a.as_str() { "+" => x + b, "-" => x - b, "*" => x * b, _ => x / b });
            }
            n => st.push(n.parse().unwrap()),
        }
    }
    println!("{}", st.pop().unwrap());
}
