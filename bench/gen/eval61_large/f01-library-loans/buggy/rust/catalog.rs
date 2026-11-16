use std::collections::HashMap;

pub struct Item {
    pub title: String,
    pub kind: String,
}

pub fn parse(text: &str) -> HashMap<String, Item> {
    let mut items = HashMap::new();
    for line in text.split('\n') {
        let parts: Vec<&str> = line.trim().split('|').collect();
        if parts.len() == 3 && period(parts[2].trim()) > 0 {
            items.insert(
                parts[0].trim().to_string(),
                Item {
                    title: parts[1].trim().to_string(),
                    kind: parts[2].trim().to_string(),
                },
            );
        }
    }
    items
}

pub fn period(kind: &str) -> i64 {
    match kind {
        "book" => 21,
        "dvd" | "magazine" => 7,
        _ => 0,
    }
}

pub fn rate(kind: &str) -> i64 {
    match kind {
        "book" => 10,
        "dvd" => 100,
        "magazine" => 5,
        _ => 0,
    }
}
