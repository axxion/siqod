// Struct array traversal summing values of records matching a flag predicate.
use std::hint::black_box;

pub struct Record {
    pub id: i64,
    pub key: i64,
    pub val: i64,
    pub flag: i64,
}

#[inline(never)]
pub fn kernel(rs: &[Record]) -> i64 {
    let mut acc: i64 = 0;
    for i in 0..rs.len() {
        if rs[i].flag != 0 {
            acc += rs[i].val * 3 + rs[i].key;
        }
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut rs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        rs.push(Record { id: i, key: (i * 13) % 97, val: (i * 29) % 83, flag: i & 1 });
    }
    println!("{}", kernel(black_box(&rs)));
}
