use crate::lexer::{Kind, Token};

pub enum Node {
    Num(i64),
    Neg(Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
}

fn unexpected(ts: &[Token], i: usize) -> String {
    if i >= ts.len() {
        return "unexpected end of input".to_string();
    }
    format!("unexpected '{}' at {}", ts[i].text, ts[i].pos)
}

struct Parser<'a> {
    ts: &'a [Token],
    i: usize,
}

impl<'a> Parser<'a> {
    fn is_op(&self, ops: &str) -> bool {
        self.i < self.ts.len() && self.ts[self.i].kind == Kind::Op && ops.contains(self.ts[self.i].text.as_str())
    }

    fn take_op(&mut self) -> char {
        let op = self.ts[self.i].text.chars().next().unwrap();
        self.i += 1;
        op
    }

    fn parse(&mut self) -> Result<Node, String> {
        let n = self.expr()?;
        if self.i < self.ts.len() {
            return Err(unexpected(self.ts, self.i));
        }
        Ok(n)
    }

    fn expr(&mut self) -> Result<Node, String> {
        let mut left = self.term()?;
        while self.is_op("+-") {
            let op = self.take_op();
            left = Node::Bin(op, Box::new(left), Box::new(self.term()?));
        }
        Ok(left)
    }

    fn term(&mut self) -> Result<Node, String> {
        let mut left = self.unary()?;
        while self.is_op("*/%") {
            let op = self.take_op();
            left = Node::Bin(op, Box::new(left), Box::new(self.unary()?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Node, String> {
        if self.is_op("-") {
            self.i += 1;
            return Ok(Node::Neg(Box::new(self.unary()?)));
        }
        self.power()
    }

    fn power(&mut self) -> Result<Node, String> {
        let base = self.atom()?;
        if self.is_op("^") {
            self.i += 1;
            return Ok(Node::Bin('^', Box::new(base), Box::new(self.unary()?)));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Node, String> {
        if self.i >= self.ts.len() {
            return Err(unexpected(self.ts, self.i));
        }
        let t = &self.ts[self.i];
        if t.kind == Kind::Num {
            self.i += 1;
            return Ok(Node::Num(t.text.parse().unwrap_or(i64::MAX)));
        }
        if t.kind == Kind::Open {
            self.i += 1;
            let inner = self.expr()?;
            if self.i < self.ts.len() && self.ts[self.i].kind == Kind::Close {
                self.i += 1;
                return Ok(inner);
            }
        }
        Err(unexpected(self.ts, self.i))
    }
}

pub fn parse(ts: &[Token]) -> Result<Node, String> {
    Parser { ts, i: 0 }.parse()
}
