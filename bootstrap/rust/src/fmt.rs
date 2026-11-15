//! `siq fmt`: the canonical layout of Siqod source.
//!
//! The formatter works on tokens, so comments and literals pass through
//! unchanged and the token sequence is preserved exactly. Line breaks are kept
//! as written (newlines end statements) and blank lines go. The layout is the
//! one that costs the fewest tokens, since machines write and read the code:
//! no indentation, and a space only where two tokens would otherwise lex
//! differently (`a+b==c`, `f(x,y)`, `if x{`, `}else{`, but `let x`).

use crate::diag::Diag;
use crate::lexer;
use crate::token::Tok;

enum Piece<'a> {
    Token(&'a Tok),
    Comment,
}

struct Item<'a> {
    piece: Piece<'a>,
    lo: usize,
    hi: usize,
}

/// Format `src`. Returns `None` when it does not lex or parse cleanly.
pub fn format(src: &str) -> Option<String> {
    let mut diags: Vec<Diag> = vec![];
    let file = crate::source::SourceFile::new("fmt.sq", src.to_string());
    crate::parser::parse(&file, &mut diags);
    if crate::diag::has_errors(&diags) {
        return None;
    }
    let lexed = lexer::lex(src, &mut diags);
    let mut items: Vec<Item> = lexed
        .tokens
        .iter()
        .filter(|t| !matches!(t.tok, Tok::Newline | Tok::Eof))
        .map(|t| Item { piece: Piece::Token(&t.tok), lo: t.span.lo as usize, hi: t.span.hi as usize })
        .chain(lexed.comments.iter().map(|c| Item { piece: Piece::Comment, lo: c.span.lo as usize, hi: c.span.hi as usize }))
        .collect();
    items.sort_by_key(|i| i.lo);
    Some(Printer::default().run(src, &items))
}

/// How a token that can play several parts is used.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Plain,
    /// Unary `-` or `*`.
    Prefix,
    /// `|` opening closure parameters.
    OpenBar,
    /// `|` closing them.
    CloseBar,
}

#[derive(Default)]
struct Printer<'a> {
    out: String,
    /// Inside closure parameters `|...|`.
    in_params: bool,
    /// Previous token on the current line, with its role and text.
    prev: Option<(&'a Tok, Role)>,
    prev_text: String,
}

impl<'a> Printer<'a> {
    fn run(mut self, src: &str, items: &'a [Item<'a>]) -> String {
        let mut last_hi: Option<usize> = None;
        for item in items {
            let text = src[item.lo..item.hi].trim_end();
            let breaks = last_hi.map_or(0, |hi| src[hi..item.lo].matches('\n').count());
            let starts_line = last_hi.is_none() || breaks > 0;
            if starts_line {
                if last_hi.is_some() {
                    self.out.push('\n');
                }
                self.prev = None;
            }
            match &item.piece {
                Piece::Comment => {
                    if !starts_line {
                        self.out.push(' ');
                    }
                    self.out.push_str(text);
                }
                Piece::Token(t) => {
                    let role = self.role(t);
                    if !starts_line
                        && let Some((_, prole)) = self.prev
                        && space(prole, role, &self.prev_text, text)
                    {
                        self.out.push(' ');
                    }
                    self.out.push_str(text);
                    self.prev = Some((t, role));
                    self.prev_text = text.to_string();
                }
            }
            last_hi = Some(item.hi);
        }
        self.out.push('\n');
        self.out
    }

    fn role(&mut self, t: &Tok) -> Role {
        let after_value = self.prev.is_some_and(|(p, _)| ends_value(p));
        match t {
            Tok::Pipe if self.in_params => {
                self.in_params = false;
                Role::CloseBar
            }
            Tok::Pipe if !after_value => {
                self.in_params = true;
                Role::OpenBar
            }
            Tok::Minus | Tok::Star if !after_value => Role::Prefix,
            _ => Role::Plain,
        }
    }
}

/// Whether a space separates two tokens on one line.
fn space(ra: Role, rb: Role, at: &str, bt: &str) -> bool {
    // `|x|` hugs its parameters, and a prefix operator its operand.
    if ra == Role::Prefix || ra == Role::OpenBar || rb == Role::CloseBar {
        return false;
    }
    !glues(at, bt)
}

/// Whether `a` directly followed by `b` still reads as those two tokens
/// (`a/b` does, `a/` followed by `/b` would start a comment).
fn glues(a: &str, b: &str) -> bool {
    // Brackets are single-character tokens that never merge with a neighbour.
    let bracket = |t: &str| matches!(t, "(" | ")" | "[" | "]" | "{" | "}");
    if bracket(a) || bracket(b) {
        return true;
    }
    let joined = format!("{a}{b}");
    let mut diags: Vec<Diag> = vec![];
    let lexed = lexer::lex(&joined, &mut diags);
    let toks: Vec<_> = lexed.tokens.iter().filter(|t| !matches!(t.tok, Tok::Newline | Tok::Eof)).collect();
    lexed.comments.is_empty() && toks.len() == 2 && &joined[toks[0].span.lo as usize..toks[0].span.hi as usize] == a
}

/// Tokens after which `-`, `*` or `|` is a binary operator.
fn ends_value(t: &Tok) -> bool {
    use Tok::*;
    matches!(t, Ident(_) | Int(_) | Float(_) | Str(_) | Char(_) | True | False | SelfValue | SelfType | RParen | RBracket | RBrace | Question)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Token texts; positions differ after formatting.
    fn tokens(src: &str) -> Vec<&str> {
        let mut d = vec![];
        lexer::lex(src, &mut d).tokens.iter().filter(|t| t.tok != Tok::Newline).map(|t| &src[t.span.lo as usize..t.span.hi as usize]).collect()
    }

    #[test]
    fn messy_code_gets_the_canonical_layout() {
        let messy = "use std.io\n\n\n\nstruct  P{x:Int,y :Int}\nfn add(a:Int,b:Int)->Int!io{\n\n  let s=a+b   // sum\n      io.print( \"{s}\" )\n  if s> -1 and not false {return s*2}\n\n\n  s\n\n}\nfn chain(xs:List[Int])->List[Int]{\nxs\n.filter(|x|x%2==0)\n.map(|x|-x)\n}\nfn g()->Int\nrequires 1>0\n{\nlet f=||1\nlet v=[1,2][0..1]\nf()+v.len()\n}\n";
        let got = format(messy).unwrap();
        assert_eq!(tokens(&got), tokens(messy));
        // No indentation, no blank lines, no space the lexer does not need.
        assert!(!got.contains("\n\n") && !got.lines().any(|l| l.starts_with(' ')), "{got}");
        assert!(got.contains("struct P{x:Int,y:Int}") && got.contains("let s=a+b // sum") && got.contains(".map(|x|-x)"), "{got}");
        assert_eq!(format(&got).unwrap(), got);
    }

    #[test]
    fn spaces_stay_where_tokens_would_merge() {
        let src = "fn f(a: Int) -> Int {\nlet b = a - -1\nlet c = a / 2 // half\nif b < 0 and a > 1 { return 0 }\nb | c\n}\n";
        let got = format(src).unwrap();
        assert_eq!(tokens(&got), tokens(src));
        assert!(got.contains("a--1") && got.contains("a/2 // half") && got.contains("b<0 and a>1{"), "{got}");
    }

    #[test]
    fn library_and_examples_are_formatted_and_stable() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
        let mut sources: Vec<(String, String)> = crate::stdlib::MODULES.iter().map(|(n, s)| (n.to_string(), s.replace("\r\n", "\n"))).collect();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "sq") && p.file_stem().unwrap() != "errors" {
                sources.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n")));
            }
        }
        for (name, src) in sources {
            let once = format(&src).unwrap_or_else(|| panic!("{name} does not parse"));
            assert_eq!(once, src, "{name} is not formatted");
            assert_eq!(format(&once).unwrap(), once, "{name}: formatting is not idempotent");
        }
    }

    #[test]
    fn broken_code_is_left_alone() {
        assert!(format("fn f( {\n").is_none());
    }
}
