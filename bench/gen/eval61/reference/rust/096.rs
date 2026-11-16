fn permute(chars: &Vec<char>, used: &mut Vec<bool>, cur: &mut String, out: &mut Vec<String>) {
    if cur.chars().count() == chars.len() {
        out.push(cur.clone());
        return;
    }
    for i in 0..chars.len() {
        if !used[i] {
            used[i] = true;
            cur.push(chars[i]);
            permute(chars, used, cur, out);
            cur.pop();
            used[i] = false;
        }
    }
}

fn main() {
    let s = std::env::args().nth(1).unwrap();
    let chars: Vec<char> = s.chars().collect();
    let mut used = vec![false; chars.len()];
    let mut out = Vec::new();
    permute(&chars, &mut used, &mut String::new(), &mut out);
    out.sort();
    println!("{}", out.join(" "));
}
