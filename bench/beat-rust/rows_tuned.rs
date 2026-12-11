// Class 6 (9.183), hand-tuned Rust: one array per field (structure of arrays), 32-bit ages and departments, the sort
// replaced by a stable counting sort on the age (ages are 18 to 67), same operations on every value.
fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 1000000 / div;
    let mut s: i64 = 12345;
    let mut age: Vec<u8> = Vec::with_capacity(n);
    let mut dept: Vec<u8> = Vec::with_capacity(n);
    let mut salary: Vec<f64> = Vec::with_capacity(n);
    let mut active: Vec<bool> = Vec::with_capacity(n);
    for _ in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        age.push((18 + s % 50) as u8);
        dept.push(((s / 64) % 8) as u8);
        salary.push(1000.0 + (s % 4000) as f64);
        active.push((s / 8) % 3 != 0);
    }
    for pass in 0..10u8 {
        let d = pass % 8;
        for (sal, &dp) in salary.iter_mut().zip(&dept) {
            if dp == d {
                *sal = *sal * 1.01;
            }
        }
    }
    let mut total = 0.0f64;
    let mut counts = [0i64; 8];
    for _ in 0..10 {
        for i in 0..n {
            if active[i] && age[i] > 30 {
                total += salary[i];
                counts[dept[i] as usize] += 1;
            }
        }
    }
    let mut start = [0usize; 70];
    for &a in &age {
        start[a as usize + 1] += 1;
    }
    for a in 1..70 {
        start[a] += start[a - 1];
    }
    let mut order = vec![0u32; n];
    for (i, &a) in age.iter().enumerate() {
        order[start[a as usize]] = i as u32;
        start[a as usize] += 1;
    }
    let mut h: i64 = 7;
    for &i in &order {
        h = (h * 31 + i as i64) % 1000000007;
    }
    println!("{} {} {} {}", total.to_bits() as i64, counts[0], counts[7], h);
}
