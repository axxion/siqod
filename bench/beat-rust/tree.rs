// Class 4 (9.183), idiomatic Rust. bst: `Rc<Tree>` nodes, a second version made by `Rc::clone` of the root and `Rc::make_mut`
// down the path (a shared node is cloned, a unique one is changed in place); `scale` builds a new tree. ast: `Box<Expr>`
// trees, `simplify` takes the original by reference and builds the result by value.
use std::rc::Rc;

#[derive(Clone)]
enum Tree {
    Leaf,
    Node(Rc<Tree>, i64, i64, Rc<Tree>),
}

fn build(lo: i64, hi: i64) -> Rc<Tree> {
    if lo >= hi {
        return Rc::new(Tree::Leaf);
    }
    let m = (lo + hi) / 2;
    Rc::new(Tree::Node(build(lo, m), m, m % 1000, build(m + 1, hi)))
}

fn bump(t: &mut Rc<Tree>, k: i64, d: i64) {
    if let Tree::Node(l, key, v, r) = Rc::make_mut(t) {
        if k < *key {
            bump(l, k, d);
        } else if k > *key {
            bump(r, k, d);
        } else {
            *v += d;
        }
    }
}

fn scale(t: &Tree) -> Rc<Tree> {
    match t {
        Tree::Leaf => Rc::new(Tree::Leaf),
        Tree::Node(l, key, v, r) => Rc::new(Tree::Node(scale(l), *key, (v * 3 + key) % 1000003, scale(r))),
    }
}

fn total(t: &Tree) -> i64 {
    match t {
        Tree::Leaf => 0,
        Tree::Node(l, _, v, r) => total(l) + v + total(r),
    }
}

enum Expr {
    Num(i64),
    Var(i64),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

fn hash(id: i64) -> i64 {
    (((id * 40503 + 12345) * 69069) % 2147483647) >> 5
}

fn gen(id: i64, d: i64) -> Expr {
    let h = hash(id);
    if d == 0 {
        if h % 3 == 0 { Expr::Var(h % 5) } else { Expr::Num(h % 4) }
    } else if h % 2 == 0 {
        Expr::Add(Box::new(gen(2 * id, d - 1)), Box::new(gen(2 * id + 1, d - 1)))
    } else {
        Expr::Mul(Box::new(gen(2 * id, d - 1)), Box::new(gen(2 * id + 1, d - 1)))
    }
}

fn simplify(e: &Expr, round: i64) -> Expr {
    match e {
        Expr::Num(n) => Expr::Num(*n),
        Expr::Var(i) => {
            if *i == round % 5 { Expr::Num(1 + round % 3) } else { Expr::Var(*i) }
        }
        Expr::Add(a, b) => {
            let x = simplify(a, round);
            let y = simplify(b, round);
            match (x, y) {
                (Expr::Num(p), Expr::Num(q)) => Expr::Num((p + q) % 1000003),
                (Expr::Num(0), y) => y,
                (x, Expr::Num(0)) => x,
                (x, y) => Expr::Add(Box::new(x), Box::new(y)),
            }
        }
        Expr::Mul(a, b) => {
            let x = simplify(a, round);
            let y = simplify(b, round);
            match (x, y) {
                (Expr::Num(p), Expr::Num(q)) => Expr::Num((p * q) % 1000003),
                (Expr::Num(0), _) => Expr::Num(0),
                (_, Expr::Num(0)) => Expr::Num(0),
                (Expr::Num(1), y) => y,
                (x, Expr::Num(1)) => x,
                (x, y) => Expr::Mul(Box::new(x), Box::new(y)),
            }
        }
    }
}

fn eval(e: &Expr, vars: &[i64; 5]) -> i64 {
    match e {
        Expr::Num(n) => *n,
        Expr::Var(i) => vars[*i as usize],
        Expr::Add(a, b) => (eval(a, vars) + eval(b, vars)) % 1000003,
        Expr::Mul(a, b) => (eval(a, vars) * eval(b, vars)) % 1000003,
    }
}

fn size(e: &Expr) -> i64 {
    match e {
        Expr::Num(_) | Expr::Var(_) => 1,
        Expr::Add(a, b) | Expr::Mul(a, b) => 1 + size(a) + size(b),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: i64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    if a[0] == "bst" {
        let n: i64 = if div > 1 { 1023 } else { 1048575 };
        let base = build(0, n);
        let mut cur = Rc::clone(&base);
        let mut s: i64 = 12345;
        for j in 0..(200000 / div) {
            s = (s * 1103515245 + 12345) % 2147483648;
            bump(&mut cur, s % n, j % 7 + 1);
        }
        let m = scale(&cur);
        println!("{}", total(&base) + 3 * total(&cur) + 7 * total(&m));
    } else {
        let depth = if div > 1 { 9 } else { 19 };
        let e = gen(1, depth);
        let vars = [3, 5, 7, 11, 13];
        let mut acc = 0;
        for round in 0..3 {
            let r = simplify(&e, round);
            acc += size(&r) + eval(&r, &vars);
        }
        println!("{}", acc + size(&e) + eval(&e, &vars));
    }
}
