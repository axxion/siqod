//! The language server, driven as a process over standard input and output.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use common::json::{self, Value};

struct Client {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    next_id: i64,
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(common::siq()).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Client { child, stdin, out, next_id: 1 }
    }

    fn send(&mut self, body: &str) {
        write!(self.stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut length = 0;
        loop {
            let mut line = String::new();
            self.out.read_line(&mut line).unwrap();
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length:") {
                length = n.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        self.out.read_exact(&mut body).unwrap();
        json::parse(std::str::from_utf8(&body).unwrap()).unwrap()
    }

    fn request(&mut self, method: &str, params: &str) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}"));
        let reply = self.read();
        assert_eq!(reply.get("id").and_then(Value::as_i64), Some(id));
        reply
    }

    fn notify(&mut self, method: &str, params: &str) {
        self.send(&format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\",\"params\":{params}}}"));
    }

    fn open(&mut self, uri: &str, text: &str) -> Value {
        self.notify("textDocument/didOpen", &format!("{{\"textDocument\":{{\"uri\":{},\"languageId\":\"siqod\",\"version\":1,\"text\":{}}}}}", json::str(uri), json::str(text)));
        self.read()
    }
}

fn diagnostics(notification: &Value) -> &[Value] {
    assert_eq!(notification.get("method").and_then(Value::as_str), Some("textDocument/publishDiagnostics"));
    notification.get("params").unwrap().get("diagnostics").unwrap().as_array().unwrap()
}

#[test]
fn diagnostics_hover_formatting_and_shutdown() {
    let mut c = Client::start();
    let init = c.request("initialize", "{\"capabilities\":{}}");
    let caps = init.get("result").unwrap().get("capabilities").unwrap();
    assert_eq!(caps.get("hoverProvider"), Some(&Value::Bool(true)));
    c.notify("initialized", "{}");

    // A misspelled name: one error with an exact, unsafe (guessed) fix.
    let uri = "file:///t.sq";
    let n = c.open(uri, "fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\npub fn main() {\n    let _t = totl([1, 2])\n}\n");
    let ds = diagnostics(&n);
    assert_eq!(ds.len(), 1, "{ds:?}");
    let d = &ds[0];
    assert_eq!(d.get("code").and_then(Value::as_str), Some("E0200"));
    assert_eq!(d.get("severity").and_then(Value::as_i64), Some(1));
    let start = d.get("range").unwrap().get("start").unwrap();
    assert_eq!((start.get("line").and_then(Value::as_i64), start.get("character").and_then(Value::as_i64)), (Some(4), Some(13)));
    let data = d.get("data").unwrap();
    assert_eq!(data.get("safe"), Some(&Value::Bool(false)));
    assert_eq!(data.get("edits").unwrap().as_array().unwrap()[0].get("newText").and_then(Value::as_str), Some("total"));

    // Fixing the text clears the diagnostics.
    c.notify(
        "textDocument/didChange",
        &format!("{{\"textDocument\":{{\"uri\":{},\"version\":2}},\"contentChanges\":[{{\"text\":{}}}]}}", json::str(uri), json::str("fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\npub fn main() {\n    let _t = total([1, 2])\n}\n")),
    );
    assert!(diagnostics(&c.read()).is_empty());

    // Hover shows the type under the cursor.
    let hover = c.request("textDocument/hover", &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":4,\"character\":13}}}}", json::str(uri)));
    let value = hover.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap();
    assert!(value.contains("|List[Int]| -> Int"), "{value}");
    let nowhere = c.request("textDocument/hover", &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":40,\"character\":0}}}}", json::str(uri)));
    assert_eq!(nowhere.get("result"), Some(&Value::Null));

    // Formatting returns one edit for the whole document, and none when it is formatted.
    let messy = "fn  f( ) ->Int{\n 1\n}\n";
    c.open("file:///m.sq", messy);
    let edits = c.request("textDocument/formatting", "{\"textDocument\":{\"uri\":\"file:///m.sq\"},\"options\":{}}");
    let edit = &edits.get("result").unwrap().as_array().unwrap()[0];
    assert_eq!(edit.get("newText").and_then(Value::as_str), Some("fn f()->Int{\n1\n}\n"));
    c.open("file:///ok.sq", "fn f()->Int{\n1\n}\n");
    let none = c.request("textDocument/formatting", "{\"textDocument\":{\"uri\":\"file:///ok.sq\"},\"options\":{}}");
    assert!(none.get("result").unwrap().as_array().unwrap().is_empty());

    // Closing a document clears its diagnostics; unknown requests are errors.
    c.notify("textDocument/didClose", "{\"textDocument\":{\"uri\":\"file:///m.sq\"}}");
    assert!(diagnostics(&c.read()).is_empty());
    let unknown = c.request("textDocument/nonsense", "{}");
    assert_eq!(unknown.get("error").unwrap().get("code").and_then(Value::as_i64), Some(-32601));

    c.request("shutdown", "null");
    c.notify("exit", "null");
    assert!(c.child.wait().unwrap().success());
}

/// C35: a name in a type position that is no type (a function, a variant, a path of three names) is E0202 in the
/// editor too, at the path, with the guessed fix of a variant to its enum.
#[test]
fn names_that_are_no_type_are_reported_in_the_editor() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    c.notify("initialized", "{}");
    let src = "enum Shape {\n    Circle(Float)\n}\nfn helper() -> Int {\n    1\n}\nfn a(_x: helper) -> Int {\n    1\n}\nfn b(_x: Shape.Circle) -> Int {\n    1\n}\nfn d(_x: math.sub.Nope) -> Int {\n    1\n}\npub fn main() {}\n";
    let n = c.open("file:///t.sq", src);
    let ds = diagnostics(&n);
    let line = |d: &Value| d.get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64).unwrap();
    let codes: Vec<(&str, i64)> = ds.iter().map(|d| (d.get("code").and_then(Value::as_str).unwrap(), line(d))).collect();
    assert!(codes.contains(&("E0202", 6)) && codes.contains(&("E0202", 9)) && codes.contains(&("E0202", 12)), "{codes:?}");
    let variant = ds.iter().find(|d| d.get("code").and_then(Value::as_str) == Some("E0202") && line(d) == 9).unwrap();
    assert_eq!(variant.get("data").unwrap().get("edits").unwrap().as_array().unwrap()[0].get("newText").and_then(Value::as_str), Some("Shape"));
    finish(c);
}

/// A document of 100,000 levels of parentheses (7.23): one diagnostic, short, and the server goes on.
#[test]
fn a_document_nested_without_end_has_one_diagnostic() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    c.notify("initialized", "{}");
    let uri = "file:///deep.sq";
    let text = format!("fn main(){{\nprint({}1{})\n}}\n", "(".repeat(100_000), ")".repeat(100_000));
    let published = c.open(uri, &text);
    let ds = diagnostics(&published);
    assert_eq!(ds.len(), 1, "{} diagnostics", ds.len());
    assert_eq!(ds[0].get("code").and_then(Value::as_str), Some("E0114"));
    assert!(ds[0].get("message").and_then(Value::as_str).unwrap().len() < 500);
    // The server still answers.
    let reply = c.request("textDocument/documentSymbol", &format!("{{\"textDocument\":{{\"uri\":{}}}}}", json::str(uri)));
    assert!(reply.get("id").is_some());
    finish(c);
}

#[test]
fn syntax_errors_and_non_ascii_positions() {
    let mut c = Client::start();
    c.request("initialize", "{}");
    // Positions are UTF-16 columns: the emoji takes two units.
    let n = c.open("file:///u.sq", "pub fn main() {\n    let _s = \"😀\" +\n}\n");
    let ds = diagnostics(&n);
    assert!(!ds.is_empty());
    for d in ds {
        let end = d.get("range").unwrap().get("end").unwrap();
        assert!(end.get("line").and_then(Value::as_i64).unwrap() <= 2);
    }
    // Ending without `shutdown` is an error exit.
    c.notify("exit", "null");
    assert!(!c.child.wait().unwrap().success());
}

const PROJECT: &str = "use std.fs\nuse std.math\n\n/// A point.\nstruct Point {\n    x: Int\n    y: Int\n}\n\nenum Shape {\n    Dot\n    Circle(Float)\n}\n\nimpl Point {\n    fn norm(self) -> Int {\n        self.x + self.y\n    }\n}\n\nfn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\n\npub fn main() !fs {\n    let p = Point { x: 1, y: 2 }\n    let n = p.norm()\n    let ys = [n, 3]\n    let _t = total(ys)\n    let _s = Shape.Dot\n    let _e = fs.exists(\"x\")\n    let _m = math.max(1, 2)\n}\n";

fn locate(c: &mut Client, method: &str, uri: &str, line: u32, character: u32) -> Value {
    c.request(method, &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{line},\"character\":{character}}}}}", json::str(uri)))
}

fn labels(reply: &Value) -> Vec<String> {
    reply.get("result").unwrap().as_array().unwrap().iter().map(|i| i.get("label").and_then(Value::as_str).unwrap().to_string()).collect()
}

fn finish(mut c: Client) {
    c.request("shutdown", "null");
    c.notify("exit", "null");
    assert!(c.child.wait().unwrap().success());
}

fn change(c: &mut Client, uri: &str, text: &str) {
    c.notify("textDocument/didChange", &format!("{{\"textDocument\":{{\"uri\":{},\"version\":2}},\"contentChanges\":[{{\"text\":{}}}]}}", json::str(uri), json::str(text)));
    c.read();
}

#[test]
fn definitions_and_symbols() {
    let mut c = Client::start();
    c.request("initialize", "{}");
    let uri = "file:///p.sq";
    assert!(diagnostics(&c.open(uri, PROJECT)).is_empty());
    let line_of = |needle: &str| PROJECT.lines().position(|l| l.contains(needle)).unwrap() as i64;
    let start = |r: &Value| {
        let s = r.get("result").unwrap().get("range").unwrap().get("start").unwrap();
        (s.get("line").and_then(Value::as_i64).unwrap(), s.get("character").and_then(Value::as_i64).unwrap())
    };
    // A function, a local, a method and a type, each from a use.
    let call = line_of("let _t = total(ys)") as u32;
    assert_eq!(start(&locate(&mut c, "textDocument/definition", uri, call, 15)), (line_of("fn total"), 3));
    assert_eq!(start(&locate(&mut c, "textDocument/definition", uri, call, 21)), (line_of("let ys"), 8));
    let norm = line_of("let n = p.norm()") as u32;
    assert_eq!(start(&locate(&mut c, "textDocument/definition", uri, norm, 16)), (line_of("fn norm"), 7));
    let lit = line_of("let p = Point") as u32;
    assert_eq!(start(&locate(&mut c, "textDocument/definition", uri, lit, 14)), (line_of("struct Point"), 7));
    // A library name has no definition in the file.
    let exists = line_of("fs.exists") as u32;
    assert_eq!(locate(&mut c, "textDocument/definition", uri, exists, 20).get("result"), Some(&Value::Null));

    let symbols = c.request("textDocument/documentSymbol", &format!("{{\"textDocument\":{{\"uri\":{}}}}}", json::str(uri)));
    let list = symbols.get("result").unwrap().as_array().unwrap();
    let top: Vec<(String, i64)> = list.iter().map(|s| (s.get("name").and_then(Value::as_str).unwrap().to_string(), s.get("kind").and_then(Value::as_i64).unwrap())).collect();
    assert_eq!(top, [("Point".into(), 23), ("Shape".into(), 10), ("impl Point".into(), 5), ("total".into(), 12), ("main".into(), 12)]);
    let children = |i: usize| -> Vec<String> { list[i].get("children").unwrap().as_array().unwrap().iter().map(|s| s.get("name").and_then(Value::as_str).unwrap().to_string()).collect() };
    assert_eq!(children(0), ["x", "y"]);
    assert_eq!(children(1), ["Dot", "Circle"]);
    assert_eq!(children(2), ["norm"]);
    finish(c);
}

#[test]
fn code_actions_offer_the_fixes() {
    let mut c = Client::start();
    c.request("initialize", "{}");
    let uri = "file:///f.sq";
    let n = c.open(uri, "fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\npub fn main() {\n    let _t = totl([1])\n    let unused = 1\n}\n");
    assert_eq!(diagnostics(&n).len(), 2);
    let ask = |c: &mut Client, l1: u32, c1: u32, l2: u32, c2: u32| {
        c.request("textDocument/codeAction", &format!("{{\"textDocument\":{{\"uri\":{}}},\"range\":{{\"start\":{{\"line\":{l1},\"character\":{c1}}},\"end\":{{\"line\":{l2},\"character\":{c2}}}}},\"context\":{{\"diagnostics\":[]}}}}", json::str(uri)))
    };
    // The cursor on the misspelled name gets the spelling fix, not the other one.
    let r = ask(&mut c, 4, 15, 4, 15);
    let actions = r.get("result").unwrap().as_array().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].get("kind").and_then(Value::as_str), Some("quickfix"));
    assert_eq!(actions[0].get("title").and_then(Value::as_str), Some("E0200: change to `total`"));
    let edits = actions[0].get("edit").unwrap().get("changes").unwrap().get(uri).unwrap().as_array().unwrap();
    assert_eq!(edits[0].get("newText").and_then(Value::as_str), Some("total"));
    // A range over the whole file offers both; only the unused-binding fix is preferred.
    let r = ask(&mut c, 0, 0, 7, 0);
    let actions = r.get("result").unwrap().as_array().unwrap();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions.iter().filter(|a| a.get("isPreferred") == Some(&Value::Bool(true))).count(), 1);
    finish(c);
}

/// 7.10: a patch with `todo()` placeholders carries them as `holes` in the data of the diagnostic, and its action says what to fill.
#[test]
fn placeholders_travel_with_the_patch() {
    let mut c = Client::start();
    c.request("initialize", "{}");
    let uri = "file:///h.sq";
    let n = c.open(uri, "struct P {
    x: Int
    y: Int
}
pub fn main() {
    let p = P { x: 1 }
    print(\"{p.x}\")
}
");
    let ds = diagnostics(&n);
    assert_eq!(ds.len(), 1, "{ds:?}");
    let data = ds[0].get("data").unwrap();
    assert_eq!(data.get("safe"), Some(&Value::Bool(false)));
    let holes = data.get("holes").unwrap().as_array().unwrap();
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].get("name").and_then(Value::as_str), Some("y"));
    assert_eq!(holes[0].get("ty").and_then(Value::as_str), Some("Int"));
    let r = c.request("textDocument/codeAction", &format!("{{\"textDocument\":{{\"uri\":{}}},\"range\":{{\"start\":{{\"line\":5,\"character\":12}},\"end\":{{\"line\":5,\"character\":12}}}},\"context\":{{\"diagnostics\":[]}}}}", json::str(uri)));
    let actions = r.get("result").unwrap().as_array().unwrap();
    assert_eq!(actions[0].get("title").and_then(Value::as_str), Some("E0402: apply the patch, then fill y: Int"));
    assert_eq!(actions[0].get("isPreferred"), Some(&Value::Bool(false)));
    finish(c);
}

#[test]
fn completion_of_names_and_members() {
    let mut c = Client::start();
    c.request("initialize", "{}");
    let uri = "file:///c.sq";
    c.open(uri, PROJECT);
    let line_of = |text: &str, needle: &str| text.lines().position(|l| l.contains(needle)).unwrap() as u32;
    // Each step edits a fresh copy of the project, as a person types one thing at a time.
    let try_at = |c: &mut Client, from: &str, to: &str, col: u32| -> Vec<String> {
        let text = PROJECT.replace(from, to);
        change(c, uri, &text);
        let at = line_of(&text, to);
        labels(&locate(c, "textDocument/completion", uri, at, col))
    };
    // `fs.re` -> the module's members, filtered by the prefix typed so far.
    assert_eq!(try_at(&mut c, "let _e = fs.exists(\"x\")", "let _e = fs.re", 18), ["read_text", "read_bytes", "remove", "rename", "remove_dir", "read_range"]);
    // `Shape.` -> variants.
    assert_eq!(try_at(&mut c, "let _s = Shape.Dot", "let _s = Shape.", 19), ["Dot", "Circle"]);
    // A value of a user struct -> fields and methods.
    let mut got = try_at(&mut c, "let n = p.norm()", "let n = p.", 14);
    got.sort();
    assert_eq!(got, ["norm", "x", "y"]);
    // A list -> list methods, by prefix.
    assert_eq!(try_at(&mut c, "let _t = total(ys)", "let _t = ys.pu", 18), ["push"]);
    // Plain names: items and the locals of the function, by prefix.
    c.open("file:///n.sq", "use std.fs\nfn alpha() -> Int {\n    1\n}\npub fn main() {\n    let apple = alpha()\n    let _b = a\n}\n");
    let mut got = labels(&locate(&mut c, "textDocument/completion", "file:///n.sq", 6, 14));
    got.sort();
    assert_eq!(got, ["alpha", "apple"]);
    finish(c);
}
