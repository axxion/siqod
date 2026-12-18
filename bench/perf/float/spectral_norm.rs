#[inline(always)]
fn a_val(i: usize, j: usize) -> f64 {
    let s = i + j;
    1.0 / ((s * (s + 1) / 2 + i + 1) as f64)
}

#[inline(never)]
fn mult_av(v: &[f64], out: &mut [f64]) {
    let n = v.len();
    for i in 0..n {
        let mut sum = 0.0;
        for j in 0..n {
            sum += a_val(i, j) * v[j];
        }
        out[i] = sum;
    }
}

#[inline(never)]
fn mult_atv(v: &[f64], out: &mut [f64]) {
    let n = v.len();
    for i in 0..n {
        let mut sum = 0.0;
        for j in 0..n {
            sum += a_val(j, i) * v[j];
        }
        out[i] = sum;
    }
}

fn main() {
    let n = std::hint::black_box(2000);
    let mut u = vec![1.0; n];
    let mut v = vec![0.0; n];
    let mut tmp = vec![0.0; n];
    for _ in 0..10 {
        mult_av(&u, &mut tmp);
        mult_atv(&tmp, &mut v);
        mult_av(&v, &mut tmp);
        mult_atv(&tmp, &mut u);
    }
    let mut v_bv = 0.0;
    let mut vv = 0.0;
    for i in 0..n {
        v_bv += u[i] * v[i];
        vv += v[i] * v[i];
    }
    let ans = (v_bv / vv).sqrt();
    println!("{}", ans.to_bits() as i64);
}
