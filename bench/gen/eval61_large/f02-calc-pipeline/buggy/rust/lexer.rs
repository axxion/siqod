#[derive(PartialEq)]
pub enum Kind {
    Num,
    Op,
    Open,
    Close,
}

pub struct Token {
    pub kind: Kind,
    pub text: String,
    pub pos: usize,
}

pub fn lex(s: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' || c == '\t' {
            i += 1;
        } else if c.is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            out.push(Token {
                kind: Kind::Num,
                text: chars[i..j].iter().collect(),
                pos: i + 1,
            });
            i = j;
        } else if "+-*/%^".contains(c) {
            out.push(Token { kind: Kind::Op, text: c.to_string(), pos: i + 1 });
            i += 1;
        } else if c == '(' {
            out.push(Token { kind: Kind::Open, text: c.to_string(), pos: i + 1 });
            i += 1;
        } else if c == ')' {
            out.push(Token { kind: Kind::Close, text: c.to_string(), pos: i + 1 });
            i += 1;
        } else {
            return Err(format!("bad character '{}' at {}", c, i + 1));
        }
    }
    Ok(out)
}
