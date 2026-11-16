use crate::aggregate;
use crate::rows::Row;

fn money(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

pub fn report(rows: &[Row], skipped: usize) -> Vec<String> {
    let mut out = vec![
        format!("rows: {} (skipped {})", rows.len(), skipped),
        format!("revenue: {}", money(aggregate::total(rows))),
        "-- regions --".to_string(),
    ];
    for (name, g) in aggregate::group_by(rows, |r| r.region.clone()) {
        out.push(format!(
            "{}: {} orders, revenue {}, avg {}",
            name,
            g.count,
            money(g.cents),
            money(aggregate::average(&g))
        ));
    }
    out.push("-- months --".to_string());
    for (name, g) in aggregate::group_by(rows, |r| r.date.chars().take(7).collect()) {
        out.push(format!("{}: {}", name, money(g.cents)));
    }
    out.push("-- top products --".to_string());
    for (i, (name, cents)) in aggregate::top_products(rows, 3).iter().enumerate() {
        out.push(format!("{}. {} {}", i + 1, name, money(*cents)));
    }
    out
}
