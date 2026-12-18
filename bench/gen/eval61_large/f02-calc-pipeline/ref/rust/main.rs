mod eval;
mod lexer;
mod parser;

use std::env;
use std::fs;

fn calc(line: &str) -> Result<i64, String> {
    let tokens = lexer::lex(line)?;
    let tree = parser::parse(&tokens)?;
    eval::evaluate(&tree)
}

fn main() {
    let path = env::args().nth(1).unwrap_or_default();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => {
            println!("error: cannot read {}", path);
            return;
        }
    };
    for line in text.split('\n') {
        let line = line.trim();
        if !line.is_empty() && !line.starts_with('#') {
            match calc(line) {
                Ok(v) => println!("{}", v),
                Err(e) => println!("error: {}", e),
            }
        }
    }
}
