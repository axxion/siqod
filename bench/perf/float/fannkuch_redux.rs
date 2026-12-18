#[inline(never)]
fn fannkuch(n: usize) -> (i64, i64) {
    let mut perm = vec![0usize; n];
    let mut perm1: Vec<usize> = (0..n).collect();
    let mut count = vec![0usize; n];
    let mut max_flips: i64 = 0;
    let mut checksum: i64 = 0;
    let mut perm_count: usize = 0;
    let mut r = n;
    loop {
        while r != 1 {
            count[r - 1] = r;
            r -= 1;
        }
        for i in 0..n {
            perm[i] = perm1[i];
        }
        let mut flips: i64 = 0;
        while perm[0] != 0 {
            let k = perm[0];
            let half = (k + 1) / 2;
            for i in 0..half {
                perm.swap(i, k - i);
            }
            flips += 1;
        }
        if flips > max_flips {
            max_flips = flips;
        }
        if (perm_count & 1) == 0 {
            checksum += flips;
        } else {
            checksum -= flips;
        }
        loop {
            if r == n {
                return (checksum, max_flips);
            }
            let p0 = perm1[0];
            for i in 0..r {
                perm1[i] = perm1[i + 1];
            }
            perm1[r] = p0;
            count[r] -= 1;
            if count[r] > 0 {
                break;
            }
            r += 1;
        }
        perm_count += 1;
    }
}

fn main() {
    let (chk, mf) = fannkuch(std::hint::black_box(10));
    println!("{} {}", chk, mf);
}
