//! The language server, driven as a process over standard input and output.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use siqod::json::{self, Value};

struct Client {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    next_id: i64,
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_siq")).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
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
    assert_eq!(edit.get("newText").and_then(Value::as_str), Some("fn f() -> Int {\n    1\n}\n"));
    c.open("file:///ok.sq", "fn f() -> Int {\n    1\n}\n");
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
