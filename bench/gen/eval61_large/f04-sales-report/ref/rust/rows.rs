pub struct Row {
    pub date: String,
    pub region: String,
    pub product: String,
    pub qty: i64,
    pub cents: i64,
}

fn split_fields(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cur.push('"');
                    i += 1;
                } else {
                    quoted = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        i += 1;
    }
    fields.push(cur);
    fields
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_cents(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.len() > 2 || !is_digits(parts[0]) {
        return None;
    }
    let whole: i64 = parts[0].parse().ok()?;
    if parts.len() == 1 {
        return Some(whole * 100);
    }
    let frac = parts[1];
    if !is_digits(frac) || frac.len() > 2 {
        return None;
    }
    let f: i64 = frac.parse().ok()?;
    Some(whole * 100 + if frac.len() == 1 { f * 10 } else { f })
}

fn parse_row(line: &str) -> Option<Row> {
    let f = split_fields(line);
    if f.len() != 5 {
        return None;
    }
    let qty = f[3].trim();
    let cents = parse_cents(&f[4])?;
    if !is_digits(qty) || f[0].trim().chars().count() != 10 {
        return None;
    }
    let qty: i64 = qty.parse().ok()?;
    if qty <= 0 {
        return None;
    }
    Some(Row {
        date: f[0].trim().to_string(),
        region: f[1].trim().to_string(),
        product: f[2].trim().to_string(),
        qty,
        cents,
    })
}

pub fn parse(text: &str) -> (Vec<Row>, usize) {
    let text = text.replace('\r', "");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut rows = Vec::new();
    let mut skipped = 0;
    for line in &lines[1..] {
        if !line.trim().is_empty() {
            match parse_row(line) {
                Some(row) => rows.push(row),
                None => skipped += 1,
            }
        }
    }
    (rows, skipped)
}
