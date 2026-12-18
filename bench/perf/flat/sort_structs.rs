struct Item {
    key: i64,
    val: i64,
}

fn main() {
    let mut x: i64 = 12345;
    let mut xs: Vec<Item> = Vec::new();
    for i in 0..500000 {
        x = (x * 1103515245 + 12345) % 2147483648;
        xs.push(Item { key: x, val: i });
    }
    xs.sort_by_key(|a| a.key);
    let mut h: i64 = 7;
    for it in &xs {
        h = (h * 31 + it.val) % 1000000007;
    }
    println!("{} {} {}", xs[0].key, xs[250000].key, h);
}
