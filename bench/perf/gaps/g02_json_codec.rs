// g02_json_codec.rs: std-only JSON encode & decode of 5,000 structured records
struct Record {
    id: i64,
    name: String,
    score: i64,
    active: bool,
}

fn encode(r: &Record) -> String {
    format!("{{\"id\":{},\"name\":\"{}\",\"score\":{},\"active\":{}}}", r.id, r.name, r.score, r.active)
}

fn decode(s: &str) -> Record {
    let mut id = 0i64;
    let mut name = String::new();
    let mut score = 0i64;
    let mut active = false;
    let inner = s.trim().trim_start_matches('{').trim_end_matches('}');
    for part in inner.split(',') {
        let mut kv = part.splitn(2, ':');
        let k = kv.next().unwrap().trim().trim_matches('"');
        let v = kv.next().unwrap().trim();
        match k {
            "id" => id = v.parse().unwrap(),
            "name" => name = v.trim_matches('"').to_string(),
            "score" => score = v.parse().unwrap(),
            "active" => active = v == "true",
            _ => {}
        }
    }
    Record { id, name, score, active }
}

fn main() {
    let div: i64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 5000 / div;
    let mut acc: i64 = 0;
    for i in 0..n {
        let r = Record { id: i, name: format!("user_{}", i % 997), score: (i * 37) % 10000, active: (i & 1) == 0 };
        let encoded = encode(&r);
        let dec = decode(&encoded);
        acc = (acc + dec.id + dec.score + dec.name.len() as i64 + if dec.active { 1 } else { 0 }) % 1000000007;
    }
    println!("{}", acc);
}
