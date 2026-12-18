// The lines `src/main.sq` prints for the word, sentence and line breaks of the Rust crates unicode-segmentation 1.13.3 (Unicode 17.0.0) and
// unicode-linebreak 0.1.5 (Unicode 15.0.0), run on the same pseudo-random sequences: the independent check of the rules of `std.unicode`
// (6.6c1). The crates know nothing of the rules that Unicode 15.1 added to UAX #14, so only the pools of text without them are run here.
// Usage: oracle [quick]   (the tag lines of `expected.txt`: sword ssent sline_gen)
use std::env;
use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;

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

struct R(u64);
impl R {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) & 0x7fffffff
    }
}

fn fnv(s: &str) -> i64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h as i64
}

fn sizes_of(segs: Vec<&str>) -> String {
    let mut out = String::new();
    for g in segs {
        out.push_str(&format!("{},", g.chars().count()));
    }
    out
}

fn line_segs(s: &str) -> Vec<&str> {
    let mut v = vec![];
    let mut at = 0;
    for (i, _) in linebreaks(s) {
        v.push(&s[at..i]);
        at = i;
    }
    if at < s.len() {
        v.push(&s[at..]);
    }
    v
}

fn seq_of(p: &[u32], seed: i64, max: u64) -> String {
    let mut r = R(seed as u64);
    let n = 1 + r.next() % max;
    let mut s = String::new();
    for _ in 0..n {
        s.push(char::from_u32(p[(r.next() % p.len() as u64) as usize]).unwrap());
    }
    s
}

fn seqs(tag: &str, count: i64, per: i64, pool: &[u32], seed0: i64, max: u64, answer: &dyn Fn(&str) -> String) {
    let mut parts = String::new();
    for i in 0..count {
        parts.push_str(&answer(&seq_of(pool, seed0 + i, max)));
        parts.push('|');
        if (i + 1) % per == 0 {
            println!("{} {} {}", tag, i / per, fnv(&parts));
            parts.clear();
        }
    }
}

fn main() {
    let quick = env::args().any(|a| a == "quick");
    let nseq: i64 = if quick { 1000 } else { 20000 };
    let per = nseq / 4;
    let wpool = pool("61,62,5D0,5D1,E9,31,32,20,2E,2C,3A,27,22,5F,2D,30A2,30A4,301,200D,1F1E6-1F1E9,AD,D,A,B,85,1F600,2019,3B,FF0C,2018,2F,203F,2024,66C,66B,2044,FE13,FF1A,2D0,B7,2E2F,FE55");
    seqs("sword", nseq, per, &wpool, 15000, 9, &|s| sizes_of(s.split_word_bounds().collect()));
    let spool = pool("61,62,41,42,31,32,2E,3F,21,20,22,27,29,28,2C,3A,D,A,85,2029,301,AD,5D0,3002,FF0E,2026,AB,BB,2018,2019,203C,E9,C9,2D,3B,55B,2024,A0,3000,1680,5F,2E2E,589,61C,200B");
    seqs("ssent", nseq, per, &spool, 19000, 12, &|s| sizes_of(s.split_sentence_bounds().collect()));
    let lgen = pool("61,41,20,28,29,5B,5D,A0,200B,200D,2060,301,D,A,85,2028,B,C,3042,4E00,3001,3002,AC00,1100,1161,11A8,1F600,1F3FB,1F1E6-1F1E8,2014,F0B,E01,E33,915,94D,93E,25CC,3C3,2026,3F,21,7C,A7,A9,FE0F,1F468,E0100,AD,2E80,FF5E,F3C,F3D");
    seqs("sline_gen", nseq, per, &lgen, 23000, 10, &|s| sizes_of(line_segs(s)));
}
