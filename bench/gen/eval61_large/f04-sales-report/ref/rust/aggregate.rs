use std::collections::BTreeMap;

use crate::rows::Row;

#[derive(Default)]
pub struct Group {
    pub count: i64,
    pub cents: i64,
}

pub fn total(rows: &[Row]) -> i64 {
    rows.iter().map(|r| r.qty * r.cents).sum()
}

pub fn group_by<F: Fn(&Row) -> String>(rows: &[Row], key: F) -> Vec<(String, Group)> {
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for r in rows {
        let g = groups.entry(key(r)).or_default();
        g.count += 1;
        g.cents += r.qty * r.cents;
    }
    groups.into_iter().collect()
}

pub fn average(g: &Group) -> i64 {
    (2 * g.cents + g.count) / (2 * g.count)
}

pub fn top_products(rows: &[Row], n: usize) -> Vec<(String, i64)> {
    let mut all: Vec<(String, i64)> = group_by(rows, |r| r.product.clone())
        .into_iter()
        .map(|(name, g)| (name, g.cents))
        .collect();
    all.sort_by(|a, b| (-a.1, &a.0).cmp(&(-b.1, &b.0)));
    all.truncate(n);
    all
}
