//! `siq fmt`: the canonical layout of Siqod source.
//!
//! The formatter works on tokens, so comments and literals pass through
//! unchanged and the token sequence is preserved exactly. Line breaks are
//! kept as written (newlines end statements), runs of blank lines collapse
//! to one, and blank lines next to braces are removed. Within a line,
//! spacing follows fixed rules per token pair. Indentation is four spaces
//! per line that opened a bracket still open at the start of the line, so
//! `f(x, |y| {` indents its body once.

use crate::diag::Diag;
use crate::lexer;
use crate::token::Tok;

const INDENT: &str = "    ";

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
    /// Open brackets, each with the output line it was opened on.
    open: Vec<usize>,
    line: usize,
    /// Inside closure parameters `|...|`.
    in_params: bool,
    /// Previous token on the current line, with its role.
    prev: Option<(&'a Tok, Role)>,
}

impl<'a> Printer<'a> {
    fn run(mut self, src: &str, items: &'a [Item<'a>]) -> String {
        let mut last_hi: Option<usize> = None;
        let mut last_was_open_brace = false;
        // Last token of the previous line.
        let mut prev_line_end: Option<&Tok> = None;
        for (n, item) in items.iter().enumerate() {
            let text = src[item.lo..item.hi].trim_end();
            let breaks = last_hi.map_or(0, |hi| src[hi..item.lo].matches('\n').count());
            let starts_line = last_hi.is_none() || breaks > 0;
            if starts_line {
                if last_hi.is_some() {
                    let before_close = matches!(item.piece, Piece::Token(Tok::RBrace));
                    self.newline(breaks > 1 && !last_was_open_brace && !before_close);
                }
                prev_line_end = self.prev.map(|(t, _)| t).or(prev_line_end);
                self.prev = None;
            }
            match &item.piece {
                Piece::Comment => {
                    if !starts_line {
                        self.out.push(' ');
                    } else {
                        self.indent(0, false);
                    }
                    self.out.push_str(text);
                    last_was_open_brace = false;
                }
                Piece::Token(t) => {
                    if is_closer(t) {
                        self.open.pop();
                    }
                    let role = self.role(t);
                    if starts_line {
                        // Brackets closed by the run of closers starting the line do not indent it.
                        let mut closing = 0;
                        for (k, i) in items[n..].iter().enumerate() {
                            let joined = k == 0 || !src[items[n + k - 1].hi..i.lo].contains('\n');
                            if !joined || !matches!(&i.piece, Piece::Token(t) if is_closer(t)) {
                                break;
                            }
                            closing += 1;
                        }
                        let closing = if is_closer(t) { closing - 1 } else { 0 };
                        self.indent(closing, continues(t, prev_line_end));
                    } else if let Some((p, prole)) = self.prev
                        && space(p, prole, t, role)
                    {
                        self.out.push(' ');
                    }
                    self.out.push_str(text);
                    if matches!(t, Tok::LParen | Tok::LBracket | Tok::LBrace) {
                        self.open.push(self.line);
                    }
                    self.prev = Some((t, role));
                    last_was_open_brace = **t == Tok::LBrace;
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

    /// One level per distinct line with brackets still open (ignoring the
    /// `closing` innermost ones), plus one for a continuation line.
    fn indent(&mut self, closing: usize, continuation: bool) {
        let mut lines = self.open[..self.open.len() - closing.min(self.open.len())].to_vec();
        lines.dedup();
        for _ in 0..lines.len() + continuation as usize {
            self.out.push_str(INDENT);
        }
    }

    fn newline(&mut self, blank: bool) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        self.out.push('\n');
        if blank {
            self.out.push('\n');
        }
        self.line += 1;
    }
}

/// Whether a space separates `a` and `b` on one line.
fn space(a: &Tok, ra: Role, b: &Tok, rb: Role) -> bool {
    use Tok::*;
    match (a, b) {
        (LBrace, RBrace) => return false,
        (LBrace, _) | (_, RBrace) => return true,
        (_, LBrace) => return !matches!(a, LParen | LBracket),
        _ => {}
    }
    if ra == Role::Prefix || ra == Role::OpenBar || rb == Role::CloseBar {
        return false;
    }
    if matches!(a, LParen | LBracket | Dot | DotDot | DotDotEq | At | Bang | Tilde) {
        return false;
    }
    if matches!(b, RParen | RBracket | Comma | Dot | DotDot | DotDotEq | Question | Colon) {
        return false;
    }
    // Calls, generics and indexing attach: `f(x)`, `List[Int]`, `xs[0]`, `"ab"[0]`.
    match b {
        LParen => !matches!(a, Ident(_) | RParen | RBracket | SelfValue | SelfType),
        LBracket => !matches!(a, Ident(_) | RParen | RBracket | SelfValue | SelfType | Str(_) | Impl),
        _ => true,
    }
}

/// A line continuing the previous statement is indented once more: method
/// chains, contract clauses, and lines after a trailing binary operator.
fn continues(first: &Tok, prev_line_end: Option<&Tok>) -> bool {
    use Tok::*;
    matches!(first, Dot | Requires | Ensures)
        || prev_line_end.is_some_and(|t| {
            matches!(t, Plus | Minus | Star | Slash | Percent | And | Or | EqEq | NotEq | Lt | Le | Gt | Ge | Eq | PlusEq | MinusEq | StarEq | SlashEq | PercentEq | Arrow | FatArrow | Amp | Pipe | Caret | Shl | Shr)
        })
}

fn is_closer(t: &Tok) -> bool {
    matches!(t, Tok::RParen | Tok::RBracket | Tok::RBrace)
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
        let want = "use std.io\n\nstruct P { x: Int, y: Int }\nfn add(a: Int, b: Int) -> Int !io {\n    let s = a + b // sum\n    io.print(\"{s}\")\n    if s > -1 and not false { return s * 2 }\n\n    s\n}\nfn chain(xs: List[Int]) -> List[Int] {\n    xs\n        .filter(|x| x % 2 == 0)\n        .map(|x| -x)\n}\nfn g() -> Int\n    requires 1 > 0\n{\n    let f = || 1\n    let v = [1, 2][0..1]\n    f() + v.len()\n}\n";
        let got = format(messy).unwrap();
        assert_eq!(got, want);
        assert_eq!(tokens(&got), tokens(messy));
    }

    #[test]
    fn nested_brackets_indent_once_per_line() {
        let src = "fn f() {\nlet xs = run(1, |x| {\nx +\n1\n})\nmatch xs {\nsome(v) => {\nv\n}\nnone => 0\n}\n}\n";
        let want = "fn f() {\n    let xs = run(1, |x| {\n        x +\n            1\n    })\n    match xs {\n        some(v) => {\n            v\n        }\n        none => 0\n    }\n}\n";
        assert_eq!(format(src).unwrap(), want);
    }

    #[test]
    fn library_and_examples_are_formatted_and_stable() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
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
