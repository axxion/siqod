// Class 3 (9.183), idiomatic Rust: `Vec<Box<dyn Op>>` and `Vec<Box<dyn Fn(i64) -> i64>>`, one virtual call per step.
trait Op {
    fn step(&self, x: i64) -> i64;
}
struct T0 { k: i64 }
impl Op for T0 {
    fn step(&self, x: i64) -> i64 { (x + self.k) & 1048575 }
}
struct T1 { k: i64 }
impl Op for T1 {
    fn step(&self, x: i64) -> i64 { (x ^ self.k) & 1048575 }
}
struct T2 { k: i64 }
impl Op for T2 {
    fn step(&self, x: i64) -> i64 { (x * 5 + self.k) & 1048575 }
}
struct T3 { k: i64 }
impl Op for T3 {
    fn step(&self, x: i64) -> i64 { (x - self.k) & 1048575 }
}
struct T4 { k: i64 }
impl Op for T4 {
    fn step(&self, x: i64) -> i64 { (x + self.k) & 1048575 }
}
struct T5 { k: i64 }
impl Op for T5 {
    fn step(&self, x: i64) -> i64 { (x ^ self.k) & 1048575 }
}
struct T6 { k: i64 }
impl Op for T6 {
    fn step(&self, x: i64) -> i64 { (x * 5 + self.k) & 1048575 }
}
struct T7 { k: i64 }
impl Op for T7 {
    fn step(&self, x: i64) -> i64 { (x - self.k) & 1048575 }
}
struct T8 { k: i64 }
impl Op for T8 {
    fn step(&self, x: i64) -> i64 { (x + self.k) & 1048575 }
}
struct T9 { k: i64 }
impl Op for T9 {
    fn step(&self, x: i64) -> i64 { (x ^ self.k) & 1048575 }
}
struct T10 { k: i64 }
impl Op for T10 {
    fn step(&self, x: i64) -> i64 { (x * 5 + self.k) & 1048575 }
}
struct T11 { k: i64 }
impl Op for T11 {
    fn step(&self, x: i64) -> i64 { (x - self.k) & 1048575 }
}
fn run_dyn(ops: &[Box<dyn Op>], n: usize) -> i64 {
    let mut x = 1;
    let m = ops.len();
    for i in 0..n {
        x = ops[i % m].step(x);
    }
    x
}

fn run_closure(fs: &[Box<dyn Fn(i64) -> i64>], n: usize) -> i64 {
    let mut x = 1;
    let m = fs.len();
    for i in 0..n {
        x = fs[i % m](x);
    }
    x
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 40000000 / div;
    match a[0].as_str() {
        "dyn3" => {
            let ops: Vec<Box<dyn Op>> = vec![Box::new(T0 { k: 3 }), Box::new(T1 { k: 10 }), Box::new(T2 { k: 17 })];
            println!("{}", run_dyn(&ops, n));
        }
        "dyn12" => {
            let ops: Vec<Box<dyn Op>> = vec![Box::new(T0 { k: 3 }), Box::new(T1 { k: 10 }), Box::new(T2 { k: 17 }), Box::new(T3 { k: 24 }), Box::new(T4 { k: 31 }), Box::new(T5 { k: 38 }), Box::new(T6 { k: 45 }), Box::new(T7 { k: 52 }), Box::new(T8 { k: 59 }), Box::new(T9 { k: 66 }), Box::new(T10 { k: 73 }), Box::new(T11 { k: 80 })];
            println!("{}", run_dyn(&ops, n));
        }
        _ => {
            let t0 = T0 { k: 3 };
            let t1 = T1 { k: 10 };
            let t2 = T2 { k: 17 };
            let fs: Vec<Box<dyn Fn(i64) -> i64>> = vec![Box::new(move |x| t0.step(x)), Box::new(move |x| t1.step(x)), Box::new(move |x| t2.step(x))];
            println!("{}", run_closure(&fs, n));
        }
    }
}
