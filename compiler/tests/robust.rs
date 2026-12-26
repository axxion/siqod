//! Robustness: broken programs get diagnostics, never a crash.
//!
//! The reference solutions are mutated at the token level (a token dropped, doubled,
//! swapped with its neighbour or replaced, a line dropped), and the compiler must still
//! answer: no trap in the parser, the checker or the lowering (`siq sir` runs all of them and
//! ends with status 0 or 1), and the formatter must keep the token sequence of whatever it
//! accepts (`siq fmtdump` and `siq lex`).

mod common;

use std::path::Path;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const POOL: &[&str] = &["(", ")", "{", "}", "[", "]", ",", ".", "=", "==", "->", "=>", "|", "-", "*", "fn", "let", "var", "if", "else", "match", "for", "in", "while", "return", "struct", "0", "1.5", "\"x\"", "'c'", "x", "Str", "Int", ":", "!", "?", "..", "@", "comptime", "pub", "use"];

/// The tokens of the file `name` in `dir` as `siq lex` prints them (`T Kind lo hi text`): their byte spans,
/// without line breaks and the end.
fn spans(dir: &Path, name: &str) -> Vec<(usize, usize)> {
    let o = common::siq_in(dir, &["lex", name]);
    assert_eq!(o.status, 0, "`siq lex` failed:\n{}", o.stderr);
    o.stdout
        .lines()
        .filter_map(|l| {
            let mut w = l.strip_prefix("T ")?.splitn(4, ' ');
            let kind = w.next()?;
            let (lo, hi) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?);
            (kind != "Newline" && kind != "Eof").then_some((lo, hi))
        })
        .collect()
}

fn mutate(dir: &Path, src: &str, rng: &mut Rng) -> String {
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let toks = spans(dir, "m.sq");
    if toks.is_empty() {
        return src.to_string();
    }
    let i = rng.below(toks.len());
    let (lo, hi) = toks[i];
    match rng.below(5) {
        0 => format!("{}{}", &src[..lo], &src[hi..]),
        1 => format!("{}{} {}", &src[..hi], &src[lo..hi], &src[hi..]),
        2 if i + 1 < toks.len() => {
            let (lo2, hi2) = toks[i + 1];
            format!("{}{} {}{}", &src[..lo], &src[lo2..hi2], &src[lo..hi], &src[hi2..])
        }
        3 => format!("{}{}{}", &src[..lo], POOL[rng.below(POOL.len())], &src[hi..]),
        _ => {
            // Drop the line holding the token.
            let start = src[..lo].rfind('\n').map_or(0, |p| p + 1);
            let end = src[hi..].find('\n').map_or(src.len(), |p| hi + p + 1);
            format!("{}{}", &src[..start], &src[end..])
        }
    }
}

fn tokens_of(dir: &Path, name: &str, src: &str) -> Vec<String> {
    std::fs::write(dir.join(name), src).unwrap();
    spans(dir, name).into_iter().map(|(lo, hi)| src[lo..hi].to_string()).collect()
}

/// Whether `siq fmt` gave `after` the tokens of `before`. A text with a spelling that is read with W0030 is formatted in the
/// Siqod one (`!` as `not`, `&&` as `and`, `||` as `or`, `elif` as `else if`, no `;`, parentheses where the binding differs),
/// so those are compared in one spelling and without parentheses; every other text token for token.
fn same_tokens(before: &[String], after: &[String]) -> bool {
    if before == after {
        return true;
    }
    if !before.iter().any(|t| matches!(t.as_str(), "!" | "&&" | "||" | "elif" | ";")) {
        return false;
    }
    let one = |tokens: &[String]| -> Vec<String> {
        let mut out = vec![];
        for t in tokens {
            match t.as_str() {
                "!" => out.push("not".to_string()),
                "&&" => out.push("and".to_string()),
                "||" => out.push("or".to_string()),
                "elif" => out.extend(["else".to_string(), "if".to_string()]),
                ";" | "(" | ")" => {}
                _ => out.push(t.clone()),
            }
        }
        out
    };
    one(before) == one(after)
}

/// What is wrong with the compiler's answer to the program `text`, if anything.
fn problem(dir: &Path, text: &str) -> Option<String> {
    std::fs::write(dir.join("m.sq"), text).unwrap();
    let o = common::siq_in(dir, &["sir", "m.sq"]);
    if o.status != 0 && o.status != 1 {
        return Some(format!("`siq sir` ended with status {}:\n{}", o.status, o.stderr));
    }
    let f = common::siq_in(dir, &["fmtdump", "m.sq"]);
    if f.status != 0 {
        return Some(format!("`siq fmtdump` ended with status {}:\n{}", f.status, f.stderr));
    }
    if f.stdout.trim_end() != "!" {
        // `fmtdump` prints the text with a line break after it.
        let out = f.stdout.strip_suffix('\n').unwrap_or(&f.stdout);
        if !same_tokens(&tokens_of(dir, "m.sq", text), &tokens_of(dir, "f.sq", out)) {
            return Some(format!("formatting changed the tokens:\n{out}"));
        }
    }
    None
}

#[test]
fn mutated_programs_never_crash_the_compiler() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/gen/reference/siqod");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let sources: Vec<(String, String)> = files.iter().map(|p| (p.display().to_string(), std::fs::read_to_string(p).unwrap().replace("\r\n", "\n"))).collect();
    assert!(sources.len() >= 100, "{} programs", sources.len());
    // Each program its own generator, so that the programs can be mutated in parallel.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(16) {
            s.spawn(|| {
                let work = common::scratch("robust");
                while let Some((k, (name, src))) = sources.iter().enumerate().nth(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (k as u64 + 1).wrapping_mul(0x2545_F491_4F6C_DD1D));
                    for round in 0..25 {
                        let mut text = src.clone();
                        // One to three mutations per program.
                        for _ in 0..1 + rng.below(3) {
                            text = mutate(&work, &text, &mut rng);
                        }
                        if let Some(p) = problem(&work, &text) {
                            failures.lock().unwrap().push(format!("{name} round {round}: {p}\n{text}"));
                            break;
                        }
                    }
                }
                let _ = std::fs::remove_dir_all(&work);
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "the compiler failed on:\n{}", failures.join("\n\n"));
}
