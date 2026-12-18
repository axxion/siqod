// Class 8 (9.214), hand-tuned Rust: the same fixed tree in SSE2 on x86-64 (two `__m128d` accumulators, `mulpd` and `addpd`, no fused operation: the
// lanes are the four accumulators), the scalar form elsewhere. Same bits as the Siqod program.
#[inline(never)]
fn dot(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len();
    let y = &y[..n];
    let n4 = n - n % 4;
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::*;
        unsafe {
            let mut v0 = _mm_setzero_pd();
            let mut v1 = _mm_setzero_pd();
            let mut i = 0;
            while i < n4 {
                v0 = _mm_add_pd(v0, _mm_mul_pd(_mm_loadu_pd(x.as_ptr().add(i)), _mm_loadu_pd(y.as_ptr().add(i))));
                v1 = _mm_add_pd(v1, _mm_mul_pd(_mm_loadu_pd(x.as_ptr().add(i + 2)), _mm_loadu_pd(y.as_ptr().add(i + 2))));
                i += 4;
            }
            let mut l0 = [0.0f64; 2];
            let mut l1 = [0.0f64; 2];
            _mm_storeu_pd(l0.as_mut_ptr(), v0);
            _mm_storeu_pd(l1.as_mut_ptr(), v1);
            let mut a0 = l0[0];
            while i < n {
                a0 += x[i] * y[i];
                i += 1;
            }
            return (a0 + l0[1]) + (l1[0] + l1[1]);
        }
    }
    #[allow(unreachable_code)]
    {
        let (mut a0, mut a1, mut a2, mut a3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut i = 0;
        while i < n4 {
            a0 += x[i] * y[i];
            a1 += x[i + 1] * y[i + 1];
            a2 += x[i + 2] * y[i + 2];
            a3 += x[i + 3] * y[i + 3];
            i += 4;
        }
        while i < n {
            a0 += x[i] * y[i];
            i += 1;
        }
        (a0 + a1) + (a2 + a3)
    }
}

fn main() {
    let n = 1000000usize;
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let rounds = 100 / div;
    let mut x = vec![0.0f64; n];
    let mut y = vec![0.0f64; n];
    for i in 0..n {
        x[i] = ((i * 17 + 3) % 97) as f64 * 0.01;
        y[i] = ((i * 31 + 7) % 89) as f64 * 0.01;
    }
    let mut total = 0.0;
    for r in 0..rounds {
        x[r] += 1.0;
        total += dot(&x, &y);
    }
    println!("{}", total.to_bits() as i64);
}
