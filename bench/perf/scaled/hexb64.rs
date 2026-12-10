fn main() {
    let n = 4194304;
    let mut data = vec![0u8; n];
    let mut x = 12345u64;
    for i in 0..n {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        data[i] = ((x >> 33) & 255) as u8;
    }
    let digits = b"0123456789abcdef";
    let mut h = Vec::with_capacity(2 * n);
    for &b in &data {
        h.push(digits[(b >> 4) as usize]);
        h.push(digits[(b & 15) as usize]);
    }
    let abc = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut b64 = Vec::with_capacity(n / 3 * 4 + 4);
    let mut i = 0;
    while i + 2 < n {
        let w = ((data[i] as usize) << 16) | ((data[i + 1] as usize) << 8) | data[i + 2] as usize;
        b64.push(abc[(w >> 18) & 63]);
        b64.push(abc[(w >> 12) & 63]);
        b64.push(abc[(w >> 6) & 63]);
        b64.push(abc[w & 63]);
        i += 3;
    }
    if n - i == 1 {
        let w = (data[i] as usize) << 16;
        b64.push(abc[(w >> 18) & 63]);
        b64.push(abc[(w >> 12) & 63]);
        b64.push(b'=');
        b64.push(b'=');
    } else if n - i == 2 {
        let w = ((data[i] as usize) << 16) | ((data[i + 1] as usize) << 8);
        b64.push(abc[(w >> 18) & 63]);
        b64.push(abc[(w >> 12) & 63]);
        b64.push(abc[(w >> 6) & 63]);
        b64.push(b'=');
    }
    let mut back = Vec::with_capacity(n);
    let (mut acc, mut bits) = (0usize, 0);
    for &c in &b64 {
        let v = match c {
            b'A'..=b'Z' => c - 65,
            b'a'..=b'z' => c - 71,
            b'0'..=b'9' => c + 4,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        } as usize;
        acc = ((acc << 6) | v) & 16777215;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            back.push(((acc >> bits) & 255) as u8);
        }
    }
    println!("{}", h.len());
    println!("{}", b64.len());
    println!("{}", back.len());
    println!("{}", h[12345] as usize + b64[54321] as usize + back[777] as usize);
}
