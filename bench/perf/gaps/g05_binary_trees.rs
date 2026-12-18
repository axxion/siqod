// g05_binary_trees.rs: binary-trees allocation/deallocation benchmark (Box<Node>, depth 15)
enum Node {
    Leaf,
    Branch(Box<Node>, Box<Node>),
}

fn make_tree(d: u32) -> Node {
    if d == 0 { return Node::Leaf; }
    Node::Branch(Box::new(make_tree(d - 1)), Box::new(make_tree(d - 1)))
}

fn check_tree(n: &Node) -> i64 {
    match n {
        Node::Leaf => 1,
        Node::Branch(l, r) => 1 + check_tree(l) + check_tree(r),
    }
}

fn main() {
    let div: i64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let max_d: u32 = if div > 1 { 10 } else { 15 };
    let stretch = check_tree(&make_tree(max_d + 1));
    let long_lived = make_tree(max_d);
    let mut acc = stretch;
    let mut d = 4;
    while d <= max_d {
        let iters = 1usize << (max_d - d + 4);
        let mut c = 0i64;
        for _ in 0..iters {
            c += check_tree(&make_tree(d));
        }
        acc += c;
        d += 2;
    }
    acc += check_tree(&long_lived);
    println!("{}", acc);
}
