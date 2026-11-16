mod jobs;
mod pool;

use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().collect();
    let path = args.get(1).cloned().unwrap_or_default();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => {
            println!("error: cannot read {}", path);
            return;
        }
    };
    let workers = args.get(2).and_then(|s| s.parse::<i64>().ok()).unwrap_or(1);
    let mut results = pool::run_all(&jobs::parse(&text), workers);
    results.sort_by_key(|r| r.id);
    let mut failed = 0;
    for r in &results {
        if r.ok {
            println!("{} ok {}", r.id, r.text);
        } else {
            failed += 1;
            println!("{} error {}", r.id, r.text);
        }
    }
    println!("done: {} ok, {} failed", results.len() - failed, failed);
}
