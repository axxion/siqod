mod catalog;
mod fines;
mod loans;

use std::collections::HashMap;
use std::env;
use std::fs;

fn report(items: &HashMap<String, catalog::Item>, events: &str) {
    let mut ledger = loans::Ledger::default();
    for (i, line) in events.split('\n').enumerate() {
        if !line.trim().is_empty() {
            ledger.apply(items, i + 1, line);
        }
    }
    println!("-- errors --");
    for e in &ledger.errors {
        println!("{}", e);
    }
    println!("-- on loan --");
    let mut open: Vec<&loans::Loan> = ledger.on_loan.values().collect();
    open.sort_by(|a, b| (-a.due, &a.item).cmp(&(-b.due, &b.item)));
    for x in open {
        let (y, m, d) = loans::civil_from_days(x.due);
        println!(
            "{} {} {} due {:04}-{:02}-{:02}",
            x.item, items[&x.item].title, x.member, y, m, d
        );
    }
    println!("-- fines --");
    let mut owed: Vec<(&String, &i64)> = ledger.fines.iter().filter(|e| *e.1 > 0).collect();
    owed.sort_by(|a, b| (-*a.1, a.0).cmp(&(-*b.1, b.0)));
    for (member, cents) in owed {
        println!("{} {}", member, fines::money(*cents));
    }
    println!("-- totals --");
    println!("checkouts {}", ledger.checkouts);
    println!("returns {}", ledger.returns);
    println!("late {}", ledger.late);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    match (fs::read_to_string(&args[1]), fs::read_to_string(&args[2])) {
        (Ok(c), Ok(e)) => report(&catalog::parse(&c), &e),
        _ => println!("error: cannot read input"),
    }
}
