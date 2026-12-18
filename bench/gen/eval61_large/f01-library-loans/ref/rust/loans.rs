use std::collections::HashMap;

use crate::catalog::{self, Item};
use crate::fines;

const MAX_LOANS: usize = 3;

pub struct Loan {
    pub item: String,
    pub member: String,
    pub due: i64,
}

#[derive(Default)]
pub struct Ledger {
    pub on_loan: HashMap<String, Loan>,
    pub fines: HashMap<String, i64>,
    pub errors: Vec<String>,
    pub checkouts: u32,
    pub returns: u32,
    pub late: u32,
}

impl Ledger {
    fn count_of(&self, member: &str) -> usize {
        self.on_loan.values().filter(|l| l.member == member).count()
    }

    pub fn apply(&mut self, items: &HashMap<String, Item>, no: usize, line: &str) {
        let f: Vec<&str> = line.split_whitespace().collect();
        let day = if f.len() == 4 { day_of(f[0]) } else { None };
        let day = match day {
            Some(d) if f[1] == "CHECKOUT" || f[1] == "RETURN" => d,
            _ => {
                self.errors.push(format!("{}: malformed event", no));
                return;
            }
        };
        let member = f[2];
        let id = f[3];
        let item = match items.get(id) {
            Some(item) => item,
            None => {
                self.errors.push(format!("{}: unknown item", no));
                return;
            }
        };
        if f[1] == "CHECKOUT" {
            if self.on_loan.contains_key(id) {
                self.errors.push(format!("{}: already on loan", no));
            } else if self.count_of(member) >= MAX_LOANS {
                self.errors.push(format!("{}: limit reached", no));
            } else {
                let loan = Loan {
                    item: id.to_string(),
                    member: member.to_string(),
                    due: day + catalog::period(&item.kind),
                };
                self.on_loan.insert(id.to_string(), loan);
                self.checkouts += 1;
            }
        } else {
            match self.on_loan.get(id) {
                None => self.errors.push(format!("{}: not on loan", no)),
                Some(loan) if loan.member != member => {
                    self.errors.push(format!("{}: wrong member", no))
                }
                Some(loan) => {
                    let due = loan.due;
                    self.on_loan.remove(id);
                    self.returns += 1;
                    let days = fines::late_days(day, due);
                    if days > 0 {
                        self.late += 1;
                        *self.fines.entry(member.to_string()).or_insert(0) +=
                            fines::fine(&item.kind, days);
                    }
                }
            }
        }
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

fn day_of(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |s: &str| -> Option<i64> {
        if s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    let y = digits(&text[0..4])?;
    let m = digits(&text[5..7])?;
    let d = digits(&text[8..10])?;
    if y < 1 || !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if d > last {
        return None;
    }
    Some(days_from_civil(y, m, d))
}
