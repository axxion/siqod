use crate::store::{Store, Todo};

enum Json {
    Null,
    Bool(bool),
    Num,
    Str(String),
    Arr,
    Obj(Vec<(String, Json)>),
}

struct JsonParser {
    chars: Vec<char>,
    i: usize,
}

impl JsonParser {
    fn skip_ws(&mut self) {
        while self.i < self.chars.len() && " \t\n\r".contains(self.chars[self.i]) {
            self.i += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        let w: Vec<char> = word.chars().collect();
        if self.chars[self.i..].starts_with(&w) {
            self.i += w.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Option<Json> {
        self.skip_ws();
        let c = *self.chars.get(self.i)?;
        match c {
            '{' => self.object(),
            '[' => self.array(),
            '"' => self.string().map(Json::Str),
            't' if self.eat("true") => Some(Json::Bool(true)),
            'f' if self.eat("false") => Some(Json::Bool(false)),
            'n' if self.eat("null") => Some(Json::Null),
            '-' | '0'..='9' => self.number(),
            _ => None,
        }
    }

    fn digits(&mut self) -> bool {
        let start = self.i;
        while self.i < self.chars.len() && self.chars[self.i].is_ascii_digit() {
            self.i += 1;
        }
        self.i > start
    }

    fn number(&mut self) -> Option<Json> {
        if self.chars[self.i] == '-' {
            self.i += 1;
        }
        if self.chars.get(self.i) == Some(&'0') {
            self.i += 1;
        } else if !self.digits() {
            return None;
        }
        if self.chars.get(self.i) == Some(&'.') {
            self.i += 1;
            if !self.digits() {
                return None;
            }
        }
        if matches!(self.chars.get(self.i), Some('e') | Some('E')) {
            self.i += 1;
            if matches!(self.chars.get(self.i), Some('+') | Some('-')) {
                self.i += 1;
            }
            if !self.digits() {
                return None;
            }
        }
        Some(Json::Num)
    }

    fn hex4(&mut self) -> Option<u32> {
        let s: String = self.chars.get(self.i..self.i + 4)?.iter().collect();
        self.i += 4;
        if s.chars().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(&s, 16).ok()
        } else {
            None
        }
    }

    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let c = *self.chars.get(self.i)?;
            self.i += 1;
            match c {
                '"' => return Some(out),
                '\\' => {
                    let e = *self.chars.get(self.i)?;
                    self.i += 1;
                    match e {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut code = self.hex4()?;
                            if (0xD800..0xDC00).contains(&code)
                                && self.chars.get(self.i) == Some(&'\\')
                                && self.chars.get(self.i + 1) == Some(&'u')
                            {
                                let save = self.i;
                                self.i += 2;
                                match self.hex4() {
                                    Some(low) if (0xDC00..0xE000).contains(&low) => {
                                        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                    }
                                    _ => self.i = save,
                                }
                            }
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        _ => return None,
                    }
                }
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    fn array(&mut self) -> Option<Json> {
        self.i += 1;
        self.skip_ws();
        if self.chars.get(self.i) == Some(&']') {
            self.i += 1;
            return Some(Json::Arr);
        }
        loop {
            self.value()?;
            self.skip_ws();
            match self.chars.get(self.i)? {
                ',' => self.i += 1,
                ']' => {
                    self.i += 1;
                    return Some(Json::Arr);
                }
                _ => return None,
            }
        }
    }

    fn object(&mut self) -> Option<Json> {
        self.i += 1;
        let mut members = Vec::new();
        self.skip_ws();
        if self.chars.get(self.i) == Some(&'}') {
            self.i += 1;
            return Some(Json::Obj(members));
        }
        loop {
            self.skip_ws();
            if self.chars.get(self.i) != Some(&'"') {
                return None;
            }
            let key = self.string()?;
            self.skip_ws();
            if self.chars.get(self.i) != Some(&':') {
                return None;
            }
            self.i += 1;
            let v = self.value()?;
            members.push((key, v));
            self.skip_ws();
            match self.chars.get(self.i)? {
                ',' => self.i += 1,
                '}' => {
                    self.i += 1;
                    return Some(Json::Obj(members));
                }
                _ => return None,
            }
        }
    }
}

fn parse_json(body: &str) -> Option<Json> {
    let mut p = JsonParser { chars: body.chars().collect(), i: 0 };
    let v = p.value()?;
    p.skip_ws();
    if p.i < p.chars.len() {
        return None;
    }
    Some(v)
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if !(' '..='~').contains(&c) => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn dump_todo(t: &Todo) -> String {
    format!("{{\"id\":{},\"title\":{},\"done\":{}}}", t.id, quote(&t.title), t.done)
}

fn failure(status: u16, message: &str) -> (u16, String) {
    (status, format!("{{\"error\":{}}}", quote(message)))
}

fn unquote(s: &str) -> String {
    let bytes = s.replace('+', " ").into_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(v) = h.filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())) {
                out.push(u8::from_str_radix(v, 16).unwrap());
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_done(query: &str) -> Option<bool> {
    for pair in query.split('&') {
        if let Some((name, value)) = pair.split_once('=') {
            if unquote(name) == "done" && !value.is_empty() {
                return match unquote(value).as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                };
            }
        }
    }
    None
}

fn parse_body(body: &str) -> Option<Vec<(String, Json)>> {
    match parse_json(body) {
        Some(Json::Obj(members)) => Some(members),
        _ => None,
    }
}

fn field<'a>(v: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    v.iter().rev().find(|(k, _)| k == key).map(|(_, x)| x)
}

fn text_of(v: &[(String, Json)], key: &str) -> Option<String> {
    match field(v, key) {
        Some(Json::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn bool_of(v: &[(String, Json)], key: &str) -> Option<bool> {
    match field(v, key) {
        Some(Json::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn create(store: &mut Store, body: &str) -> (u16, String) {
    let title = parse_body(body).and_then(|v| text_of(&v, "title"));
    match title {
        Some(t) if !t.trim().is_empty() => (201, dump_todo(&store.add(t))),
        _ => failure(400, "title required"),
    }
}

fn change(store: &mut Store, id: u64, body: &str) -> (u16, String) {
    if store.find(id).is_none() {
        return failure(404, "not found");
    }
    let v = match parse_body(body) {
        Some(v) => v,
        None => return failure(400, "bad json"),
    };
    match store.update(id, text_of(&v, "title"), bool_of(&v, "done")) {
        Some(t) => (200, dump_todo(&t)),
        None => failure(404, "not found"),
    }
}

fn by_id(store: &mut Store, method: &str, id_text: &str, body: &str) -> (u16, String) {
    if id_text.is_empty() || !id_text.bytes().all(|b| b.is_ascii_digit()) {
        return failure(400, "bad id");
    }
    let id: u64 = id_text.parse().unwrap_or(u64::MAX);
    match method {
        "GET" => match store.find(id) {
            Some(t) => (200, dump_todo(t)),
            None => failure(404, "not found"),
        },
        "PATCH" => change(store, id, body),
        "DELETE" => {
            if store.find(id).is_none() {
                return failure(404, "not found");
            }
            store.remove(id);
            (204, String::new())
        }
        _ => failure(405, "method not allowed"),
    }
}

pub fn handle(store: &mut Store, method: &str, path: &str, query: &str, body: &str) -> (u16, String) {
    let parts: Vec<&str> = path.split('/').collect();
    if path == "/todos" {
        return match method {
            "GET" => {
                let items: Vec<String> = store.list(query_done(query)).iter().map(dump_todo).collect();
                (200, format!("[{}]", items.join(",")))
            }
            "POST" => create(store, body),
            _ => failure(405, "method not allowed"),
        };
    }
    if parts.len() == 3 && parts[1] == "todos" {
        return by_id(store, method, parts[2], body);
    }
    failure(404, "no route")
}
