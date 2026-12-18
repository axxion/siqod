fn sha(mut msg: Vec<u8>) -> String {
    // Fractional cube roots of the first 64 primes.
    let k: [u32; 64] = [
        1116352408, 1899447441, 3049323471, 3921009573, 961987163, 1508970993, 2453635748,
        2870763221, 3624381080, 310598401, 607225278, 1426881987, 1925078388, 2162078206,
        2614888103, 3248222580, 3835390401, 4022224774, 264347078, 604807628, 770255983,
        1249150122, 1555081692, 1996064986, 2554220882, 2821834349, 2952996808, 3210313671,
        3336571891, 3584528711, 113926993, 338241895, 666307205, 773529912, 1294757372, 1396182291,
        1695183700, 1986661051, 2177026350, 2456956037, 2730485921, 2820302411, 3259730800,
        3345764771, 3516065817, 3600352804, 4094571909, 275423344, 430227734, 506948616, 659060556,
        883997877, 958139571, 1322822218, 1537002063, 1747873779, 1955562222, 2024104815,
        2227730452, 2361852424, 2428436474, 2756734187, 3204031479, 3329325298,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bits = msg.len() as u64 * 8;
    msg.push(128);
    while msg.len() % 64 != 56 {
        msg.push(0)
    }
    msg.extend(bits.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }
        for j in 16..64 {
            let x = w[j - 15];
            let y = w[j - 2];
            w[j] = w[j - 16]
                .wrapping_add(x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3))
                .wrapping_add(w[j - 7])
                .wrapping_add(y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10))
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for j in 0..64 {
            let t = h
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(k[j])
                .wrapping_add(w[j]);
            let z = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                .wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (a, b, c, d, e, f, g, h) = (t.wrapping_add(z), a, b, c, d.wrapping_add(t), e, f, g)
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v)
        }
    }
    state.iter().map(|s| format!("{s:08x}")).collect()
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut bytes = Vec::new();
    let mut count = 0usize;
    for y in 0..n {
        let ci = 2. * y as f64 / n as f64 - 1.;
        let mut bits = 0u8;
        for x in 0..n {
            let cr = 2. * x as f64 / n as f64 - 1.5;
            let (mut r, mut i, mut bit) = (0., 0., 1);
            for _ in 0..50 {
                (r, i) = (r * r - i * i + cr, 2. * r * i + ci);
                if r * r + i * i > 4. {
                    bit = 0;
                    break;
                }
            }
            count += bit as usize;
            bits = bits * 2 + bit;
            if x % 8 == 7 {
                bytes.push(bits);
                bits = 0
            }
        }
        if n % 8 != 0 {
            bytes.push(bits << (8 - n % 8))
        }
    }
    println!("{}\n{count}", sha(bytes))
}
