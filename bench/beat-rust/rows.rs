// Class 6 (9.183), idiomatic Rust: a `Vec` of `Copy` structs (array of structs), indexed loops, a stable `sort_by_key`.
#[derive(Clone, Copy)]
struct Row {
    id: i64,
    age: i64,
    dept: i64,
    salary: f64,
    active: bool,
}

fn main() {
    let div: i64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 1000000 / div;
    let mut s: i64 = 12345;
    let mut rows: Vec<Row> = Vec::new();
    for i in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        rows.push(Row { id: i, age: 18 + s % 50, dept: (s / 64) % 8, salary: 1000.0 + (s % 4000) as f64, active: (s / 8) % 3 != 0 });
    }
    for pass in 0..10 {
        for i in 0..rows.len() {
            if rows[i].dept == pass % 8 {
                rows[i].salary = rows[i].salary * 1.01;
            }
        }
    }
    let mut total = 0.0f64;
    let mut counts = [0i64; 8];
    for _ in 0..10 {
        for r in &rows {
            if r.active && r.age > 30 {
                total += r.salary;
                counts[r.dept as usize] += 1;
            }
        }
    }
    rows.sort_by_key(|r| r.age);
    let mut h: i64 = 7;
    for r in &rows {
        h = (h * 31 + r.id) % 1000000007;
    }
    println!("{} {} {} {}", total.to_bits() as i64, counts[0], counts[7], h);
}
