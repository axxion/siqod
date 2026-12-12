// 9.209: the Rust twin of matmul_f64_tile.sq `packed`: a 4 x 4 register tile of eight SSE2 accumulators (core::arch, no FMA,
// no feature flag), k blocks of 128 with c reloaded per block, packed A and B panels. Each element of C adds its products in
// the order of k, so the bits equal the plain loop's. `plain` is the i-k-j loop. n must be a multiple of 4.
use std::arch::x86_64::*;

fn fill(n: usize, m: usize, add: usize, mul: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let v = ((i * mul + add) % m) as f64 * 0.01;
            let s = if i % 3 == 0 { -v } else { v };
            if i % 5 == 0 { s * 1048576.0 } else { s }
        })
        .collect()
}

#[inline(never)]
fn plain(n: usize, a: &[f64], b: &[f64], c: &mut [f64]) {
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            for j in 0..n {
                c[i * n + j] += aik * b[k * n + j];
            }
        }
    }
}

#[inline(never)]
fn packed(n: usize, kb: usize, a: &[f64], b: &[f64], c: &mut [f64]) {
    let mut pa = vec![0.0f64; n * kb];
    let mut pb = vec![0.0f64; kb * 4];
    let mut k0 = 0;
    while k0 < n {
        let len = kb.min(n - k0);
        for i in (0..n).step_by(4) {
            let base = (i / 4) * kb * 4;
            for k in 0..len {
                for r in 0..4 {
                    pa[base + k * 4 + r] = a[(i + r) * n + k0 + k];
                }
            }
        }
        for j in (0..n).step_by(4) {
            for k in 0..len {
                for q in 0..4 {
                    pb[k * 4 + q] = b[(k0 + k) * n + j + q];
                }
            }
            for i in (0..n).step_by(4) {
                let base = (i / 4) * kb * 4;
                unsafe {
                    let cp = c.as_mut_ptr();
                    let l = |r: usize, h: usize| _mm_loadu_pd(cp.add((i + r) * n + j + 2 * h));
                    let (mut c00, mut c01, mut c10, mut c11) = (l(0, 0), l(0, 1), l(1, 0), l(1, 1));
                    let (mut c20, mut c21, mut c30, mut c31) = (l(2, 0), l(2, 1), l(3, 0), l(3, 1));
                    let ap = pa.as_ptr().add(base);
                    let bp = pb.as_ptr();
                    for p in 0..len {
                        let b0 = _mm_loadu_pd(bp.add(p * 4));
                        let b1 = _mm_loadu_pd(bp.add(p * 4 + 2));
                        let s0 = _mm_set1_pd(*ap.add(p * 4));
                        c00 = _mm_add_pd(c00, _mm_mul_pd(s0, b0));
                        c01 = _mm_add_pd(c01, _mm_mul_pd(s0, b1));
                        let s1 = _mm_set1_pd(*ap.add(p * 4 + 1));
                        c10 = _mm_add_pd(c10, _mm_mul_pd(s1, b0));
                        c11 = _mm_add_pd(c11, _mm_mul_pd(s1, b1));
                        let s2 = _mm_set1_pd(*ap.add(p * 4 + 2));
                        c20 = _mm_add_pd(c20, _mm_mul_pd(s2, b0));
                        c21 = _mm_add_pd(c21, _mm_mul_pd(s2, b1));
                        let s3 = _mm_set1_pd(*ap.add(p * 4 + 3));
                        c30 = _mm_add_pd(c30, _mm_mul_pd(s3, b0));
                        c31 = _mm_add_pd(c31, _mm_mul_pd(s3, b1));
                    }
                    let st = |r: usize, h: usize, v: __m128d| _mm_storeu_pd(cp.add((i + r) * n + j + 2 * h), v);
                    st(0, 0, c00);
                    st(0, 1, c01);
                    st(1, 0, c10);
                    st(1, 1, c11);
                    st(2, 0, c20);
                    st(2, 1, c21);
                    st(3, 0, c30);
                    st(3, 1, c31);
                }
            }
        }
        k0 += kb;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let v = args.get(1).map(|s| s.as_str()).unwrap_or("packed").to_string();
    let n: usize = std::hint::black_box(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(512));
    let a = fill(n * n, 97, 3, 17);
    let b = fill(n * n, 89, 7, 31);
    let mut c = vec![0.0f64; n * n];
    if v == "plain" {
        plain(n, &a, &b, &mut c);
    } else {
        packed(n, 128, &a, &b, &mut c);
    }
    let mut sum = 0.0;
    for &x in &c {
        sum += x;
    }
    println!("{}", sum.to_bits() as i64);
}
