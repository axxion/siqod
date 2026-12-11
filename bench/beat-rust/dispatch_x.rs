// Class 3 expert Rust: closed enum + wrap-around index (eliminates `i % m` 64-bit integer division!)
#[derive(Clone, Copy)]
enum Op {
    T0(i64), T1(i64), T2(i64), T3(i64), T4(i64), T5(i64),
    T6(i64), T7(i64), T8(i64), T9(i64), T10(i64), T11(i64),
}

#[inline(always)]
fn step(op: &Op, x: i64) -> i64 {
    match *op {
        Op::T0(k) | Op::T4(k) | Op::T8(k) => (x + k) & 1048575,
        Op::T1(k) | Op::T5(k) | Op::T9(k) => (x ^ k) & 1048575,
        Op::T2(k) | Op::T6(k) | Op::T10(k) => (x * 5 + k) & 1048575,
        Op::T3(k) | Op::T7(k) | Op::T11(k) => (x - k) & 1048575,
    }
}

#[inline(never)]
fn run(ops: &[Op], n: usize) -> i64 {
    let mut x = 1i64;
    let m = ops.len();
    let mut idx = 0usize;
    for _ in 0..n {
        x = step(&ops[idx], x);
        idx += 1;
        if idx == m { idx = 0; }
    }
    x
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 40000000 / div;
    let k = [3, 10, 17, 24, 31, 38, 45, 52, 59, 66, 73, 80];
    let count = if a[0] == "dyn12" { 12 } else { 3 };
    let ops: Vec<Op> = vec![
        Op::T0(k[0]), Op::T1(k[1]), Op::T2(k[2]), Op::T3(k[3]),
        Op::T4(k[4]), Op::T5(k[5]), Op::T6(k[6]), Op::T7(k[7]),
        Op::T8(k[8]), Op::T9(k[9]), Op::T10(k[10]), Op::T11(k[11]),
    ].into_iter().take(count).collect();
    println!("{}", run(&ops, n));
}
