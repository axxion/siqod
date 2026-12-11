// Class 4 (9.183), hand-tuned Rust: arenas. bst: nodes in a `Vec`, 32-bit child indices; a node made after the first
// version (index at or above the watermark) belongs to the second version alone and is changed in place, an older one is copied
// (what `Rc::make_mut` does, without counts). ast: the expression in an arena, `simplify` appends the result to a second arena.
const NIL: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct N {
    l: u32,
    r: u32,
    key: u32,
    v: i64,
}

fn build(a: &mut Vec<N>, lo: i64, hi: i64) -> u32 {
    if lo >= hi {
        return NIL;
    }
    let m = (lo + hi) / 2;
    let l = build(a, lo, m);
    let r = build(a, m + 1, hi);
    a.push(N { l, r, key: m as u32, v: m % 1000 });
    (a.len() - 1) as u32
}

fn bump(a: &mut Vec<N>, t: u32, k: u32, d: i64, wm: u32) -> u32 {
    if t == NIL {
        return NIL;
    }
    let idx = if t >= wm {
        t
    } else {
        let n = a[t as usize];
        a.push(n);
        (a.len() - 1) as u32
    };
    let n = a[idx as usize];
    if k < n.key {
        let c = bump(a, n.l, k, d, wm);
        a[idx as usize].l = c;
    } else if k > n.key {
        let c = bump(a, n.r, k, d, wm);
        a[idx as usize].r = c;
    } else {
        a[idx as usize].v += d;
    }
    idx
}

fn scale(a: &mut Vec<N>, t: u32) -> u32 {
    if t == NIL {
        return NIL;
    }
    let n = a[t as usize];
    let l = scale(a, n.l);
    let r = scale(a, n.r);
    a.push(N { l, r, key: n.key, v: (n.v * 3 + n.key as i64) % 1000003 });
    (a.len() - 1) as u32
}

fn total(a: &[N], t: u32) -> i64 {
    if t == NIL {
        return 0;
    }
    let n = a[t as usize];
    total(a, n.l) + n.v + total(a, n.r)
}

// ast: kind 0 Num(val), 1 Var(val), 2 Add(a, b), 3 Mul(a, b)
#[derive(Clone, Copy)]
struct E {
    kind: u8,
    a: u32,
    b: u32,
    val: i64,
}

fn hash(id: i64) -> i64 {
    (((id * 40503 + 12345) * 69069) % 2147483647) >> 5
}

fn gen(out: &mut Vec<E>, id: i64, d: i64) -> u32 {
    let h = hash(id);
    let e = if d == 0 {
        if h % 3 == 0 { E { kind: 1, a: 0, b: 0, val: h % 5 } } else { E { kind: 0, a: 0, b: 0, val: h % 4 } }
    } else {
        let a = gen(out, 2 * id, d - 1);
        let b = gen(out, 2 * id + 1, d - 1);
        E { kind: if h % 2 == 0 { 2 } else { 3 }, a, b, val: 0 }
    };
    out.push(e);
    (out.len() - 1) as u32
}

fn num(out: &mut Vec<E>, v: i64) -> u32 {
    out.push(E { kind: 0, a: 0, b: 0, val: v });
    (out.len() - 1) as u32
}

fn simplify(src: &[E], out: &mut Vec<E>, id: u32, round: i64) -> u32 {
    let e = src[id as usize];
    match e.kind {
        0 => num(out, e.val),
        1 => {
            if e.val == round % 5 {
                num(out, 1 + round % 3)
            } else {
                out.push(e);
                (out.len() - 1) as u32
            }
        }
        k => {
            let x = simplify(src, out, e.a, round);
            let y = simplify(src, out, e.b, round);
            let (ex, ey) = (out[x as usize], out[y as usize]);
            let xn = ex.kind == 0;
            let yn = ey.kind == 0;
            if k == 2 {
                if xn && yn {
                    return num(out, (ex.val + ey.val) % 1000003);
                }
                if xn && ex.val == 0 {
                    return y;
                }
                if yn && ey.val == 0 {
                    return x;
                }
            } else {
                if xn && yn {
                    return num(out, (ex.val * ey.val) % 1000003);
                }
                if (xn && ex.val == 0) || (yn && ey.val == 0) {
                    return num(out, 0);
                }
                if xn && ex.val == 1 {
                    return y;
                }
                if yn && ey.val == 1 {
                    return x;
                }
            }
            out.push(E { kind: k, a: x, b: y, val: 0 });
            (out.len() - 1) as u32
        }
    }
}

fn eval(a: &[E], id: u32, vars: &[i64; 5]) -> i64 {
    let e = a[id as usize];
    match e.kind {
        0 => e.val,
        1 => vars[e.val as usize],
        2 => (eval(a, e.a, vars) + eval(a, e.b, vars)) % 1000003,
        _ => (eval(a, e.a, vars) * eval(a, e.b, vars)) % 1000003,
    }
}

fn size(a: &[E], id: u32) -> i64 {
    let e = a[id as usize];
    if e.kind < 2 { 1 } else { 1 + size(a, e.a) + size(a, e.b) }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let div: i64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    if args[0] == "bst" {
        let n: i64 = if div > 1 { 1023 } else { 1048575 };
        let mut a: Vec<N> = Vec::with_capacity(n as usize * 6);
        let base = build(&mut a, 0, n);
        let wm = a.len() as u32;
        let mut cur = base;
        let mut s: i64 = 12345;
        for j in 0..(200000 / div) {
            s = (s * 1103515245 + 12345) % 2147483648;
            cur = bump(&mut a, cur, (s % n) as u32, j % 7 + 1, wm);
        }
        let m = scale(&mut a, cur);
        println!("{}", total(&a, base) + 3 * total(&a, cur) + 7 * total(&a, m));
    } else {
        let depth = if div > 1 { 9 } else { 19 };
        let mut src: Vec<E> = Vec::new();
        let root = gen(&mut src, 1, depth);
        let vars = [3, 5, 7, 11, 13];
        let mut acc = 0;
        for round in 0..3 {
            let mut out: Vec<E> = Vec::with_capacity(src.len());
            let r = simplify(&src, &mut out, root, round);
            acc += size(&out, r) + eval(&out, r, &vars);
        }
        println!("{}", acc + size(&src, root) + eval(&src, root, &vars));
    }
}
