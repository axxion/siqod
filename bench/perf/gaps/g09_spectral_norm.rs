// g09_spectral_norm.rs: Benchmarks Game spectral-norm (N = 1000, 10 iterations)
#[inline(always)]
fn a_val(i: usize, j: usize) -> f64 {
    1.0 / (((i + j) * (i + j + 1)) / 2 + i + 1) as f64
}

fn mul_av(v: &[f64], av: &mut [f64]) {
    let n = v.len();
    for i in 0..n {
        let mut s = 0.0;
        for j in 0..n {
            s += a_val(i, j) * v[j];
        }
        av[i] = s;
    }
}

fn mul_atv(v: &[f64], atv: &mut [f64]) {
    let n = v.len();
    for i in 0..n {
        let mut s = 0.0;
        for j in 0..n {
            s += a_val(j, i) * v[j];
        }
        atv[i] = s;
    }
}

fn mul_atav(v: &[f64], tmp: &mut [f64], out: &mut [f64]) {
    mul_av(v, tmp);
    mul_atv(tmp, out);
}

fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = if div > 1 { 100 } else { 1000 };
    let mut u = vec![1.0f64; n];
    let mut v = vec![0.0f64; n];
    let mut tmp = vec![0.0f64; n];
    for _ in 0..10 {
        mul_atav(&u, &mut tmp, &mut v);
        mul_atav(&v, &mut tmp, &mut u);
    }
    let mut vbv = 0.0;
    let mut vv = 0.0;
    for i in 0..n {
        vbv += u[i] * v[i];
        vv += v[i] * v[i];
    }
    println!("{:.9}", (vbv / vv).sqrt());
}
