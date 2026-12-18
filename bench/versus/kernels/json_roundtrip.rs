// std-only Rust has no JSON: a small value type, a printer and a recursive-descent parser (the same shape as `json.Value`).
enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
    Items(Vec<Value>),
    Fields(Vec<(String, Value)>),
}
fn print(v: &Value, out: &mut String) {
    match v {
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Text(s) => {
            out.push('"');
            out.push_str(s);
            out.push('"')
        }
        Value::Items(xs) => {
            out.push('[');
            for (i, x) in xs.iter().enumerate() {
                if i > 0 {
                    out.push(',')
                }
                print(x, out)
            }
            out.push(']')
        }
        Value::Fields(fs) => {
            out.push('{');
            for (i, (k, x)) in fs.iter().enumerate() {
                if i > 0 {
                    out.push(',')
                }
                out.push('"');
                out.push_str(k);
                out.push_str("\":");
                print(x, out)
            }
            out.push('}')
        }
    }
}
struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}
impl<'a> Parser<'a> {
    fn string(&mut self) -> String {
        self.at += 1;
        let start = self.at;
        while self.s[self.at] != b'"' {
            self.at += 1
        }
        let t = String::from_utf8(self.s[start..self.at].to_vec()).unwrap();
        self.at += 1;
        t
    }
    fn value(&mut self) -> Value {
        match self.s[self.at] {
            b'[' => {
                self.at += 1;
                let mut xs = Vec::new();
                if self.s[self.at] == b']' {
                    self.at += 1;
                    return Value::Items(xs);
                }
                loop {
                    xs.push(self.value());
                    let c = self.s[self.at];
                    self.at += 1;
                    if c == b']' {
                        break;
                    }
                }
                Value::Items(xs)
            }
            b'{' => {
                self.at += 1;
                let mut fs = Vec::new();
                if self.s[self.at] == b'}' {
                    self.at += 1;
                    return Value::Fields(fs);
                }
                loop {
                    let k = self.string();
                    self.at += 1;
                    fs.push((k, self.value()));
                    let c = self.s[self.at];
                    self.at += 1;
                    if c == b'}' {
                        break;
                    }
                }
                Value::Fields(fs)
            }
            b'"' => Value::Text(self.string()),
            b't' => {
                self.at += 4;
                Value::Bool(true)
            }
            b'f' => {
                self.at += 5;
                Value::Bool(false)
            }
            _ => {
                let start = self.at;
                while self.at < self.s.len() && (self.s[self.at] == b'-' || self.s[self.at].is_ascii_digit()) {
                    self.at += 1
                }
                Value::Int(std::str::from_utf8(&self.s[start..self.at]).unwrap().parse().unwrap())
            }
        }
    }
}
fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    match v {
        Value::Fields(fs) => &fs.iter().find(|(k, _)| k == key).unwrap().1,
        _ => panic!("object expected"),
    }
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut items = Vec::new();
    for i in 0..n {
        let tags = Value::Items(vec![Value::Int((i % 7) as i64), Value::Int((i % 11) as i64)]);
        items.push(Value::Fields(vec![
            ("id".to_string(), Value::Int(i as i64)),
            ("name".to_string(), Value::Text(format!("item{i}"))),
            ("active".to_string(), Value::Bool(i % 3 == 0)),
            ("tags".to_string(), tags),
        ]))
    }
    let mut text = String::new();
    print(&Value::Items(items), &mut text);
    let v = Parser { s: text.as_bytes(), at: 0 }.value();
    let (mut ids, mut tags, mut active) = (0i64, 0i64, 0i64);
    if let Value::Items(xs) = &v {
        for item in xs {
            if let Value::Int(i) = get(item, "id") {
                ids += i
            }
            if let Value::Items(ts) = get(item, "tags") {
                for t in ts {
                    if let Value::Int(i) = t {
                        tags += i
                    }
                }
            }
            if let Value::Bool(true) = get(item, "active") {
                active += 1
            }
        }
    }
    println!("{} {} {} {}", text.len(), ids, tags, active);
}
