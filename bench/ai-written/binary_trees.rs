enum Tree {
    Leaf,
    Branch(Box<Tree>, Box<Tree>),
}
fn make(d: usize) -> Tree {
    if d == 0 {
        Tree::Leaf
    } else {
        Tree::Branch(Box::new(make(d - 1)), Box::new(make(d - 1)))
    }
}
fn check(t: &Tree) -> usize {
    match t {
        Tree::Leaf => 1,
        Tree::Branch(l, r) => 1 + check(l) + check(r),
    }
}
fn main() {
    let m = std::env::args()
        .nth(1)
        .unwrap()
        .parse::<usize>()
        .unwrap()
        .max(6);
    println!(
        "stretch tree of depth {} check: {}",
        m + 1,
        check(&make(m + 1))
    );
    let long = make(m);
    for d in (4..=m).step_by(2) {
        let count = 1usize << (m - d + 4);
        let sum: usize = (0..count).map(|_| check(&make(d))).sum();
        println!("{count} trees of depth {d} check: {sum}")
    }
    println!("long lived tree of depth {m} check: {}", check(&long))
}
