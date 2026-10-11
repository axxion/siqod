//! Robustness: broken programs get diagnostics, never a crash.
//!
//! The reference solutions are mutated at the token level (a token dropped, doubled,
//! swapped with its neighbour or replaced, a line dropped), and the compiler must still
//! answer: no panic in the parser, the checker or the lowering, and the formatter must keep
//! the token sequence of whatever it accepts.

use siqod::driver;
use siqod::lexer;
use siqod::lower::Options;
use siqod::source::SourceFile;
use siqod::token::Tok;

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

/// Token spans of `src` as (start, end) byte offsets.
fn spans(src: &str) -> Vec<(usize, usize)> {
    let mut d = vec![];
    lexer::lex(src, &mut d).tokens.iter().filter(|t| !matches!(t.tok, Tok::Newline | Tok::Eof)).map(|t| (t.span.lo as usize, t.span.hi as usize)).collect()
}

fn mutate(src: &str, rng: &mut Rng) -> String {
    let toks = spans(src);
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

fn tokens_of(src: &str) -> Vec<String> {
    spans(src).into_iter().map(|(lo, hi)| src[lo..hi].to_string()).collect()
}

#[test]
fn mutated_programs_never_crash_the_compiler() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bench/gen/reference/siqod");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let sources: Vec<(String, String)> = files.iter().map(|p| (p.display().to_string(), std::fs::read_to_string(p).unwrap())).collect();
    let failure = driver::with_big_stack(move || {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for (name, src) in &sources {
            for round in 0..25 {
                let mut text = src.clone();
                // One to three mutations per program.
                for _ in 0..1 + rng.below(3) {
                    text = mutate(&text, &mut rng);
                }
                let shown = text.clone();
                let outcome = std::panic::catch_unwind(|| {
                    let file = SourceFile::new("m.sq", text.clone());
                    let mut diags = vec![];
                    let built = driver::build(&file, &mut diags, Options::default());
                    drop(built);
                    if let Some(out) = siqod::fmt::format(&text) {
                        assert_eq!(tokens_of(&out), tokens_of(&text), "formatting changed the tokens");
                    }
                });
                if outcome.is_err() {
                    return Some(format!("{name} round {round}:\n{shown}"));
                }
            }
        }
        None
    });
    assert!(failure.is_none(), "the compiler crashed on:\n{}", failure.unwrap_or_default());
}
