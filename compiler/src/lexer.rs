//! Lexer: source text -> tokens.
//!
//! Newline rules (no semicolons in Siqod):
//! - Inside `(...)` and `[...]` newlines are insignificant.
//! - A newline is dropped when the previous token continues the line
//!   (binary operator, `,`, `=`, `->`, ...), or when the next line starts
//!   with `.` (method chains).
//! - Consecutive newlines collapse into one.

use crate::diag::Diag;
use crate::source::Span;
use crate::token::{StrPiece, Tok, Token, keyword};

#[derive(Clone, Debug)]
pub struct Comment {
    pub span: Span,
    pub text: String,
}

pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Paren,
    Bracket,
    Brace,
}

struct Lexer<'a> {
    src: &'a str,
    b: &'a [u8],
    pos: usize,
    end: usize,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    stack: Vec<(Open, Span)>,
    diags: &'a mut Vec<Diag>,
}

/// Lex the whole file.
pub fn lex(src: &str, diags: &mut Vec<Diag>) -> Lexed {
    lex_range(src, 0, src.len(), diags)
}

/// Lex `src[lo..hi]`; spans stay relative to the full `src`.
pub fn lex_range(src: &str, lo: usize, hi: usize, diags: &mut Vec<Diag>) -> Lexed {
    let mut lx = Lexer { src, b: src.as_bytes(), pos: lo, end: hi, tokens: vec![], comments: vec![], stack: vec![], diags };
    lx.run();
    Lexed { tokens: lx.tokens, comments: lx.comments }
}

/// Whether the inside of `{...}` in a string has the form of a count of a regular expression:
/// `Some(true)` for `n`, `Some(false)` for `n,m`, `n,` and `,m`.
fn brace_count(inner: &str) -> Option<bool> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match inner.split_once(',') {
        None => digits(inner).then_some(true),
        Some((a, b)) => ((digits(a) || a.is_empty()) && (digits(b) || b.is_empty()) && !(a.is_empty() && b.is_empty())).then_some(false),
    }
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> u8 {
        if self.pos < self.end { self.b[self.pos] } else { 0 }
    }

    fn peek_at(&self, n: usize) -> u8 {
        if self.pos + n < self.end { self.b[self.pos + n] } else { 0 }
    }

    fn push(&mut self, tok: Tok, lo: usize) {
        self.tokens.push(Token { tok, span: Span::new(lo as u32, self.pos as u32) });
    }

    fn err(&mut self, code: &'static str, lo: usize, hi: usize, msg: impl Into<String>) {
        self.diags.push(Diag::error(code, Span::new(lo as u32, hi as u32), msg));
    }

    fn in_group(&self) -> bool {
        matches!(self.stack.last(), Some((Open::Paren | Open::Bracket, _)))
    }

    fn run(&mut self) {
        while self.pos < self.end {
            let c = self.peek();
            let lo = self.pos;
            match c {
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    self.newline(lo);
                }
                b'/' if self.peek_at(1) == b'/' => self.comment(),
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.ident(),
                b'0'..=b'9' => self.number(),
                b'"' => self.string(),
                b'\'' => self.char_lit(),
                _ if c >= 0x80 => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    self.err("E0001", lo, self.pos, format!("unexpected character `{ch}`; identifiers and operators are ASCII"));
                }
                _ => self.punct(),
            }
        }
        for (open, span) in std::mem::take(&mut self.stack) {
            let close = match open {
                Open::Paren => ")",
                Open::Bracket => "]",
                Open::Brace => "}",
            };
            self.diags.push(
                Diag::error("E0005", span, format!("unclosed delimiter; expected `{close}`"))
                    .fix(Span::new(self.end as u32, self.end as u32), close),
            );
        }
        let end = self.end as u32;
        if !matches!(self.tokens.last(), None | Some(Token { tok: Tok::Newline, .. })) {
            self.tokens.push(Token { tok: Tok::Newline, span: Span::new(end, end) });
        }
        self.tokens.push(Token { tok: Tok::Eof, span: Span::new(end, end) });
    }

    fn newline(&mut self, lo: usize) {
        if self.in_group() {
            return;
        }
        match self.tokens.last() {
            None => return,
            Some(t) if t.tok == Tok::Newline || t.tok.continues_line() => return,
            Some(t) if matches!(t.tok, Tok::LBrace) => return,
            _ => {}
        }
        // A following line that starts with `.` (but not `..`) continues the chain.
        let mut i = self.pos;
        while i < self.end && matches!(self.b[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        if i < self.end && self.b[i] == b'.' && (i + 1 >= self.end || self.b[i + 1] != b'.') {
            return;
        }
        self.tokens.push(Token { tok: Tok::Newline, span: Span::new(lo as u32, lo as u32 + 1) });
    }

    fn comment(&mut self) {
        let lo = self.pos;
        while self.pos < self.end && self.b[self.pos] != b'\n' {
            self.pos += 1;
        }
        let text = &self.src[lo..self.pos];
        if text.starts_with("///") && !text.starts_with("////") {
            let body = text[3..].strip_prefix(' ').unwrap_or(&text[3..]).trim_end().to_string();
            self.push(Tok::Doc(body), lo);
        } else {
            self.comments.push(Comment { span: Span::new(lo as u32, self.pos as u32), text: text.trim_end().to_string() });
        }
    }

    fn ident(&mut self) {
        let lo = self.pos;
        while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
            self.pos += 1;
        }
        let s = &self.src[lo..self.pos];
        let tok = keyword(s).unwrap_or_else(|| Tok::Ident(s.to_string()));
        self.push(tok, lo);
    }

    fn number(&mut self) {
        let lo = self.pos;
        let radix = if self.peek() == b'0' {
            match self.peek_at(1) {
                b'x' => 16,
                b'b' => 2,
                b'o' => 8,
                _ => 10,
            }
        } else {
            10
        };
        if radix != 10 {
            self.pos += 2;
            let start = self.pos;
            while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
                self.pos += 1;
            }
            let digits: String = self.src[start..self.pos].chars().filter(|&c| c != '_').collect();
            match u128::from_str_radix(&digits, radix) {
                Ok(v) if !digits.is_empty() => self.push(Tok::Int(v), lo),
                _ => {
                    self.err("E0004", lo, self.pos, format!("invalid base-{radix} literal"));
                    self.push(Tok::Int(0), lo);
                }
            }
            return;
        }
        let mut is_float = false;
        self.digits();
        if self.peek() == b'.' && self.peek_at(1).is_ascii_digit() {
            is_float = true;
            self.pos += 1;
            self.digits();
        }
        if matches!(self.peek(), b'e' | b'E')
            && (self.peek_at(1).is_ascii_digit() || (matches!(self.peek_at(1), b'+' | b'-') && self.peek_at(2).is_ascii_digit()))
        {
            is_float = true;
            self.pos += 2;
            self.digits();
        }
        if self.peek().is_ascii_alphabetic() || self.peek() == b'_' {
            let s = self.pos;
            while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
                self.pos += 1;
            }
            self.err("E0004", s, self.pos, "number literals have no suffix; use a typed binding instead, e.g. `let x: U8 = 10`");
        }
        let text: String = self.src[lo..self.pos].chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')).collect();
        if is_float {
            self.push(Tok::Float(text.parse().unwrap_or(0.0)), lo);
        } else {
            match text.parse::<u128>() {
                Ok(v) => self.push(Tok::Int(v), lo),
                Err(_) => {
                    self.err("E0004", lo, self.pos, "integer literal too large");
                    self.push(Tok::Int(0), lo);
                }
            }
        }
    }

    fn digits(&mut self) {
        while self.peek().is_ascii_digit() || (self.peek() == b'_' && self.peek_at(1).is_ascii_digit()) {
            self.pos += 1;
        }
    }

    /// Parses an escape after `\`. Returns None on error (already reported).
    fn escape(&mut self) -> Option<char> {
        let lo = self.pos - 1;
        let c = self.peek();
        self.pos += 1;
        Some(match c {
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'0' => '\0',
            b'\\' => '\\',
            b'"' => '"',
            b'\'' => '\'',
            b'{' => '{',
            b'}' => '}',
            b'u' if self.peek() == b'{' => {
                let start = self.pos + 1;
                let mut i = start;
                while i < self.end && self.b[i].is_ascii_hexdigit() {
                    i += 1;
                }
                if i < self.end && self.b[i] == b'}' && i > start {
                    self.pos = i + 1;
                    match u32::from_str_radix(&self.src[start..i], 16).ok().and_then(char::from_u32) {
                        Some(ch) => ch,
                        None => {
                            self.err("E0003", lo, self.pos, "invalid unicode scalar value");
                            return None;
                        }
                    }
                } else {
                    self.err("E0003", lo, self.pos, "expected `\\u{HEX}`");
                    return None;
                }
            }
            _ => {
                if c >= 0x80 {
                    self.pos = lo + 1 + self.src[lo + 1..].chars().next().map_or(1, |c| c.len_utf8());
                }
                self.err("E0003", lo, self.pos, "invalid escape sequence");
                return None;
            }
        })
    }

    fn string(&mut self) {
        let lo = self.pos;
        self.pos += 1;
        let mut pieces = vec![];
        let mut cur = String::new();
        loop {
            if self.pos >= self.end || self.peek() == b'\n' {
                self.err("E0002", lo, self.pos, "unterminated string literal");
                self.diags.last_mut().unwrap().fixes.push(crate::diag::Fix { span: Span::new(self.pos as u32, self.pos as u32), with: "\"".into() });
                break;
            }
            let c = self.peek();
            match c {
                b'"' => {
                    self.pos += 1;
                    break;
                }
                b'\\' => {
                    self.pos += 1;
                    if let Some(ch) = self.escape() {
                        cur.push(ch);
                    }
                }
                b'{' => {
                    let open = self.pos;
                    self.pos += 1;
                    let start = self.pos;
                    let mut depth = 1;
                    let mut in_str = false;
                    while self.pos < self.end && self.peek() != b'\n' {
                        let d = self.peek();
                        if in_str {
                            if d == b'\\' {
                                self.pos += 1;
                            } else if d == b'"' {
                                in_str = false;
                            }
                        } else if d == b'"' {
                            in_str = true;
                        } else if d == b'{' {
                            depth += 1;
                        } else if d == b'}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        self.pos += 1;
                    }
                    if depth != 0 {
                        self.err("E0006", open, self.pos, "unterminated `{` interpolation; use `\\{` for a literal brace");
                        continue;
                    }
                    let end = self.pos;
                    self.pos += 1;
                    if self.src[start..end].trim().is_empty() {
                        self.err("E0006", open, self.pos, "empty interpolation `{}`; use `\\{\\}` for literal braces");
                        continue;
                    }
                    // A count of a regular expression (`{2}`, `{2,5}`, `{2,}`, `{,5}`) written without `\{`.
                    let inner = &self.src[start..end];
                    if let Some(exact) = brace_count(inner) {
                        let at = Span::new(open as u32, open as u32);
                        let span = Span::new(open as u32, self.pos as u32);
                        if exact {
                            let msg = format!("`{{{inner}}}` interpolates the number {inner}; a literal brace is written `\\{{`");
                            self.diags.push(Diag::warning("W0007", span, msg).fix(at, "\\"));
                        } else {
                            let msg = format!("`{{{inner}}}` is not an interpolation; a literal brace is written `\\{{`");
                            self.diags.push(Diag::error("E0006", span, msg).fix(at, "\\"));
                            cur.push('{');
                            cur.push_str(inner);
                            cur.push('}');
                            continue;
                        }
                    }
                    if !cur.is_empty() {
                        pieces.push(StrPiece::Lit(std::mem::take(&mut cur)));
                    }
                    pieces.push(StrPiece::Expr(Span::new(start as u32, end as u32)));
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    cur.push(ch);
                }
            }
        }
        if !cur.is_empty() || pieces.is_empty() {
            pieces.push(StrPiece::Lit(cur));
        }
        self.push(Tok::Str(pieces), lo);
    }

    fn char_lit(&mut self) {
        let lo = self.pos;
        self.pos += 1;
        let mut value = None;
        let mut count = 0;
        while self.pos < self.end && self.peek() != b'\'' && self.peek() != b'\n' {
            let ch = if self.peek() == b'\\' {
                self.pos += 1;
                self.escape()
            } else {
                let ch = self.src[self.pos..].chars().next().unwrap();
                self.pos += ch.len_utf8();
                Some(ch)
            };
            count += 1;
            if value.is_none() {
                value = ch;
            }
        }
        if self.peek() != b'\'' {
            self.err("E0002", lo, self.pos, "unterminated char literal");
        } else {
            self.pos += 1;
            if count != 1 {
                self.err("E0007", lo, self.pos, "a char literal must contain exactly one character; use \"...\" for strings");
            }
        }
        self.push(Tok::Char(value.unwrap_or('\0')), lo);
    }

    fn open(&mut self, kind: Open, tok: Tok, lo: usize) {
        self.pos += 1;
        self.push(tok, lo);
        self.stack.push((kind, Span::new(lo as u32, lo as u32 + 1)));
    }

    fn close(&mut self, kind: Open, tok: Tok, lo: usize) {
        self.pos += 1;
        match self.stack.last() {
            Some((k, _)) if *k == kind => {
                self.stack.pop();
            }
            Some(_) => {
                // Mismatch: pop to the matching opener if one exists, else ignore.
                if let Some(i) = self.stack.iter().rposition(|(k, _)| *k == kind) {
                    let (_, sp) = self.stack[i + 1];
                    self.stack.truncate(i);
                    self.diags.push(Diag::error("E0005", sp, "unclosed delimiter"));
                } else {
                    self.err("E0005", lo, self.pos, format!("unmatched `{}`", tok.text()));
                    return;
                }
            }
            None => {
                self.err("E0005", lo, self.pos, format!("unmatched `{}`", tok.text()));
                return;
            }
        }
        // `}` ends a line: insert an implicit newline before it is not needed,
        // but drop a dangling newline right before `}` / `)` / `]`.
        if matches!(self.tokens.last(), Some(Token { tok: Tok::Newline, .. })) {
            self.tokens.pop();
        }
        self.push(tok, lo);
    }

    fn punct(&mut self) {
        let lo = self.pos;
        let c = self.peek();
        let n = self.peek_at(1);
        let (tok, len) = match (c, n) {
            (b'(', _) => return self.open(Open::Paren, Tok::LParen, lo),
            (b'[', _) => return self.open(Open::Bracket, Tok::LBracket, lo),
            (b'{', _) => return self.open(Open::Brace, Tok::LBrace, lo),
            (b')', _) => return self.close(Open::Paren, Tok::RParen, lo),
            (b']', _) => return self.close(Open::Bracket, Tok::RBracket, lo),
            (b'}', _) => return self.close(Open::Brace, Tok::RBrace, lo),
            (b'.', b'.') if self.peek_at(2) == b'=' => (Tok::DotDotEq, 3),
            (b'.', b'.') if self.peek_at(2) == b'.' => (Tok::Ellipsis, 3),
            (b'.', b'.') => (Tok::DotDot, 2),
            (b'.', _) => (Tok::Dot, 1),
            (b',', _) => (Tok::Comma, 1),
            (b':', _) => (Tok::Colon, 1),
            (b'-', b'>') => (Tok::Arrow, 2),
            (b'=', b'>') => (Tok::FatArrow, 2),
            (b'=', b'=') => (Tok::EqEq, 2),
            (b'!', b'=') => (Tok::NotEq, 2),
            (b'<', b'<') => (Tok::Shl, 2),
            (b'>', b'>') => (Tok::Shr, 2),
            (b'<', b'=') => (Tok::Le, 2),
            (b'>', b'=') => (Tok::Ge, 2),
            (b'+', b'=') => (Tok::PlusEq, 2),
            (b'-', b'=') => (Tok::MinusEq, 2),
            (b'*', b'=') => (Tok::StarEq, 2),
            (b'*', b'*') => (Tok::StarStar, 2),
            (b'/', b'=') => (Tok::SlashEq, 2),
            (b'%', b'=') => (Tok::PercentEq, 2),
            (b'&', b'&') => {
                self.pos += 2;
                self.diags.push(Diag::error("E0106", Span::new(lo as u32, lo as u32 + 2), "use `and` instead of `&&`").fix(Span::new(lo as u32, lo as u32 + 2), "and"));
                return self.push(Tok::And, lo);
            }
            (b'|', b'|') if !self.after_value() => {
                // `||` as an empty closure parameter list: emit two pipes.
                self.pos += 1;
                self.push(Tok::Pipe, lo);
                let lo2 = self.pos;
                self.pos += 1;
                return self.push(Tok::Pipe, lo2);
            }
            (b'|', b'|') => {
                self.pos += 2;
                self.diags.push(Diag::error("E0106", Span::new(lo as u32, lo as u32 + 2), "use `or` instead of `||`").fix(Span::new(lo as u32, lo as u32 + 2), "or"));
                return self.push(Tok::Or, lo);
            }
            (b';', _) => {
                self.pos += 1;
                self.diags.push(Diag::error("E0103", Span::new(lo as u32, lo as u32 + 1), "semicolons are not used in Siqod").fix(Span::new(lo as u32, lo as u32 + 1), ""));
                return;
            }
            (b'?', _) => (Tok::Question, 1),
            (b'!', _) => (Tok::Bang, 1),
            (b'@', _) => (Tok::At, 1),
            (b'|', _) => (Tok::Pipe, 1),
            (b'&', _) => (Tok::Amp, 1),
            (b'^', _) => (Tok::Caret, 1),
            (b'~', _) => (Tok::Tilde, 1),
            (b'+', _) => (Tok::Plus, 1),
            (b'-', _) => (Tok::Minus, 1),
            (b'*', _) => (Tok::Star, 1),
            (b'/', _) => (Tok::Slash, 1),
            (b'%', _) => (Tok::Percent, 1),
            (b'=', _) => (Tok::Eq, 1),
            (b'<', _) => (Tok::Lt, 1),
            (b'>', _) => (Tok::Gt, 1),
            _ => {
                self.pos += 1;
                self.err("E0001", lo, self.pos, format!("unexpected character `{}`", c as char));
                return;
            }
        };
        self.pos += len;
        self.push(tok, lo);
    }

    /// True when the previous token ends a value (so `||` would be a binary op).
    fn after_value(&self) -> bool {
        matches!(
            self.tokens.last().map(|t| &t.tok),
            Some(
                Tok::Ident(_)
                    | Tok::Int(_)
                    | Tok::Float(_)
                    | Tok::Str(_)
                    | Tok::Char(_)
                    | Tok::True
                    | Tok::False
                    | Tok::RParen
                    | Tok::RBracket
                    | Tok::RBrace
                    | Tok::Question
                    | Tok::SelfValue
            )
        )
    }
}

/// The lexer's output as text, one record per line (see `siq lex`).
pub fn dump(src: &str) -> String {
    let escape = |s: &str| s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t");
    let mut diags = vec![];
    let lexed = lex(src, &mut diags);
    let mut out = String::new();
    for t in &lexed.tokens {
        let dbg = format!("{:?}", t.tok);
        let kind = dbg.split('(').next().unwrap_or("");
        let payload = match &t.tok {
            Tok::Ident(s) => s.clone(),
            Tok::Doc(s) => escape(s),
            Tok::Int(v) => v.to_string(),
            Tok::Float(_) => src[t.span.lo as usize..t.span.hi as usize].to_string(),
            Tok::Char(c) => (*c as u32).to_string(),
            Tok::Str(pieces) => pieces
                .iter()
                .map(|p| match p {
                    StrPiece::Lit(s) => format!("L\"{}\"", escape(s)),
                    StrPiece::Expr(sp) => format!("E{}-{}", sp.lo, sp.hi),
                })
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        };
        out.push_str(&format!("T {kind} {} {} {payload}\n", t.span.lo, t.span.hi));
    }
    for c in &lexed.comments {
        out.push_str(&format!("C {} {}\n", c.span.lo, c.span.hi));
    }
    for d in &diags {
        out.push_str(&format!("D {} {} {}\n", d.code, d.span.lo, d.span.hi));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        let mut d = vec![];
        let l = lex(src, &mut d);
        assert!(d.is_empty(), "{d:?}");
        l.tokens.into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn newlines_and_continuations() {
        use Tok::*;
        assert_eq!(
            toks("let x = 1 +\n  2\nlet y = f(\n a,\n b)\n"),
            vec![
                Let, Ident("x".into()), Eq, Int(1), Plus, Int(2), Newline,
                Let, Ident("y".into()), Eq, Ident("f".into()), LParen, Ident("a".into()), Comma, Ident("b".into()), RParen, Newline, Eof
            ]
        );
    }

    #[test]
    fn method_chain_continues() {
        use Tok::*;
        assert_eq!(toks("xs\n  .map(f)\n"), vec![Ident("xs".into()), Dot, Ident("map".into()), LParen, Ident("f".into()), RParen, Newline, Eof]);
    }

    #[test]
    fn numbers() {
        use Tok::*;
        assert_eq!(toks("0..10 1_000 0xff 1.5 2e3"), vec![Int(0), DotDot, Int(10), Int(1000), Int(255), Float(1.5), Float(2000.0), Newline, Eof]);
    }

    #[test]
    fn interpolation() {
        let t = toks("\"a{x}b\"");
        match &t[0] {
            Tok::Str(p) => {
                assert_eq!(p.len(), 3);
                assert_eq!(p[1], StrPiece::Expr(Span::new(3, 4)));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn semicolon_is_error_with_fix() {
        let mut d = vec![];
        lex("let x = 1;", &mut d);
        assert_eq!(d[0].code, "E0103");
        assert_eq!(d[0].fixes.len(), 1);
    }
}
