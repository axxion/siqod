mod aggregate;
mod format;
mod rows;

use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).unwrap_or_default();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => {
            println!("error: cannot read {}", path);
            return;
        }
    };
    let (rs, skipped) = rows::parse(&text);
    for line in format::report(&rs, skipped) {
        println!("{}", line);
    }
}
