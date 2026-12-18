fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut p: Vec<_> = (0..n).collect();
    let mut c = p.clone();
    let (mut sign, mut total, mut best) = (1, 0, 0);
    loop {
        let mut q = p.clone();
        let mut f = 0;
        while q[0] > 0 {
            let end = q[0];
            q[..=end].reverse();
            f += 1
        }
        total += sign * f;
        best = best.max(f);
        sign = -sign;
        let mut k = 1;
        while k < n {
            p[..=k].rotate_left(1);
            if c[k] > 0 {
                c[k] -= 1;
                break;
            }
            c[k] = k;
            k += 1
        }
        if k == n {
            break;
        }
    }
    println!("{total}\n{best}")
}
