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
        Client::start_with_env(&[])
    }

    fn start_with_env(extra: &[(&str, &str)]) -> Client {
        let mut cmd = Command::new(common::siq());
        cmd.arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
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

/// A header line of another name, or one that only looks like a length, is passed over, also when byte 15, where the
/// length's name would end, is inside a character.
#[test]
fn a_header_line_with_a_character_across_byte_15_is_passed_over() {
    let mut c = Client::start();
    write!(c.stdin, "abcdefghijklmné: 1\r\nContent-Lengt€: 2\r\n").unwrap();
    c.request("initialize", "{\"capabilities\":{}}");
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

fn path_to_uri(path: &std::path::Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

struct ScratchDir(std::path::PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let base = std::env::var_os("SIQOD_TEST_TMP")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("siqod-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ScratchDir(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn utf16_to_byte(line: &str, col: usize) -> usize {
    let mut units = 0;
    for (idx, ch) in line.char_indices() {
        if units >= col {
            return idx;
        }
        units += ch.len_utf16();
    }
    line.len()
}

fn line_col_to_byte(text: &str, line: usize, col: usize) -> usize {
    let mut off = 0;
    for (i, l) in text.split('\n').enumerate() {
        let trimmed = l.strip_suffix('\r').unwrap_or(l);
        if i == line {
            return off + utf16_to_byte(trimmed, col);
        }
        off += l.len() + 1;
    }
    text.len()
}

fn apply_edits(text: &str, edits: &[Value]) -> String {
    let mut ranges: Vec<(usize, usize, String)> = edits
        .iter()
        .map(|e| {
            let r = e.get("range").unwrap();
            let s = r.get("start").unwrap();
            let en = r.get("end").unwrap();
            let lo = line_col_to_byte(
                text,
                s.get("line").and_then(Value::as_i64).unwrap() as usize,
                s.get("character").and_then(Value::as_i64).unwrap() as usize,
            );
            let hi = line_col_to_byte(
                text,
                en.get("line").and_then(Value::as_i64).unwrap() as usize,
                en.get("character").and_then(Value::as_i64).unwrap() as usize,
            );
            let new_text = e.get("newText").and_then(Value::as_str).unwrap().to_string();
            (lo, hi, new_text)
        })
        .collect();
    ranges.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut out = text.to_string();
    for (lo, hi, rep) in ranges {
        out.replace_range(lo..hi, &rep);
    }
    out
}

#[test]
fn capabilities_advertise_navigation_and_refactoring() {
    let mut c = Client::start();
    let init = c.request("initialize", "{\"capabilities\":{}}");
    let caps = init.get("result").unwrap().get("capabilities").unwrap();
    assert_eq!(caps.get("referencesProvider"), Some(&Value::Bool(true)));
    assert_eq!(
        caps.get("renameProvider").and_then(|v| v.get("prepareProvider")),
        Some(&Value::Bool(true))
    );
    assert_eq!(caps.get("documentHighlightProvider"), Some(&Value::Bool(true)));
    assert_eq!(caps.get("workspaceSymbolProvider"), Some(&Value::Bool(true)));
    assert!(caps.get("signatureHelpProvider").is_some());
    finish(c);
}

#[test]
fn references_and_highlights_respect_scopes_and_types() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    let src = "\
struct Foo {
    val: Int
}
struct Bar {
    val: Int
}
impl Foo {
    fn score(self) -> Int {
        self.val + 1
    }
}
impl Bar {
    fn score(self) -> Int {
        self.val + 2
    }
}
fn shadow_demo() -> Int {
    var x = 1
    x = x + 2
    let inner = {
        let x = 10
        x + 1
    }
    x + inner
}
pub fn main() {
    let f = Foo { val: 3 }
    let b = Bar { val: 4 }
    let _r = f.score() + b.score() + shadow_demo()
}
test \"demo\" {
    let f = Foo { val: 5 }
    assert f.score() == 6
}
";
    let uri = "file:///scopes.sq";
    assert!(diagnostics(&c.open(uri, src)).is_empty());

    // Outer `x` (line 17, col 8): decl (line 17), write (line 18 col 4), read (line 18 col 8), read (line 23 col 4).
    // Inner shadowed `x` (lines 20-21) must NOT be included.
    let refs_with_decl = c.request(
        "textDocument/references",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":17,\"character\":8}},\"context\":{{\"includeDeclaration\":true}}}}",
            json::str(uri)
        ),
    );
    let locs = refs_with_decl.get("result").unwrap().as_array().unwrap();
    let lines: Vec<i64> = locs.iter().map(|l| l.get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64).unwrap()).collect();
    assert_eq!(lines, vec![17, 18, 18, 23], "outer x refs: {locs:?}");

    let refs_no_decl = c.request(
        "textDocument/references",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":17,\"character\":8}},\"context\":{{\"includeDeclaration\":false}}}}",
            json::str(uri)
        ),
    );
    let locs_no = refs_no_decl.get("result").unwrap().as_array().unwrap();
    assert_eq!(locs_no.len(), 3, "outer x without decl: {locs_no:?}");

    // DocumentHighlight distinguishes Write (3) vs Read (2).
    let hl = locate(&mut c, "textDocument/documentHighlight", uri, 17, 8);
    let hls = hl.get("result").unwrap().as_array().unwrap();
    let kinds: Vec<(i64, i64)> = hls
        .iter()
        .map(|h| {
            (
                h.get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64).unwrap(),
                h.get("kind").and_then(Value::as_i64).unwrap(),
            )
        })
        .collect();
    assert_eq!(kinds, vec![(17, 3), (18, 3), (18, 2), (23, 2)], "highlights: {hls:?}");

    // `Foo.score` (line 7, col 7): must include `f.score()` in main (line 28) and test block (line 32), NOT `b.score()`.
    let mrefs = c.request(
        "textDocument/references",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":7,\"character\":7}},\"context\":{{\"includeDeclaration\":true}}}}",
            json::str(uri)
        ),
    );
    let mlines: Vec<i64> = mrefs
        .get("result")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64).unwrap())
        .collect();
    assert_eq!(mlines, vec![7, 28, 32], "Foo.score refs: {mrefs:?}");

    // `Foo.val` (line 1, col 4): must include `self.val` in `impl Foo` (line 8), `Foo { val: 3 }` (line 26), `Foo { val: 5 }` (line 31), NOT `Bar.val`.
    let frefs = c.request(
        "textDocument/references",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":1,\"character\":4}},\"context\":{{\"includeDeclaration\":true}}}}",
            json::str(uri)
        ),
    );
    let flines: Vec<i64> = frefs
        .get("result")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64).unwrap())
        .collect();
    assert_eq!(flines, vec![1, 8, 26, 31], "Foo.val refs: {frefs:?}");

    finish(c);
}

#[test]
fn multifile_package_references_rename_and_use_alias() {
    let scratch = ScratchDir::new("lsp_multifile");
    let dir = &scratch.0;
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("siq.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n",
    )
    .unwrap();
    let alpha_src = "pub fn compute(n: Int) -> Int {\n    n * 2\n}\n";
    let beta_src = "pub fn compute(n: Int) -> Int {\n    n * 3\n}\n";
    let main_src = "\
use pkg.alpha as a
use pkg.beta as b
pub fn main() {
    let _x = a.compute(5) + b.compute(5)
}
test \"check_both\" {
    assert a.compute(4) == 8
    assert b.compute(4) == 12
}
";
    let alpha_path = dir.join("src/alpha.sq");
    let beta_path = dir.join("src/beta.sq");
    let main_path = dir.join("src/main.sq");
    std::fs::write(&alpha_path, alpha_src).unwrap();
    std::fs::write(&beta_path, beta_src).unwrap();
    std::fs::write(&main_path, main_src).unwrap();

    let alpha_uri = path_to_uri(&alpha_path);
    let beta_uri = path_to_uri(&beta_path);
    let main_uri = path_to_uri(&main_path);

    let mut c = Client::start();
    c.request(
        "initialize",
        &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&path_to_uri(&dir))),
    );
    c.open(&alpha_uri, alpha_src);
    c.open(&main_uri, main_src);

    // References of `alpha.compute` must span `alpha.sq` and `main.sq` (including `test`), NEVER `beta.sq`.
    let refs = c.request(
        "textDocument/references",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":0,\"character\":8}},\"context\":{{\"includeDeclaration\":true}}}}",
            json::str(&alpha_uri)
        ),
    );
    let locs = refs.get("result").unwrap().as_array().unwrap();
    assert_eq!(locs.len(), 3, "alpha.compute refs: {locs:?}");
    assert!(locs.iter().all(|l| l.get("uri").and_then(Value::as_str) != Some(beta_uri.as_str())));

    // prepareRename + rename `alpha.compute` -> `double_it` across both files.
    let prep = locate(&mut c, "textDocument/prepareRename", &alpha_uri, 0, 8);
    assert_eq!(prep.get("result").unwrap().get("placeholder").and_then(Value::as_str), Some("compute"));

    let ren = c.request(
        "textDocument/rename",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":0,\"character\":8}},\"newName\":\"double_it\"}}",
            json::str(&alpha_uri)
        ),
    );
    let changes = ren.get("result").unwrap().get("changes").unwrap();
    let alpha_edits = changes.get(&alpha_uri).unwrap().as_array().unwrap();
    let main_edits = changes.get(&main_uri).unwrap().as_array().unwrap();
    assert!(changes.get(&beta_uri).is_none(), "beta.sq must not be modified");
    let new_alpha = apply_edits(alpha_src, alpha_edits);
    let new_main = apply_edits(main_src, main_edits);
    assert!(new_alpha.contains("pub fn double_it("));
    assert!(new_main.contains("a.double_it(5)"));
    assert!(new_main.contains("b.compute(5)"));
    assert!(new_main.contains("a.double_it(4) == 8"));

    // Apply to disk and verify `siq check` and `siq test` still pass!
    std::fs::write(&alpha_path, &new_alpha).unwrap();
    std::fs::write(&main_path, &new_main).unwrap();
    change(&mut c, &alpha_uri, &new_alpha);
    change(&mut c, &main_uri, &new_main);

    // Rename `use pkg.alpha as a` alias `a` -> `al`.
    let ren_alias = c.request(
        "textDocument/rename",
        &format!(
            "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":0,\"character\":17}},\"newName\":\"al\"}}",
            json::str(&main_uri)
        ),
    );
    let alias_edits = ren_alias.get("result").unwrap().get("changes").unwrap().get(&main_uri).unwrap().as_array().unwrap();
    let new_main2 = apply_edits(&new_main, alias_edits);
    assert!(new_main2.contains("use pkg.alpha as al"));
    assert!(new_main2.contains("al.double_it(5)"));
    assert!(new_main2.contains("al.double_it(4) == 8"));
    std::fs::write(&main_path, &new_main2).unwrap();

    finish(c);

    let chk = Command::new(common::siq()).arg("check").arg(&main_path).output().unwrap();
    assert!(chk.status.success(), "siq check failed: {}", String::from_utf8_lossy(&chk.stderr));
    let tst = Command::new(common::siq()).arg("test").arg(&main_path).output().unwrap();
    assert!(tst.status.success(), "siq test failed: {}", String::from_utf8_lossy(&tst.stderr));
}

#[test]
fn rename_rejects_collisions_shadowing_and_builtins() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    let src = "\
use std.fs
fn helper() -> Int {
    1
}
fn other() -> Int {
    2
}
struct Pair {
    first: Int
    second: Int
}
pub fn main() !fs {
    let a = helper()
    let b = other()
    let p = Pair { first: a, second: b }
    let _e = fs.exists(\"x\")
    let _s = p.first + p.second
}
";
    let uri = "file:///collide.sq";
    assert!(diagnostics(&c.open(uri, src)).is_empty());

    let expect_err = |c: &mut Client, line: u32, col: u32, new_name: &str| {
        let r = c.request(
            "textDocument/rename",
            &format!(
                "{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{line},\"character\":{col}}},\"newName\":{}}}",
                json::str(uri),
                json::str(new_name)
            ),
        );
        assert_eq!(
            r.get("error").and_then(|e| e.get("code")).and_then(Value::as_i64),
            Some(-32602),
            "expected -32602 for rename at {line}:{col} -> {new_name}, got {r:?}"
        );
    };

    // Local `a` -> `b` (local collision)
    expect_err(&mut c, 12, 8, "b");
    // Local `a` -> `other` (shadows the function the next line calls)
    expect_err(&mut c, 12, 8, "other");
    // Local `a` -> `fn` (keyword)
    expect_err(&mut c, 12, 8, "fn");
    // Item `helper` -> `other` (item collision)
    expect_err(&mut c, 1, 4, "other");
    // Field `first` -> `second` (field collision)
    expect_err(&mut c, 8, 5, "second");
    // Stdlib `fs.exists` cannot be renamed
    let prep_std = locate(&mut c, "textDocument/prepareRename", uri, 15, 17);
    assert_eq!(prep_std.get("result"), Some(&Value::Null));
    expect_err(&mut c, 15, 17, "my_exists");

    finish(c);
}

#[test]
fn workspace_symbol_and_signature_help() {
    let scratch = ScratchDir::new("lsp_ws_sig");
    let dir = &scratch.0;
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"wsdemo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    let disk_src = "pub struct Widget {\n    width: Int\n}\npub fn make_widget(w: Int, label: Str) -> Widget {\n    let _l = label\n    Widget { width: w }\n}\nimpl Widget {\n    pub fn resize(self, dw: Int, dh: Int) -> Int {\n        self.width + dw + dh\n    }\n}\n";
    let main_src = "use pkg.widget\npub fn main() {\n    let w = widget.make_widget(10, \"hi\")\n    let _n = w.resize(1, 2)\n}\n";
    std::fs::write(dir.join("src/widget.sq"), disk_src).unwrap();
    let main_path = dir.join("src/main.sq");
    std::fs::write(&main_path, main_src).unwrap();
    let main_uri = path_to_uri(&main_path);

    let mut c = Client::start();
    c.request(
        "initialize",
        &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&path_to_uri(&dir))),
    );
    c.open(&main_uri, main_src);

    // workspace/symbol finds `Widget`, `make_widget`, `resize` from unopened disk file `src/widget.sq`.
    let ws = c.request("workspace/symbol", "{\"query\":\"wid\"}");
    let names: Vec<String> = ws
        .get("result")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.get("name").and_then(Value::as_str).unwrap().to_string())
        .collect();
    assert!(names.contains(&"Widget".to_string()), "ws names: {names:?}");
    assert!(names.contains(&"make_widget".to_string()), "ws names: {names:?}");
    assert!(names.contains(&"width".to_string()), "ws names: {names:?}");

    // signatureHelp on `widget.make_widget(10, "hi")`, second parameter (after comma)
    let sh1 = locate(&mut c, "textDocument/signatureHelp", &main_uri, 2, 36);
    let res1 = sh1.get("result").unwrap();
    assert_eq!(res1.get("activeParameter").and_then(Value::as_i64), Some(1), "sh1: {res1:?}");
    let label1 = res1.get("signatures").unwrap().as_array().unwrap()[0].get("label").and_then(Value::as_str).unwrap();
    assert!(label1.contains("make_widget") && label1.contains("label: Str"), "label1: {label1}");

    // signatureHelp on method `w.resize(1, 2)` hides `self` and tracks activeParameter = 1 (`dh: Int`)
    let sh2 = locate(&mut c, "textDocument/signatureHelp", &main_uri, 3, 25);
    let res2 = sh2.get("result").unwrap();
    assert_eq!(res2.get("activeParameter").and_then(Value::as_i64), Some(1), "sh2: {res2:?}");
    let params2 = res2.get("signatures").unwrap().as_array().unwrap()[0].get("parameters").unwrap().as_array().unwrap();
    assert_eq!(params2.len(), 2, "method params should omit self: {params2:?}");

    // Robustness: unopened doc and bad positions return -32602
    let bad_doc = c.request(
        "textDocument/references",
        "{\"textDocument\":{\"uri\":\"file:///nope.sq\"},\"position\":{\"line\":0,\"character\":0},\"context\":{\"includeDeclaration\":true}}",
    );
    assert_eq!(bad_doc.get("error").unwrap().get("code").and_then(Value::as_i64), Some(-32602));
    let bad_pos = locate(&mut c, "textDocument/documentHighlight", &main_uri, 999, 0);
    assert_eq!(bad_pos.get("error").unwrap().get("code").and_then(Value::as_i64), Some(-32602));

    finish(c);
}

fn finish_with_stderr(mut c: Client) -> String {
    c.request("shutdown", "null");
    c.notify("exit", "null");
    let mut err = String::new();
    if let Some(mut se) = c.child.stderr.take() {
        let _ = se.read_to_string(&mut err);
    }
    assert!(c.child.wait().unwrap().success());
    err
}

fn parse_stat(stderr: &str, key: &str) -> i64 {
    let prefix = format!("{key}=");
    for tok in stderr.split_whitespace() {
        if let Some(rest) = tok.strip_prefix(&prefix) {
            return rest.parse().unwrap_or_else(|_| panic!("bad stat {tok} in {stderr:?}"));
        }
    }
    panic!("missing stat `{key}` in stderr: {stderr:?}");
}

/// 9.894: repeated requests on an unchanged document reuse the cached type-check result (zero re-checks),
/// and `didChange` invalidates the entry even when the client reuses the same version number.
#[test]
fn version_keyed_cache_avoids_rechecking_unchanged_documents() {
    let mut c = Client::start_with_env(&[("SIQ_LSP_STATS", "1")]);
    c.request("initialize", "{\"capabilities\":{}}");
    let uri = "file:///cached.sq";
    assert!(diagnostics(&c.open(uri, PROJECT)).is_empty());

    // All of these requests operate on the unchanged open document and must hit the cache populated by `didOpen`.
    let line_of = |needle: &str| PROJECT.lines().position(|l| l.contains(needle)).unwrap() as u32;
    let call_line = line_of("let _t = total(ys)");
    let _ = locate(&mut c, "textDocument/hover", uri, call_line, 15);
    let _ = locate(&mut c, "textDocument/definition", uri, call_line, 15);
    let _ = c.request("textDocument/documentSymbol", &format!("{{\"textDocument\":{{\"uri\":{}}}}}", json::str(uri)));
    let _ = c.request(
        "textDocument/codeAction",
        &format!("{{\"textDocument\":{{\"uri\":{}}},\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":1,\"character\":0}}}},\"context\":{{\"diagnostics\":[]}}}}", json::str(uri)),
    );
    let _ = locate(&mut c, "textDocument/completion", uri, call_line, 18);
    let _ = c.request(
        "textDocument/references",
        &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{call_line},\"character\":15}},\"context\":{{\"includeDeclaration\":true}}}}", json::str(uri)),
    );
    let _ = locate(&mut c, "textDocument/prepareRename", uri, call_line, 15);
    let _ = c.request(
        "textDocument/rename",
        &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{call_line},\"character\":15}},\"newName\":\"sum_all\"}}", json::str(uri)),
    );
    let _ = locate(&mut c, "textDocument/documentHighlight", uri, call_line, 15);
    let _ = locate(&mut c, "textDocument/signatureHelp", uri, call_line, 20);
    // Two workspace/symbol queries on the unchanged doc: 1 parse, 1 hit.
    let _ = c.request("workspace/symbol", "{\"query\":\"total\"}");
    let _ = c.request("workspace/symbol", "{\"query\":\"Point\"}");

    // Two `didChange` calls with the same client version number (`version: 2`) must still invalidate.
    let v2a = "pub fn main() {\n    let x = 1\n    let _y = x\n}\n";
    let v2b = "pub fn main() {\n    let x = \"str\"\n    let _y = x\n}\n";
    change(&mut c, uri, v2a);
    let h1 = locate(&mut c, "textDocument/hover", uri, 2, 13);
    assert!(h1.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap().contains("Int"), "{h1:?}");
    change(&mut c, uri, v2b);
    let h2 = locate(&mut c, "textDocument/hover", uri, 2, 13);
    assert!(h2.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap().contains("Str"), "{h2:?}");

    let stderr = finish_with_stderr(c);
    // Exactly 3 type-checks total: didOpen + change(v2a) + change(v2b).
    assert_eq!(parse_stat(&stderr, "checks"), 3, "stderr={stderr}");
    // (`rename` checks the program as it is and as it would be, past the cache)
    assert!(parse_stat(&stderr, "hits") >= 11, "stderr={stderr}");
    assert_eq!(parse_stat(&stderr, "ws_parses"), 1, "stderr={stderr}");
    assert_eq!(parse_stat(&stderr, "ws_hits"), 1, "stderr={stderr}");
}

/// 9.894 leak test: editing module A in a multi-file package must invalidate module B's cached type
/// information so B's `hover` and `definition` immediately reflect A's new signature and line number,
/// while editing an unrelated file does not invalidate B.
#[test]
fn cross_file_invalidation_updates_dependent_hover_and_definition() {
    let scratch = ScratchDir::new("lsp_cache_dep");
    let dir = &scratch.0;
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("siq.toml"),
        "[package]\nname = \"depdemo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n",
    )
    .unwrap();
    let alpha_v1 = "pub fn val() -> Int {\n    1\n}\n";
    let alpha_v2 = "// shifted down one line\npub fn val() -> Str {\n    \"hi\"\n}\n";
    let main_src = "use pkg.alpha\npub fn main() {\n    let x = alpha.val()\n    let _y = x\n}\n";
    let alpha_path = dir.join("src/alpha.sq");
    let main_path = dir.join("src/main.sq");
    std::fs::write(&alpha_path, alpha_v1).unwrap();
    std::fs::write(&main_path, main_src).unwrap();

    let alpha_uri = path_to_uri(&alpha_path);
    let main_uri = path_to_uri(&main_path);
    let other_uri = "file:///unrelated_doc.sq";

    let mut c = Client::start_with_env(&[("SIQ_LSP_STATS", "1")]);
    c.request(
        "initialize",
        &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&path_to_uri(&dir))),
    );
    c.open(&alpha_uri, alpha_v1);
    c.open(&main_uri, main_src);

    // Before editing A: hover on `x` (line 3, col 13) is `Int`, definition of `val` (line 2, col 19) is alpha.sq line 0.
    let h_before = locate(&mut c, "textDocument/hover", &main_uri, 3, 13);
    let h_before_str = h_before.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap();
    assert!(h_before_str.contains("Int"), "before hover: {h_before_str}");
    let d_before = locate(&mut c, "textDocument/definition", &main_uri, 2, 19);
    assert_eq!(d_before.get("result").unwrap().get("uri").and_then(Value::as_str), Some(alpha_uri.as_str()));
    assert_eq!(d_before.get("result").unwrap().get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64), Some(0));

    // Editing an unrelated standalone document must NOT invalidate `main.sq`.
    c.open(other_uri, "pub fn main() {}\n");
    change(&mut c, other_uri, "pub fn main() {\n    let _z = 1\n}\n");
    let h_still = locate(&mut c, "textDocument/hover", &main_uri, 3, 13);
    assert!(h_still.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap().contains("Int"));

    // Edit ONLY alpha.sq (change return type Int -> Str and shift definition to line 1).
    change(&mut c, &alpha_uri, alpha_v2);

    // Without touching main.sq, hover and definition in main.sq must reflect alpha_v2 immediately.
    let h_after = locate(&mut c, "textDocument/hover", &main_uri, 3, 13);
    let h_after_str = h_after.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap();
    assert!(h_after_str.contains("Str") && !h_after_str.contains("Int"), "after hover must be Str, got: {h_after_str}");
    let d_after = locate(&mut c, "textDocument/definition", &main_uri, 2, 19);
    assert_eq!(d_after.get("result").unwrap().get("uri").and_then(Value::as_str), Some(alpha_uri.as_str()));
    assert_eq!(d_after.get("result").unwrap().get("range").unwrap().get("start").unwrap().get("line").and_then(Value::as_i64), Some(1));

    // Second hover on main.sq hits the newly cached entry.
    let h_after2 = locate(&mut c, "textDocument/hover", &main_uri, 3, 13);
    assert!(h_after2.get("result").unwrap().get("contents").unwrap().get("value").and_then(Value::as_str).unwrap().contains("Str"));

    let stderr = finish_with_stderr(c);
    // Checks: open(alpha)=1, open(main)=2, open(other)=3, change(other)=4, change(alpha)=5, hover(main after invalidation)=6.
    // The hover after unrelated edit + definition before + definition after + second hover after are all hits (4 hits).
    assert_eq!(parse_stat(&stderr, "checks"), 6, "stderr={stderr}");
    assert_eq!(parse_stat(&stderr, "hits"), 5, "stderr={stderr}");
}

/// 9.894: cache respects its LRU entry cap (`SIQ_LSP_CACHE_MAX`) and evicts the least-recently-used document.
#[test]
fn cache_lru_eviction_and_shutdown_cleanup() {
    let mut c = Client::start_with_env(&[("SIQ_LSP_STATS", "1"), ("SIQ_LSP_CACHE_MAX", "2")]);
    c.request("initialize", "{\"capabilities\":{}}");
    let src = "pub fn main() {\n    let x = 1\n    let _y = x\n}\n";
    c.open("file:///a.sq", src); // checks=1, cache=[a]
    c.open("file:///b.sq", src); // checks=2, cache=[a, b]
    c.open("file:///c.sq", src); // checks=3, evict a -> cache=[b, c], evictions=1

    // Touch `b` so `b` becomes MRU and `c` becomes LRU.
    let _ = locate(&mut c, "textDocument/hover", "file:///b.sq", 2, 13); // hit=1

    // Open `d`: must evict `c` (LRU), keeping `b` and `d`.
    c.open("file:///d.sq", src); // checks=4, evict c -> cache=[b, d], evictions=2

    // `b` must still be a cache hit.
    let _ = locate(&mut c, "textDocument/hover", "file:///b.sq", 2, 13); // hit=2

    // `a` was evicted earlier, so querying `a` must miss and evict `d` (LRU).
    let _ = locate(&mut c, "textDocument/hover", "file:///a.sq", 2, 13); // checks=5, evictions=3

    let stderr = finish_with_stderr(c);
    assert_eq!(parse_stat(&stderr, "checks"), 5, "stderr={stderr}");
    assert_eq!(parse_stat(&stderr, "hits"), 2, "stderr={stderr}");
    assert_eq!(parse_stat(&stderr, "evictions"), 3, "stderr={stderr}");
}


/// The text of the hover at a position, or "" when there is none.
fn hover_text(c: &mut Client, uri: &str, line: u32, character: u32) -> String {
    let reply = locate(c, "textDocument/hover", uri, line, character);
    reply.get("result").unwrap().get("contents").and_then(|v| v.get("value")).and_then(Value::as_str).unwrap_or("").to_string()
}

fn codes(notification: &Value) -> Vec<String> {
    diagnostics(notification).iter().map(|d| d.get("code").and_then(Value::as_str).unwrap().to_string()).collect()
}

const MANIFEST: &str = "[package]\nname = \"disk\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";

/// 9.894: a module that is not open changes on disk. The editor says nothing about it, so the next request has to see it, and the
/// diagnostics the editor still shows are sent again after the reply.
#[test]
fn a_change_on_disk_to_an_unopened_module_is_seen() {
    let scratch = ScratchDir::new("lsp_disk_module");
    let dir = &scratch.0;
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), MANIFEST).unwrap();
    let util = dir.join("src/util.sq");
    let main = "use pkg.util\npub fn main() {\n    let x = util.f()\n    let _y = x + 1\n}\n";
    std::fs::write(&util, "pub fn f() -> Int {\n    1\n}\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    let uri = path_to_uri(&dir.join("src/main.sq"));

    let mut c = Client::start();
    c.request("initialize", "{}");
    assert!(diagnostics(&c.open(&uri, main)).is_empty());
    assert!(hover_text(&mut c, &uri, 3, 13).contains("Int"));

    // Same length as before: the content decides, not the size or the time.
    std::fs::write(&util, "pub fn f() -> Str {\n \"\"\n}\n").unwrap();
    let after = hover_text(&mut c, &uri, 3, 13);
    assert!(after.contains("Str"), "stale hover: {after}");
    assert!(!codes(&c.read()).is_empty());

    // Deleted, then written again.
    std::fs::remove_file(&util).unwrap();
    let gone = hover_text(&mut c, &uri, 3, 13);
    assert!(!gone.contains("Str"), "stale hover: {gone}");
    assert!(!codes(&c.read()).is_empty());
    std::fs::write(&util, "pub fn f() -> Int {\n    2\n}\n").unwrap();
    assert!(hover_text(&mut c, &uri, 3, 13).contains("Int"));
    assert!(codes(&c.read()).is_empty());

    // Nothing changed: no notification follows, the next message read is the next reply.
    assert!(hover_text(&mut c, &uri, 3, 13).contains("Int"));
    assert!(hover_text(&mut c, &uri, 3, 13).contains("Int"));
    finish(c);
}

/// 9.894: a new module file, and a manifest that gains a dependency whose files then change, all without an edit in the editor.
#[test]
fn new_files_and_manifest_changes_are_seen_on_save() {
    let scratch = ScratchDir::new("lsp_disk_manifest");
    let dir = &scratch.0;
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), MANIFEST).unwrap();
    let main = "use pkg.extra\npub fn main() {\n    let x = extra.f()\n    let _y = x\n}\n";
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    let uri = path_to_uri(&dir.join("src/main.sq"));
    let saved = format!("{{\"textDocument\":{{\"uri\":{}}}}}", json::str(&uri));

    let mut c = Client::start();
    c.request("initialize", "{}");
    assert!(!diagnostics(&c.open(&uri, main)).is_empty());

    std::fs::write(dir.join("src/extra.sq"), "pub fn f() -> Int {\n    1\n}\n").unwrap();
    c.notify("textDocument/didSave", &saved);
    assert!(codes(&c.read()).is_empty());

    // The module moves into a dependency that the manifest does not name yet.
    let dep = dir.join("helper");
    std::fs::create_dir_all(dep.join("src")).unwrap();
    std::fs::write(dep.join("siq.toml"), "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dep.join("src/lib.sq"), "pub fn g() -> Int {\n    1\n}\n").unwrap();
    let main2 = "use helper.lib\npub fn main() {\n    let x = lib.g()\n    let _y = x\n}\n";
    change(&mut c, &uri, main2);
    std::fs::write(dir.join("siq.toml"), format!("{MANIFEST}\n[deps]\nhelper = {{ path = \"helper\" }}\n")).unwrap();
    let seen = hover_text(&mut c, &uri, 3, 13);
    assert!(seen.contains("Int"), "the new dependency is not seen: {seen:?}");
    assert!(codes(&c.read()).is_empty());

    std::fs::write(dep.join("src/lib.sq"), "pub fn g() -> Str {\n    \"a\"\n}\n").unwrap();
    c.notify("workspace/didChangeWatchedFiles", "{\"changes\":[]}");
    assert!(codes(&c.read()).is_empty());
    assert!(hover_text(&mut c, &uri, 3, 13).contains("Str"));
    finish(c);
}

/// Words the lexer keeps for itself, and `_` alone, are no new names: an edit that writes one does not compile.
#[test]
fn rename_refuses_words_that_are_no_names() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    let uri = "file:///r.sq";
    c.open(uri, "fn main() {\n    let count = 1\n    print(\"{count}\")\n}\n");
    let rename = |c: &mut Client, name: &str| {
        c.request("textDocument/rename", &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":1,\"character\":9}},\"newName\":\"{name}\"}}", json::str(uri)))
    };
    for name in ["assert", "_", "elif", "loop", "where", "self"] {
        let r = rename(&mut c, name);
        assert!(r.get("result").is_none() && r.get("error").is_some(), "{name}: {r:?}");
    }
    let r = rename(&mut c, "_total");
    assert!(r.get("result").unwrap().get("changes").is_some(), "{r:?}");
    finish(c);
}

/// Every byte of a path that is not a plain ASCII letter, digit or separator, as a client encodes it in a `file://` URI.
fn percent_uri(path: &std::path::Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if s.starts_with('/') { "file://" } else { "file:///" });
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"/:._-".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A percent-encoded URI is UTF-8 bytes: a package in a directory with characters of two, three and four bytes, and with `#` and
/// `%`, is found on disk, and the URI the server builds for a file that is not open is encoded in turn.
#[test]
fn percent_encoded_paths_are_utf8() {
    let scratch = ScratchDir::new("lsp_percent");
    let dir = scratch.0.join("a\u{e7}\u{20ac}\u{1f600} #1 %41");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"pct\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/helper.sq"), "pub fn greet(x: Int) -> Int {\n    x + 1\n}\n").unwrap();
    let main_src = "use pkg.helper\nfn main() {\n    print(\"{helper.greet(1)}\")\n}\n";
    std::fs::write(dir.join("src/main.sq"), main_src).unwrap();
    let mut c = Client::start();
    c.request("initialize", &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&percent_uri(&dir))));
    let main_uri = percent_uri(&dir.join("src/main.sq"));
    c.open(&main_uri, main_src);
    let r = c.request("textDocument/references", &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":2,\"character\":20}},\"context\":{{\"includeDeclaration\":true}}}}", json::str(&main_uri)));
    let uris: Vec<&str> = r.get("result").unwrap().as_array().unwrap().iter().map(|l| l.get("uri").and_then(Value::as_str).unwrap()).collect();
    assert_eq!(uris.len(), 2, "{r:?}");
    let helper = uris.iter().find(|u| u.ends_with("/src/helper.sq")).unwrap_or_else(|| panic!("{uris:?}"));
    assert!(helper.is_ascii() && !helper.contains(' ') && !helper.contains('#'), "{helper}");
    assert!(helper.contains("a%C3%A7%E2%82%AC%F0%9F%98%80%20%231%20%2541"), "{helper}");
    finish(c);
}

/// Commas inside `[..]`, `{..}`, `(..)` and a closure's `|..|` separate no parameters of the call around them.
#[test]
fn signature_help_counts_only_the_commas_of_the_call() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    let head = "struct P {\n    x: Int\n    y: Int\n}\nfn takes(a: List[Int], b: Int, c: Int) -> Int {\n    a.len() + b + c\n}\nfn main() {\n";
    let cases = [
        ("    let x = takes([1, 2], ", 1),
        ("    let x = takes([1, ", 0),
        ("    let x = takes([1], P { x: 1, y: 2 }, ", 2),
        ("    let x = takes([(1, 2)], ", 1),
        ("    let x = takes([1].map(|a, b| a), ", 1),
        ("    let x = takes([1].fold(0, |a: Int, b| a | b), 7, ", 2),
        ("    let x = takes([1], 1 | 2, ", 2),
    ];
    for (k, (line, want)) in cases.iter().enumerate() {
        let uri = format!("file:///s{k}.sq");
        c.open(&uri, &format!("{head}{line}\n}}\n"));
        let r = locate(&mut c, "textDocument/signatureHelp", &uri, 8, line.len() as u32);
        assert_eq!(r.get("result").unwrap().get("activeParameter").and_then(Value::as_i64), Some(*want), "{line}: {r:?}");
    }
    finish(c);
}

/// A directory that links to its own parent is not walked: `workspace/symbol` answers, and names each file once. Two such links
/// made the walk grow without end.
#[test]
fn workspace_symbol_does_not_follow_linked_directories() {
    let scratch = ScratchDir::new("lsp_links");
    let dir = &scratch.0;
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"links\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"MIT\"\n").unwrap();
    std::fs::write(src.join("main.sq"), "fn main() {}\n").unwrap();
    let links = [src.join("one"), src.join("two")];
    for link in &links {
        #[cfg(unix)]
        std::os::unix::fs::symlink(&src, link).unwrap();
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch.
            let win = |p: &std::path::Path| p.to_string_lossy().replace('/', "\\");
            assert!(Command::new("cmd").args(["/C", "mklink", "/J", &win(link), &win(&src)]).stdout(Stdio::null()).status().unwrap().success());
        }
    }
    let mut c = Client::start();
    c.request("initialize", &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&path_to_uri(dir))));
    let ws = c.request("workspace/symbol", "{\"query\":\"main\"}");
    assert_eq!(ws.get("result").unwrap().as_array().unwrap().len(), 1, "{ws:?}");
    // What a check reads from disk is listed for the cache: that walk ends too.
    let main = path_to_uri(&src.join("main.sq"));
    assert!(diagnostics(&c.open(&main, "fn main() {}\n")).is_empty());
    finish(c);
    // So does the walk behind the lock and the audit of the package: the lock of a package without dependencies reads no
    // source of its own, and the audit, which reads them all, ends by naming a link (it follows none).
    let out = Command::new(common::siq()).arg("lock").current_dir(dir).output().unwrap();
    assert!(out.status.success(), "lock: {out:?}");
    let out = Command::new(common::siq()).arg("audit").current_dir(dir).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("refused (link)"), "audit: {out:?}");
    for link in &links {
        // the link, not what it points to
        #[cfg(unix)]
        std::fs::remove_file(link).unwrap();
        #[cfg(windows)]
        std::fs::remove_dir(link).unwrap();
    }
}

/// The detail of a completion is the signature, not an attribute written above it.
#[test]
fn completion_details_skip_attributes() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    let uri = "file:///d.sq";
    c.open(uri, "@inline\nfn twice(x: Int) -> Int {\n    x.wrap_mul(2)\n}\nfn main() {\n    twi\n}\n");
    let r = locate(&mut c, "textDocument/completion", uri, 5, 7);
    let items = r.get("result").unwrap().as_array().unwrap();
    let item = items.iter().find(|i| i.get("label").and_then(Value::as_str) == Some("twice")).unwrap_or_else(|| panic!("{r:?}"));
    assert_eq!(item.get("detail").and_then(Value::as_str), Some("fn twice(x: Int) -> Int"), "{r:?}");
    finish(c);
}

/// A package on disk with every file of it open, and a client on it.
fn open_package(tag: &str, files: &[(&str, &str)]) -> (ScratchDir, Client, Vec<String>) {
    let scratch = ScratchDir::new(tag);
    std::fs::create_dir_all(scratch.0.join("src")).unwrap();
    std::fs::write(scratch.0.join("siq.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    let mut c = Client::start();
    c.request("initialize", &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&path_to_uri(&scratch.0))));
    let mut uris = Vec::new();
    for (name, text) in files {
        let path = scratch.0.join(name);
        std::fs::write(&path, text).unwrap();
        uris.push(path_to_uri(&path));
    }
    for ((_, text), uri) in files.iter().zip(&uris) {
        c.open(uri, text);
    }
    (scratch, c, uris)
}

fn at(c: &mut Client, method: &str, uri: &str, text: &str, needle: &str, extra: &str) -> Value {
    let off = text.find(needle).unwrap_or_else(|| panic!("no {needle:?}"));
    let line = text[..off].matches('\n').count();
    let col = off - text[..off].rfind('\n').map_or(0, |i| i + 1);
    c.request(method, &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{line},\"character\":{col}}}{extra}}}", json::str(uri)))
}

/// The files of a package after the edits of a `rename` reply.
fn renamed(reply: &Value, files: &[(&str, &str)], uris: &[String]) -> Vec<String> {
    let changes = reply.get("result").unwrap_or_else(|| panic!("{reply:?}")).get("changes").unwrap();
    files
        .iter()
        .zip(uris)
        .map(|((_, text), uri)| match changes.get(uri) {
            Some(edits) => apply_edits(text, edits.as_array().unwrap()),
            None => text.to_string(),
        })
        .collect()
}

fn checks(dir: &std::path::Path, files: &[(&str, &str)], texts: &[String]) {
    for ((name, _), text) in files.iter().zip(texts) {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let chk = Command::new(common::siq()).arg("check").current_dir(dir).output().unwrap();
    assert!(chk.status.success(), "siq check failed: {}{}", String::from_utf8_lossy(&chk.stdout), String::from_utf8_lossy(&chk.stderr));
}

/// Types of one name in two modules, and their members, are not each other's.
#[test]
fn rename_keeps_same_named_types_of_two_modules_apart() {
    let alpha = "pub struct Item {\n    size: Int\n}\nimpl Item {\n    pub fn weight(self) -> Int {\n        self.size\n    }\n}\n";
    let beta = "pub struct Item {\n    size: Int\n}\nimpl Item {\n    pub fn weight(self) -> Int {\n        self.size * 2\n    }\n}\n";
    let main = "use pkg.alpha\nuse pkg.beta\n\nfn main() {\n    let a = alpha.Item{size: 1}\n    let b = beta.Item{size: 2}\n    print(a.weight() + b.weight() + a.size + b.size)\n}\n";
    let files = [("src/main.sq", main), ("src/alpha.sq", alpha), ("src/beta.sq", beta)];
    for (needle, new, in_alpha, in_main) in [
        ("weight(self)", "mass", "pub fn mass(self)", "a.mass() + b.weight()"),
        ("size: Int", "len", "self.len\n", "alpha.Item{len: 1}\n    let b = beta.Item{size: 2}"),
        ("Item {", "Entry", "impl Entry {", "alpha.Entry{size: 1}\n    let b = beta.Item{"),
    ] {
        let (scratch, mut c, uris) = open_package("lsp_twins", &files);
        let refs = at(&mut c, "textDocument/references", &uris[1], alpha, needle, ",\"context\":{\"includeDeclaration\":true}");
        let locs = refs.get("result").unwrap().as_array().unwrap();
        assert!(!locs.is_empty() && locs.iter().all(|l| l.get("uri").and_then(Value::as_str) != Some(uris[2].as_str())), "{needle}: {refs:?}");
        let reply = at(&mut c, "textDocument/rename", &uris[1], alpha, needle, &format!(",\"newName\":\"{new}\""));
        let out = renamed(&reply, &files, &uris);
        assert!(out[1].contains(in_alpha), "{needle}: {}", out[1]);
        assert!(out[0].contains(in_main), "{needle}: {}", out[0]);
        assert_eq!(out[2], beta, "{needle}");
        finish(c);
        checks(&scratch.0, &files, &out);
    }
}

/// A method a trait of the library requires keeps its name, at its declaration and at a call of it.
#[test]
fn rename_refuses_a_method_of_a_library_trait() {
    let main = "struct Tile {\n    side: Int\n}\n\nimpl Show for Tile {\n    fn show(self) -> Str {\n        \"Tile({self.side})\"\n    }\n}\n\nfn main() {\n    let t = Tile{side: 2}\n    print(t.show())\n}\n";
    let (_scratch, mut c, uris) = open_package("lsp_stdtrait", &[("src/main.sq", main)]);
    for needle in ["show(self)", "show())"] {
        let prep = at(&mut c, "textDocument/prepareRename", &uris[0], main, needle, "");
        assert_eq!(prep.get("result"), Some(&Value::Null), "{needle}: {prep:?}");
        let r = at(&mut c, "textDocument/rename", &uris[0], main, needle, ",\"newName\":\"fmt\"");
        let message = r.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_else(|| panic!("{needle}: {r:?}"));
        assert!(message.contains("required by a trait of the library"), "{message}");
    }
    finish(c);
}

/// A case or a field named by a pattern of a `match` that is an argument of a call is renamed with the rest.
#[test]
fn rename_reaches_matches_inside_call_arguments() {
    let main = "struct P {\n    x: Int\n}\n\nenum Shape {\n    Dot\n    Circle(Int)\n}\n\nfn twice(n: Int) -> Int {\n    n * 2\n}\n\nfn main() {\n    let s = Shape.Circle(3)\n    let p = P{x: 4}\n    print(twice(match s {\n        Shape.Dot => 0\n        Shape.Circle(r) => r\n    }))\n    print(twice(match p {\n        P{x: v} => v\n    }))\n}\n";
    let files = [("src/main.sq", main)];
    for (needle, new, want) in [("Circle(Int)", "Round", "Shape.Round(r) => r"), ("x: Int", "side", "P{side: v} => v")] {
        let (scratch, mut c, uris) = open_package("lsp_callargs", &files);
        let reply = at(&mut c, "textDocument/rename", &uris[0], main, needle, &format!(",\"newName\":\"{new}\""));
        let out = renamed(&reply, &files, &uris);
        assert!(out[0].contains(want), "{}", out[0]);
        finish(c);
        checks(&scratch.0, &files, &out);
    }
}

/// The edits are those of the editor's buffers, not of the files under them; a library function still lists its calls.
#[test]
fn rename_reads_unsaved_buffers() {
    let main = "use std.math\nuse pkg.helper\n\nfn main() {\n    print(helper.one() + math.max(1, 2))\n}\n";
    let helper = "pub fn one() -> Int {\n    1\n}\n";
    let files = [("src/main.sq", main), ("src/helper.sq", helper)];
    let (scratch, mut c, uris) = open_package("lsp_unsaved", &files);
    let typed = "// typed and not saved\npub fn one() -> Int {\n    1\n}\n\npub fn two() -> Int {\n    one() + one()\n}\n";
    change(&mut c, &uris[1], typed);
    let now = [("src/main.sq", main), ("src/helper.sq", typed)];
    let reply = at(&mut c, "textDocument/rename", &uris[0], main, "one()", ",\"newName\":\"unit\"");
    let out = renamed(&reply, &now, &uris);
    assert!(out[0].contains("helper.unit() + math.max"), "{}", out[0]);
    assert!(out[1].starts_with("// typed and not saved\npub fn unit()") && out[1].contains("unit() + unit()"), "{}", out[1]);
    let max = at(&mut c, "textDocument/references", &uris[0], main, "max(1", ",\"context\":{\"includeDeclaration\":true}");
    assert_eq!(max.get("result").unwrap().as_array().unwrap().len(), 1, "{max:?}");
    finish(c);
    checks(&scratch.0, &now, &out);
}

/// A method of the library lists its calls (those of the same implementation only) and is renamed by nobody.
#[test]
fn a_library_method_lists_its_calls_and_keeps_its_name() {
    let main = "fn main() {\n    let xs = [1, 2]\n    let s = \"ab\"\n    print(xs.len() + s.len() + xs.len())\n}\n";
    let (_scratch, mut c, uris) = open_package("lsp_libmethod", &[("src/main.sq", main)]);
    for method in ["textDocument/references", "textDocument/documentHighlight"] {
        let r = at(&mut c, method, &uris[0], main, "len() +", ",\"context\":{\"includeDeclaration\":true}");
        let cols: Vec<i64> = r.get("result").unwrap().as_array().unwrap().iter().map(|x| x.get("range").unwrap().get("start").unwrap().get("character").and_then(Value::as_i64).unwrap()).collect();
        assert_eq!(cols, [13, 34], "{method}: {r:?}");
    }
    let prep = at(&mut c, "textDocument/prepareRename", &uris[0], main, "len() +", "");
    assert_eq!(prep.get("result"), Some(&Value::Null));
    let r = at(&mut c, "textDocument/rename", &uris[0], main, "len() +", ",\"newName\":\"size\"");
    assert!(r.get("error").is_some(), "{r:?}");
    finish(c);
}

#[test]
fn completion_of_own_package_module_members() {
    let util = "pub fn who() -> Str {\n    \"ok\"\n}\npub(pkg) fn helper() -> Int {\n    1\n}\nfn hidden() -> Int {\n    2\n}\npub const ANSWER: Int = 42\n";
    let main = "use pkg.util\nuse pkg.util as u\nfn main() {\n    print(util.)\n}\n";
    let (_scratch, mut c, uris) = open_package("lsp_pkg_mod_comp", &[("src/main.sq", main), ("src/util.sq", util)]);
    let mut got = labels(&locate(&mut c, "textDocument/completion", &uris[0], 3, 15));
    got.sort();
    assert_eq!(got, ["ANSWER", "helper", "who"], "util. completions: {got:?}");

    let with_prefix = main.replace("util.", "util.w");
    change(&mut c, &uris[0], &with_prefix);
    let got_w = labels(&locate(&mut c, "textDocument/completion", &uris[0], 3, 16));
    assert_eq!(got_w, ["who"], "util.w completions: {got_w:?}");

    let with_alias = main.replace("util.", "u.h");
    change(&mut c, &uris[0], &with_alias);
    let got_u = labels(&locate(&mut c, "textDocument/completion", &uris[0], 3, 13));
    assert_eq!(got_u, ["helper"], "u.h completions: {got_u:?}");
    finish(c);
}

/// Neither `workspace/symbol` nor completion reads through a link below a package: not a `src` that is one, not a linked directory in
/// it (and, where a file can be linked without a privilege, not a linked file). What is there may lie outside the workspace.
#[test]
fn nothing_is_read_through_a_link_below_a_package() {
    let scratch = ScratchDir::new("lsp_outside");
    let outside = scratch.0.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.sq"), "pub fn hidden_name() {}\n").unwrap();
    let complete = |c: &mut Client, ws: &std::path::Path, module: &str| {
        let uri = path_to_uri(&ws.join(format!("app_{}.sq", module.replace('.', "_"))));
        let name = module.rsplit('.').next().unwrap();
        c.open(&uri, &format!("use pkg.{module}\nfn main() {{\n    {name}.\n}}\n"));
        let r = locate(c, "textDocument/completion", &uri, 2, name.len() as u32 + 5);
        assert!(!labels(&r).iter().any(|l| l == "hidden_name"), "{module}: {r:?}");
    };
    let link_dir = |link: &std::path::Path| {
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, link).unwrap();
        #[cfg(windows)]
        {
            let win = |p: &std::path::Path| p.to_string_lossy().replace('/', "\\");
            assert!(Command::new("cmd").args(["/C", "mklink", "/J", &win(link), &win(&outside)]).stdout(Stdio::null()).status().unwrap().success());
        }
    };
    let unlink = |link: &std::path::Path| {
        #[cfg(unix)]
        std::fs::remove_file(link).unwrap();
        #[cfg(windows)]
        std::fs::remove_dir(link).unwrap();
    };
    for (i, whole) in [true, false].into_iter().enumerate() {
        let ws = scratch.0.join(format!("ws{i}"));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("siq.toml"), "[package]\nname = \"links\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
        let link = if whole { ws.join("src") } else { ws.join("src").join("secret") };
        if !whole {
            std::fs::create_dir_all(ws.join("src")).unwrap();
        }
        link_dir(&link);
        let mut c = Client::start();
        c.request("initialize", &format!("{{\"rootUri\":{},\"capabilities\":{{}}}}", json::str(&path_to_uri(&ws))));
        let found = c.request("workspace/symbol", "{\"query\":\"hidden\"}");
        assert!(found.get("result").unwrap().as_array().unwrap().is_empty(), "{found:?}");
        // `src/secret.sq` and `src/secret/secret.sq`, both outside
        complete(&mut c, &ws, if whole { "secret" } else { "secret.secret" });
        #[cfg(unix)]
        if !whole {
            std::os::unix::fs::symlink(outside.join("secret.sq"), ws.join("src").join("file.sq")).unwrap();
            let found = c.request("workspace/symbol", "{\"query\":\"hidden\"}");
            assert!(found.get("result").unwrap().as_array().unwrap().is_empty(), "{found:?}");
            complete(&mut c, &ws, "file");
        }
        finish(c);
        unlink(&link);
    }
}
