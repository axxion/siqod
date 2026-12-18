// The lines `src/main.sq` prints for the levels and the visual order of the Rust crate unicode-bidi 0.3.18 (Unicode 16.0.0), run on the same
// pseudo-random sequences: the independent check of `unicode.bidi_levels` and `unicode.bidi_order` (6.6c4).
// Usage: oracle [quick] [dump TAG]   (the tag lines of `expected.txt`; `dump TAG` prints every answer of one pool)
use std::env;
use unicode_bidi::{bidi_class, BidiClass, BidiInfo, Level};

fn pool(spec: &str) -> Vec<u32> {
    let mut out = vec![];
    for part in spec.split(',') {
        let e: Vec<&str> = part.split('-').collect();
        let lo = u32::from_str_radix(e[0], 16).unwrap();
        let hi = if e.len() == 2 { u32::from_str_radix(e[1], 16).unwrap() } else { lo };
        for c in lo..=hi {
            out.push(c);
        }
    }
    out
}

fn rnd(s: &mut u64) -> u64 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 33) & 0x7fffffff
}

fn fnv(s: &str) -> i64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h as i64
}

fn seq_of(p: &[u32], seed: i64, max: u64) -> String {
    let mut s = seed as u64;
    let n = 1 + rnd(&mut s) % max;
    let mut out = String::new();
    for _ in 0..n {
        let k = (rnd(&mut s) % p.len() as u64) as usize;
        out.push(char::from_u32(p[k]).unwrap());
    }
    out
}

fn removed(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::BN | BidiClass::LRE | BidiClass::LRO | BidiClass::RLE | BidiClass::RLO | BidiClass::PDF)
}

fn join(v: &[usize]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

// levels of the characters X9 keeps / their visual order / the paragraph levels
fn answer(s: &str, dir: Option<Level>) -> String {
    let info = BidiInfo::new(s, dir);
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut index_at = vec![0usize; s.len() + 1];
    for (i, (b, _)) in chars.iter().enumerate() {
        index_at[*b] = i;
    }
    let mut lv = vec![];
    let mut order = vec![];
    let mut plv = vec![];
    for para in &info.paragraphs {
        plv.push(para.level.number() as usize);
        let line = para.range.clone();
        let lvls = info.reordered_levels_per_char(para, line.clone());
        // one level per character of the whole text: take the characters of this paragraph
        for (k, l) in lvls.iter().enumerate() {
            if line.contains(&chars[k].0) && !removed(chars[k].1) {
                lv.push(l.number() as usize);
            }
        }
        let (levels, runs) = info.visual_runs(para, line.clone());
        for run in runs {
            let level = levels[run.start];
            let mut part = vec![];
            for (b, c) in s[run.clone()].char_indices() {
                if !removed(c) {
                    part.push(index_at[run.start + b]);
                }
            }
            if level.is_rtl() {
                part.reverse();
            }
            order.extend(part);
        }
    }
    format!("{}/{}/{}", join(&lv), join(&order), join(&plv))
}

fn run(tag: &str, count: i64, per: i64, p: &[u32], seed0: i64, max: u64, dir: Option<Level>, dump: bool) {
    let mut parts = String::new();
    for i in 0..count {
        let s = seq_of(p, seed0 + i, max);
        let a = answer(&s, dir);
        if dump {
            let cps: Vec<String> = s.chars().map(|c| format!("{:X}", c as u32)).collect();
            println!("{} {}: {}", i, cps.join(" "), a);
        }
        parts.push_str(&a);
        parts.push('|');
        if (i + 1) % per == 0 {
            if !dump {
                println!("{} {} {}", tag, i / per, fnv(&parts));
            }
            parts.clear();
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() > 3 && args[1] == "one" {
        let s: String = args[3..].iter().map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap()).collect();
        let dir = match args[2].as_str() { "l" => Some(Level::ltr()), "r" => Some(Level::rtl()), _ => None };
        println!("{}", answer(&s, dir));
        return;
    }
    if args.len() > 1 && args[1] == "runs" {
        let mut prev = String::new();
        for cp in 0..0x110000u32 {
            if let Some(c) = char::from_u32(cp) {
                let k = format!("{:?}", bidi_class(c));
                if k != prev {
                    println!("{:X} {}", cp, k);
                    prev = k;
                }
            }
        }
        return;
    }
    let quick = args.iter().any(|a| a == "quick");
    let dump = args.iter().position(|a| a == "dump").map(|i| args[i + 1].clone());
    let n: i64 = if quick { 200 } else { 20000 };
    let per = n / 4;
    // The unassigned code points whose class the crate does not know (see `UNKNOWN` in src/main.sq): they are left out.
    let skip: std::collections::HashSet<u32> = pool("86B-86F,88F,892-896,2065,FDD0-FDEF,FFF0-FFF8,FFFE-FFFF,10D28-10D2F,10D3A-10D3F,10EC0-10EC1,10EC5-10EFB,10F5A-10F6F,1EC70,1ECB5-1ECBF,1ED00,1ED3E-1ED4F,1FFFE-1FFFF,2FFFE-2FFFF,3FFFE-3FFFF,4FFFE-4FFFF,5FFFE-5FFFF,6FFFE-6FFFF,7FFFE-7FFFF,8FFFE-8FFFF,9FFFE-9FFFF,AFFFE-AFFFF,BFFFE-BFFFF,CFFFE-CFFFF,DFFFE-E0000,E0002-E001F,E0080-E00FF,E01F0-E0FFF,EFFFE-EFFFF,FFFFE-FFFFF,10FFFE-10FFFF").into_iter().collect();
    for b in 0..17u32 {
        let mut parts = String::new();
        for cp in b * 65536..b * 65536 + 65536 {
            if cp % (if quick { 16 } else { 1 }) == 0 && !skip.contains(&cp) {
                if let Some(c) = char::from_u32(cp) {
                    parts.push_str(&format!("{:?}", bidi_class(c)));
                }
            }
        }
        println!("cls {} {}", b, fnv(&parts));
    }
    // every class: L R AL EN ES ET AN CS NSM BN B S WS ON and the brackets. The long pool has no brackets: unicode-bidi 0.3.18 looks for the
    // strong type before an opening bracket (N0) only in its own level run, not in its isolating run sequence (`a א RLI ا PDI ( 1 )` with
    // the paragraph left to right: UAX #9, ICU and Chrome make the brackets right to left, the crate left to right).
    let plain = "61,62,5D0,5D1,627,628,31,32,2B,2D,24,25,661,662,2C,2E,3A,300,5B0,AD,A,2029,85,200E,200F,61C,2028,9,1F,20,21,22,26,28,29,5B,5D,7B,7D,AB,BB,2329,232A,3008,3009";
    let marks = "202A,202B,202C,202D,202E,2066,2067,2068,2069";
    let all = format!("{},{}", plain, marks);
    let tags: Vec<(&str, String, i64, u64)> = vec![
        ("plain", plain.to_string(), 100, 12),
        ("all", all.clone(), 200, 14),
        ("marks", format!("61,5D0,627,31,661,20,28,29,{},{},{}", marks, marks, marks), 300, 16),
        ("deep", "202A,202B,202D,202E,2066,2067,2068,61,5D0,31,2069,202C".to_string(), 400, 600),
        ("brk", "28,28,28,29,5B,5D,61,5D0,31,20,300,2329,3009,232A,3008".to_string(), 500, 180),
        ("long", "61,62,5D0,5D1,627,628,31,32,2B,2D,24,25,661,662,2C,2E,3A,300,5B0,AD,A,2029,85,200E,200F,61C,2028,9,1F,20,21,22,26,202A,202B,202C,202D,202E,2066,2067,2068,2069".to_string(), 600, 300),
    ];
    for (tag, spec, seed, max) in tags {
        let p = pool(&spec);
        for (dn, dir) in [("a", None), ("l", Some(Level::ltr())), ("r", Some(Level::rtl()))] {
            let t = format!("{}_{}", tag, dn);
            let d = dump.as_deref() == Some(t.as_str());
            if dump.is_some() && !d {
                continue;
            }
            run(&t, n, per, &p, seed * 1000, max, dir, d);
        }
    }
}
