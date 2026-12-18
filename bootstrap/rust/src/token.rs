//! Tokens.

use crate::source::Span;

#[derive(Clone, Debug, PartialEq)]
pub enum StrPiece {
    Lit(String),
    /// Byte range of an interpolated expression `{...}` (braces excluded).
    Expr(Span),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(u128),
    Float(f64),
    Str(Vec<StrPiece>),
    Char(char),
    /// `/// text` documentation comment.
    Doc(String),

    // Keywords.
    Fn,
    Let,
    Var,
    Const,
    Type,
    Struct,
    Enum,
    Trait,
    Impl,
    Pub,
    Use,
    As,
    If,
    Else,
    Match,
    For,
    In,
    While,
    Loop,
    Break,
    Continue,
    Return,
    Mut,
    Own,
    Test,
    Prop,
    Requires,
    Ensures,
    Invariant,
    Comptime,
    Unsafe,
    Extern,
    Defer,
    SelfValue,
    SelfType,
    Assert,
    With,
    Dyn,
    And,
    Or,
    Not,
    True,
    False,

    // Punctuation.
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    /// `...`: the variadic tail of a foreign function's parameters.
    Ellipsis,
    Colon,
    Arrow,
    FatArrow,
    Question,
    Bang,
    At,
    Pipe,
    Amp,
    Caret,
    Tilde,
    Shl,
    Shr,
    Plus,
    Minus,
    Star,
    StarStar,
    Slash,
    Percent,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,

    Newline,
    Eof,
}

pub fn keyword(s: &str) -> Option<Tok> {
    Some(match s {
        "fn" => Tok::Fn,
        "let" => Tok::Let,
        "var" => Tok::Var,
        "const" => Tok::Const,
        "type" => Tok::Type,
        "struct" => Tok::Struct,
        "enum" => Tok::Enum,
        "trait" => Tok::Trait,
        "impl" => Tok::Impl,
        "pub" => Tok::Pub,
        "use" => Tok::Use,
        "as" => Tok::As,
        "if" => Tok::If,
        "else" => Tok::Else,
        "match" => Tok::Match,
        "for" => Tok::For,
        "in" => Tok::In,
        "while" => Tok::While,
        "loop" => Tok::Loop,
        "break" => Tok::Break,
        "continue" => Tok::Continue,
        "return" => Tok::Return,
        "mut" => Tok::Mut,
        "own" => Tok::Own,
        "test" => Tok::Test,
        "prop" => Tok::Prop,
        "requires" => Tok::Requires,
        "ensures" => Tok::Ensures,
        "invariant" => Tok::Invariant,
        "comptime" => Tok::Comptime,
        "unsafe" => Tok::Unsafe,
        "extern" => Tok::Extern,
        "defer" => Tok::Defer,
        "self" => Tok::SelfValue,
        "Self" => Tok::SelfType,
        "assert" => Tok::Assert,
        "with" => Tok::With,
        "dyn" => Tok::Dyn,
        "and" => Tok::And,
        "or" => Tok::Or,
        "not" => Tok::Not,
        "true" => Tok::True,
        "false" => Tok::False,
        _ => return None,
    })
}

impl Tok {
    /// Human/AI readable description used in diagnostics.
    pub fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("identifier `{s}`"),
            Tok::Int(_) | Tok::Float(_) => "number".into(),
            Tok::Str(_) => "string".into(),
            Tok::Char(_) => "char".into(),
            Tok::Doc(_) => "doc comment".into(),
            Tok::Newline => "end of line".into(),
            Tok::Eof => "end of file".into(),
            t => format!("`{}`", t.text()),
        }
    }

    pub fn text(&self) -> &'static str {
        match self {
            Tok::Fn => "fn",
            Tok::Let => "let",
            Tok::Var => "var",
            Tok::Const => "const",
            Tok::Type => "type",
            Tok::Struct => "struct",
            Tok::Enum => "enum",
            Tok::Trait => "trait",
            Tok::Impl => "impl",
            Tok::Pub => "pub",
            Tok::Use => "use",
            Tok::As => "as",
            Tok::If => "if",
            Tok::Else => "else",
            Tok::Match => "match",
            Tok::For => "for",
            Tok::In => "in",
            Tok::While => "while",
            Tok::Loop => "loop",
            Tok::Break => "break",
            Tok::Continue => "continue",
            Tok::Return => "return",
            Tok::Mut => "mut",
            Tok::Own => "own",
            Tok::Test => "test",
            Tok::Prop => "prop",
            Tok::Requires => "requires",
            Tok::Ensures => "ensures",
            Tok::Invariant => "invariant",
            Tok::Comptime => "comptime",
            Tok::Unsafe => "unsafe",
            Tok::Extern => "extern",
            Tok::Defer => "defer",
            Tok::SelfValue => "self",
            Tok::SelfType => "Self",
            Tok::Assert => "assert",
            Tok::With => "with",
            Tok::Dyn => "dyn",
            Tok::And => "and",
            Tok::Or => "or",
            Tok::Not => "not",
            Tok::True => "true",
            Tok::False => "false",
            Tok::LParen => "(",
            Tok::RParen => ")",
            Tok::LBracket => "[",
            Tok::RBracket => "]",
            Tok::LBrace => "{",
            Tok::RBrace => "}",
            Tok::Comma => ",",
            Tok::Dot => ".",
            Tok::DotDot => "..",
            Tok::DotDotEq => "..=",
            Tok::Ellipsis => "...",
            Tok::Colon => ":",
            Tok::Arrow => "->",
            Tok::FatArrow => "=>",
            Tok::Question => "?",
            Tok::Bang => "!",
            Tok::At => "@",
            Tok::Pipe => "|",
            Tok::Amp => "&",
            Tok::Caret => "^",
            Tok::Tilde => "~",
            Tok::Shl => "<<",
            Tok::Shr => ">>",
            Tok::Plus => "+",
            Tok::Minus => "-",
            Tok::Star => "*",
            Tok::StarStar => "**",
            Tok::Slash => "/",
            Tok::Percent => "%",
            Tok::Eq => "=",
            Tok::EqEq => "==",
            Tok::NotEq => "!=",
            Tok::Lt => "<",
            Tok::Le => "<=",
            Tok::Gt => ">",
            Tok::Ge => ">=",
            Tok::PlusEq => "+=",
            Tok::MinusEq => "-=",
            Tok::StarEq => "*=",
            Tok::SlashEq => "/=",
            Tok::PercentEq => "%=",
            _ => "",
        }
    }

    /// A line ending with one of these tokens continues on the next line.
    pub fn continues_line(&self) -> bool {
        matches!(
            self,
            Tok::Plus
                | Tok::Minus
                | Tok::Star
                | Tok::StarStar
                | Tok::Slash
                | Tok::Percent
                | Tok::Amp
                | Tok::Pipe
                | Tok::Caret
                | Tok::Shl
                | Tok::Shr
                | Tok::EqEq
                | Tok::NotEq
                | Tok::Lt
                | Tok::Le
                | Tok::Gt
                | Tok::Ge
                | Tok::And
                | Tok::Or
                | Tok::Not
                | Tok::Comma
                | Tok::Dot
                | Tok::DotDot
                | Tok::DotDotEq
                | Tok::Eq
                | Tok::PlusEq
                | Tok::MinusEq
                | Tok::StarEq
                | Tok::SlashEq
                | Tok::PercentEq
                | Tok::Arrow
                | Tok::FatArrow
                | Tok::Colon
        )
    }
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}
