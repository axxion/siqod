// The same analysis as logscan.sq by hand, with the standard library only (no regex crate is available): the three patterns are matched by
// small functions that follow the same rules, so the output is the same byte for byte. It is the floor a pattern engine is measured against,
// not a regex engine: a regex library does more work per line than this.
use std::collections::HashMap;
use std::io::{BufRead, BufReader};

// `[^ ]+` from `i`: the end of a run of at least one byte that is not a space, or None.
fn token(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i;
    while j < b.len() && b[j] != b' ' {
        j += 1;
    }
    if j > i { Some(j) } else { None }
}

fn lit(b: &[u8], i: usize, s: &[u8]) -> Option<usize> {
    if b.len() >= i + s.len() && &b[i..i + s.len()] == s { Some(i + s.len()) } else { None }
}

// ^([^ ]+) [^ ]+ [^ ]+ \[[^]]+\] "[^"]*" ([0-9]+) [^ ]+ "[^"]*" "[^"]*"   -> (ip, status)
fn web(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let e = token(b, 0)?;
    let ip = &b[..e];
    let i = lit(b, e, b" ")?;
    let i = token(b, i)?;
    let i = lit(b, i, b" ")?;
    let i = token(b, i)?;
    let i = lit(b, i, b" [")?;
    let mut j = i;
    while j < b.len() && b[j] != b']' {
        j += 1;
    }
    if j == i {
        return None;
    }
    let i = lit(b, j, b"] \"")?;
    let mut j = i;
    while j < b.len() && b[j] != b'"' {
        j += 1;
    }
    let i = lit(b, j, b"\" ")?;
    let mut j = i;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    if j == i {
        return None;
    }
    let status = &b[i..j];
    let i = lit(b, j, b" ")?;
    let i = token(b, i)?;
    let i = lit(b, i, b" \"")?;
    let mut j = i;
    while j < b.len() && b[j] != b'"' {
        j += 1;
    }
    let i = lit(b, j, b"\" \"")?;
    let mut j = i;
    while j < b.len() && b[j] != b'"' {
        j += 1;
    }
    lit(b, j, b"\"")?;
    Some((ip, status))
}

// ^[0-9-]+T[^ ]+ ip=([^ ]+) status=([0-9]+)   -> (ip, status)
fn app(b: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut i = 0;
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'-') {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    // [0-9-]+ gives back bytes until a T follows: the run holds no T, so it is the byte right after
    let i = lit(b, i, b"T")?;
    let i = token(b, i)?;
    let i = lit(b, i, b" ip=")?;
    let e = token(b, i)?;
    let ip = &b[i..e];
    let i = lit(b, e, b" status=")?;
    let mut j = i;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    if j == i {
        return None;
    }
    Some((ip, &b[i..j]))
}

// ([0-9]+)ms$   -> the digits
fn ms(b: &[u8]) -> Option<u64> {
    if b.len() < 3 || &b[b.len() - 2..] != b"ms" {
        return None;
    }
    let end = b.len() - 2;
    let mut i = end;
    while i > 0 && b[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == end {
        return None;
    }
    std::str::from_utf8(&b[i..end]).ok()?.parse().ok()
}

fn rank(h: &HashMap<u64, u64>, total: u64, p: u64) -> i64 {
    let mut keys: Vec<u64> = h.keys().copied().collect();
    keys.sort();
    let mut need = ((total * p + 99) / 100) as i64;
    for k in keys {
        need -= h[&k] as i64;
        if need <= 0 {
            return k as i64;
        }
    }
    -1
}

fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let mut rd = BufReader::new(std::fs::File::open(path).unwrap());
    let mut ips: HashMap<Vec<u8>, i64> = HashMap::new();
    let mut codes: HashMap<u64, u64> = HashMap::new();
    let mut lat: HashMap<u64, u64> = HashMap::new();
    let (mut lines, mut seen, mut timed) = (0u64, 0u64, 0u64);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if rd.read_until(b'\n', &mut buf).unwrap() == 0 {
            break;
        }
        if buf.last() == Some(&b'\n') {
            buf.pop();
        }
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
        lines += 1;
        let hit = web(&buf).or_else(|| app(&buf));
        if let Some((ip, status)) = hit {
            seen += 1;
            *ips.entry(ip.to_vec()).or_insert(0) += 1;
            *codes.entry(std::str::from_utf8(status).unwrap().parse().unwrap()).or_insert(0) += 1;
            if let Some(v) = ms(&buf) {
                *lat.entry(v).or_insert(0) += 1;
                timed += 1;
            }
        }
    }
    let mut top: Vec<(i64, Vec<u8>)> = ips.into_iter().map(|(ip, c)| (-c, ip)).collect();
    top.sort();
    println!("lines={lines} matched={seen} timed={timed}");
    for (c, ip) in top.iter().take(10) {
        println!("ip {} {}", String::from_utf8_lossy(ip), -c);
    }
    let mut cs: Vec<u64> = codes.keys().copied().collect();
    cs.sort();
    for c in cs {
        println!("status {} {}", c, codes[&c]);
    }
    print!("p50={} p95={}\n", rank(&lat, timed, 50), rank(&lat, timed, 95));
}
