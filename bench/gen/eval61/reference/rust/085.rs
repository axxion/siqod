fn main() {
    let args: Vec<String> = std::env::args().collect();
    let a: Vec<char> = args[1].chars().collect();
    let b: Vec<char> = args[2].chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let sub = prev[j - 1] + if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        prev = cur;
    }
    println!("{}", prev[b.len()]);
}
