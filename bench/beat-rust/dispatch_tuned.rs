// Class 3 (9.183), hand-tuned Rust: the closed world written as an enum and a `match` (no vtable, the arms inline), a
// `Vec` of the enum; the closure variant uses the same three arms.
#[derive(Clone, Copy)]
enum Op {
    T0(i64),
    T1(i64),
    T2(i64),
    T3(i64),
    T4(i64),
    T5(i64),
    T6(i64),
    T7(i64),
    T8(i64),
    T9(i64),
    T10(i64),
    T11(i64),
}

#[inline(always)]
fn step(op: &Op, x: i64) -> i64 {
    match *op {
        Op::T0(k) => (x + k) & 1048575,
        Op::T1(k) => (x ^ k) & 1048575,
        Op::T2(k) => (x * 5 + k) & 1048575,
        Op::T3(k) => (x - k) & 1048575,
        Op::T4(k) => (x + k) & 1048575,
        Op::T5(k) => (x ^ k) & 1048575,
        Op::T6(k) => (x * 5 + k) & 1048575,
        Op::T7(k) => (x - k) & 1048575,
        Op::T8(k) => (x + k) & 1048575,
        Op::T9(k) => (x ^ k) & 1048575,
        Op::T10(k) => (x * 5 + k) & 1048575,
        Op::T11(k) => (x - k) & 1048575,
    }
}

fn run(ops: &[Op], n: usize) -> i64 {
    let mut x = 1;
    let m = ops.len();
    for i in 0..n {
        x = step(&ops[i % m], x);
    }
    x
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 40000000 / div;
    let k = [3, 10, 17, 24, 31, 38, 45, 52, 59, 66, 73, 80];
    let count = if a[0] == "dyn12" { 12 } else { 3 };
    let ops: Vec<Op> = vec![Op::T0(k[0]), Op::T1(k[1]), Op::T2(k[2]), Op::T3(k[3]), Op::T4(k[4]), Op::T5(k[5]), Op::T6(k[6]), Op::T7(k[7]), Op::T8(k[8]), Op::T9(k[9]), Op::T10(k[10]), Op::T11(k[11])].into_iter().take(count).collect();
    println!("{}", run(&ops, n));
}
