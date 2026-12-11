use std::collections::VecDeque;
fn main() {
    let n: i64 = std::hint::black_box(2000);
    let mut dist: Vec<i64> = vec![-1; (n * n) as usize];
    let mut q: VecDeque<i64> = VecDeque::new();
    dist[0] = 0;
    q.push_back(0);
    let mut sum = 0i64;
    while let Some(c) = q.pop_front() {
        let d = dist[c as usize];
        sum += d;
        let x = c % n;
        let y = c / n;
        if x > 0 && dist[(c - 1) as usize] < 0 { dist[(c - 1) as usize] = d + 1; q.push_back(c - 1); }
        if x < n - 1 && dist[(c + 1) as usize] < 0 { dist[(c + 1) as usize] = d + 1; q.push_back(c + 1); }
        if y > 0 && dist[(c - n) as usize] < 0 { dist[(c - n) as usize] = d + 1; q.push_back(c - n); }
        if y < n - 1 && dist[(c + n) as usize] < 0 { dist[(c + n) as usize] = d + 1; q.push_back(c + n); }
    }
    println!("{}", sum);
}
