fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut rows: Vec<String> = Vec::new();
    for i in 0..n {
        rows.push(format!("{},{},name{}", i, (i * 7919) % 100003, i % 97));
    }
    let text = rows.join("\n");
    let (mut a, mut b, mut c) = (0usize, 0usize, 0usize);
    for line in text.lines() {
        let f: Vec<&str> = line.split(',').collect();
        a += f[0].parse::<usize>().unwrap_or(0);
        b += f[1].parse::<usize>().unwrap_or(0);
        c += f[2].len();
    }
    println!("{} {} {} {}", text.len(), a, b, c);
}
