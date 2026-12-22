//! Protocol and transport robustness tests for `siq lsp`.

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
        let mut child = Command::new(common::siq())
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Client { child, stdin, out, next_id: 1 }
    }

    fn send_raw(&mut self, bytes: &[u8]) {
        self.stdin.write_all(bytes).unwrap();
        self.stdin.flush().unwrap();
    }

    fn send_frame(&mut self, header: &str, body: &[u8]) {
        write!(self.stdin, "{header}: {}\r\n\r\n", body.len()).unwrap();
        self.stdin.write_all(body).unwrap();
        self.stdin.flush().unwrap();
    }

    fn send(&mut self, body: &str) {
        self.send_frame("Content-Length", body.as_bytes());
    }

    fn read(&mut self) -> Value {
        let mut length = 0;
        loop {
            let mut line = String::new();
            let n = self.out.read_line(&mut line).unwrap();
            assert!(n > 0, "unexpected EOF reading LSP headers");
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.eq_ignore_ascii_case("Content-Length")
            {
                length = v.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        self.out.read_exact(&mut body).unwrap();
        json::parse(std::str::from_utf8(&body).unwrap()).unwrap()
    }

    fn request(&mut self, method: &str, params: &str) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}"
        ));
        let reply = self.read();
        assert_eq!(reply.get("id").and_then(Value::as_i64), Some(id));
        reply
    }

    fn notify(&mut self, method: &str, params: &str) {
        self.send(&format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\",\"params\":{params}}}"
        ));
    }

    fn finish(mut self) {
        let sd = self.request("shutdown", "null");
        assert_eq!(sd.get("result"), Some(&Value::Null));
        self.notify("exit", "null");
        assert!(self.child.wait().unwrap().success());
    }
}

fn error_code(v: &Value) -> Option<i64> {
    v.get("error").and_then(|e| e.get("code")).and_then(Value::as_i64)
}

/// Malformed JSON, empty bodies, non-object JSON, missing `method`, and missing required params
/// must return the standard JSON-RPC 2.0 error codes (-32700, -32600, -32601, -32602) without
/// terminating the server.
#[test]
fn jsonrpc_error_codes_and_recovery() {
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    c.notify("initialized", "{}");

    // -32700: parse error (bad JSON and empty body).
    c.send("{not valid json");
    assert_eq!(error_code(&c.read()), Some(-32700));
    c.send("");
    assert_eq!(error_code(&c.read()), Some(-32700));

    // -32600: invalid request (non-object JSON and missing method).
    for raw in ["123", "[]", "\"str\"", "null", "true", "{\"jsonrpc\":\"2.0\",\"id\":77}"] {
        c.send(raw);
        assert_eq!(error_code(&c.read()), Some(-32600), "raw={raw}");
    }

    // -32601: unimplemented / unknown methods.
    for method in ["textDocument/typeDefinition", "textDocument/foldingRange", "custom/unknown"] {
        let r = c.request(method, "{}");
        assert_eq!(error_code(&r), Some(-32601), "method={method}");
    }

    // -32602: missing required params on known requests.
    let bad_params = [
        ("textDocument/hover", "{}"),
        ("textDocument/definition", "{\"textDocument\":{\"uri\":\"file:///a.sq\"}}"),
        ("textDocument/documentSymbol", "{}"),
        ("textDocument/codeAction", "{\"textDocument\":{\"uri\":\"file:///a.sq\"}}"),
        ("textDocument/completion", "{\"textDocument\":{\"uri\":\"file:///a.sq\"}}"),
        ("textDocument/formatting", "{}"),
        ("textDocument/references", "{}"),
        ("textDocument/rename", "{}"),
        ("textDocument/prepareRename", "{}"),
        ("textDocument/documentHighlight", "{}"),
        ("textDocument/signatureHelp", "{}"),
        ("workspace/symbol", "{\"query\":5}"),
    ];
    for (method, params) in bad_params {
        let r = c.request(method, params);
        assert_eq!(error_code(&r), Some(-32602), "method={method} resp={r:?}");
    }

    // Cancellation notifications are ignored without crashing.
    c.notify("$/cancelRequest", "{\"id\":1}");
    c.notify("$/cancelRequest", "{\"id\":\"req-1\"}");

    // Requests after `shutdown` must return -32600.
    let sd = c.request("shutdown", "null");
    assert_eq!(sd.get("result"), Some(&Value::Null));
    let after_sd = c.request("textDocument/documentSymbol", "{\"textDocument\":{\"uri\":\"file:///a.sq\"}}");
    assert_eq!(error_code(&after_sd), Some(-32600));

    c.notify("exit", "null");
    assert!(c.child.wait().unwrap().success());
}

/// Case-insensitive `Content-Length`, corrupt header values, pretty-printed CRLF bodies,
/// and 0x1A bytes in stdin must be handled cleanly (regression for Windows text-mode stdio).
#[test]
fn transport_framing_and_binary_stdio() {
    let mut c = Client::start();

    // Lowercase header + extra header + pretty-printed CRLF body.
    let init_body = "{\r\n  \"jsonrpc\": \"2.0\",\r\n  \"id\": \"init-1\",\r\n  \"method\": \"initialize\",\r\n  \"params\": {\r\n    \"capabilities\": {}\r\n  }\r\n}";
    let extra = format!(
        "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: {}\r\n\r\n",
        init_body.len()
    );
    c.send_raw(extra.as_bytes());
    c.send_raw(init_body.as_bytes());
    let init = c.read();
    assert_eq!(init.get("id").and_then(Value::as_str), Some("init-1"));
    assert!(init.get("result").is_some());

    // Corrupt Content-Length values are skipped cleanly.
    c.send_raw(b"Content-Length: abc\r\n\r\n");
    c.send_raw(b"Content-Length: -5\r\n\r\n");
    c.send_raw(b"Content-Length: 12abc\r\n\r\n");

    // A 0x1A byte in the payload must not trigger premature EOF on Windows.
    c.send_frame("Content-Length", b"{\"a\":\"\x1a\"}");
    assert_eq!(error_code(&c.read()), Some(-32700));

    c.finish();
}

/// Bytes that are not well-formed UTF-8 in a document must become U+FFFD (one for the bytes valid so far, at least one),
/// never a control character: a lone continuation byte, a bad lead byte, overlong forms, surrogates, code points above
/// U+10FFFF, and a sequence cut short. Well-formed 2-byte and 4-byte sequences stay as they are.
#[test]
fn invalid_utf8_becomes_replacement_characters() {
    let cases: [(&[u8], &str); 12] = [
        (b"\x80", "\u{fffd}"),
        (b"\xc0\x80", "\u{fffd}\u{fffd}"),
        (b"\xc1\xbf", "\u{fffd}\u{fffd}"),
        (b"\xe0\x80\x80", "\u{fffd}\u{fffd}\u{fffd}"),
        (b"\xed\xa0\x80", "\u{fffd}\u{fffd}\u{fffd}"),
        (b"\xf0\x80\x80\x80", "\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        (b"\xf4\x90\x80\x80", "\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        (b"\xf5\x80", "\u{fffd}\u{fffd}"),
        (b"\xff", "\u{fffd}"),
        (b"\xe2\x82", "\u{fffd}"),
        (b"\xc3\xa9", "\u{e9}"),
        (b"\xf0\x9f\x98\x80", "\u{1f600}"),
    ];
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{\"textDocument\":{\"uri\":\"file:///u8.sq\",\"languageId\":\"siqod\",\"version\":1,\"text\":\"");
    for (raw, _) in cases {
        body.extend_from_slice(b"// ");
        body.extend_from_slice(raw);
        body.extend_from_slice(b"\\n");
    }
    body.extend_from_slice(b"fn main() {\\n}\\n\"}}}");
    let mut c = Client::start();
    c.request("initialize", "{\"capabilities\":{}}");
    c.send_frame("Content-Length", &body);
    let diags = c.read();
    assert_eq!(diags.get("method").and_then(Value::as_str), Some("textDocument/publishDiagnostics"));
    let reply = c.request("textDocument/formatting", "{\"textDocument\":{\"uri\":\"file:///u8.sq\"},\"options\":{}}");
    let text = reply.get("result").and_then(Value::as_array).and_then(|e| e.first()).and_then(|e| e.get("newText")).and_then(Value::as_str).unwrap().to_string();
    for (n, (raw, want)) in cases.iter().enumerate() {
        assert_eq!(text.lines().nth(n), Some(format!("// {want}").as_str()), "case {n}: {raw:02x?}");
    }
    assert!(!text.contains('\u{80}') && !text.contains('\0'));
    c.finish();
}

/// Before `initialize` a request is answered with -32002 (ServerNotInitialized) and a notification other than `exit` is dropped.
#[test]
fn nothing_is_served_before_initialize() {
    let mut c = Client::start();
    for method in ["workspace/symbol", "textDocument/hover", "shutdown", "custom/unknown"] {
        let r = c.request(method, "{\"query\":\"\"}");
        assert_eq!(error_code(&r), Some(-32002), "method={method} resp={r:?}");
    }
    // Dropped, so the next answer is the one of `initialize` and not diagnostics.
    c.notify("textDocument/didOpen", "{\"textDocument\":{\"uri\":\"file:///a.sq\",\"languageId\":\"siqod\",\"version\":1,\"text\":\"fn main() {}\\n\"}}");
    assert!(c.request("initialize", "{\"capabilities\":{}}").get("result").is_some());
    let symbols = c.request("textDocument/documentSymbol", "{\"textDocument\":{\"uri\":\"file:///a.sq\"}}");
    assert!(symbols.get("error").is_none(), "{symbols:?}");
    c.finish();

    // `exit` alone ends a server that was never initialized, with the status of an exit without `shutdown`.
    let mut c = Client::start();
    c.notify("exit", "null");
    assert_eq!(c.child.wait().unwrap().code(), Some(1));
}
