fn main() {
    let s = std::env::args().nth(1).unwrap_or_default();
    let mut stack: Vec<char> = Vec::new();
    let mut ok = true;
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => stack.push(c),
            ')' | ']' | '}' => {
                let want = match c { ')' => '(', ']' => '[', _ => '{' };
                if stack.pop() != Some(want) {
                    ok = false;
                    break;
                }
            }
            _ => {}
        }
    }
    println!("{}", ok && stack.is_empty());
}
