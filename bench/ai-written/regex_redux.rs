// Fixed-width regex subset used here: alternation, classes, literals.
fn compile(p: &str) -> Vec<Vec<[bool; 128]>> {
    p.split('|')
        .map(|alt| {
            let mut chars = alt.bytes();
            let mut terms = Vec::new();
            while let Some(c) = chars.next() {
                let mut set = [false; 128];
                if c == b'[' {
                    for b in chars.by_ref() {
                        if b == b']' {
                            break;
                        }
                        set[b as usize] = true
                    }
                } else {
                    set[c as usize] = true
                }
                terms.push(set)
            }
            terms
        })
        .collect()
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut seed = 42;
    let seq: Vec<_> = (0..n)
        .map(|_| {
            seed = (seed * 3877 + 29573) % 139968;
            b"acgt"[seed / 34992]
        })
        .collect();
    for p in [
        "agggtaaa|tttaccct",
        "[cgt]gggtaaa|tttaccc[acg]",
        "a[act]ggtaaa|tttacc[agt]t",
        "ag[act]gtaaa|tttac[agt]ct",
        "agg[act]taaa|ttta[agt]cct",
        "aggg[acg]aaa|ttt[cgt]ccct",
        "agggt[cgt]aa|tt[acg]accct",
        "agggta[cgt]a|t[acg]taccct",
        "agggtaa[cgt]|[acg]ttaccct",
    ] {
        let alternatives = compile(p);
        let mut i = 0;
        let mut total = 0;
        while i + 8 <= n {
            if alternatives
                .iter()
                .any(|alt| alt.iter().zip(&seq[i..]).all(|(set, c)| set[*c as usize]))
            {
                total += 1;
                i += 8
            } else {
                i += 1
            }
        }
        println!("{p} {total}")
    }
}
