use crate::catalog;

const CAP: i64 = 2500;

pub fn late_days(returned: i64, due: i64) -> i64 {
    if returned >= due {
        returned - due
    } else {
        0
    }
}

pub fn fine(kind: &str, days: i64) -> i64 {
    (days * catalog::rate(kind)).min(CAP)
}

pub fn money(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}
