//! `siq lsp`: a language server over standard input and output.
//!
//! Documents are synchronized in full. Every change is re-checked and its
//! diagnostics published, with each diagnostic's fix attached as data for
//! editors. Requests: hover (the type under the cursor), formatting. Positions
//! count UTF-16 code units, as the protocol says.

use std::collections::HashMap;
use std::io::{BufRead, Write};

use crate::diag::{Diag, Severity};
use crate::json::{self, Value};
use crate::source::SourceFile;

/// Convert a byte offset into (line, UTF-16 column), both from 0.
pub fn position(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let before = &text[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].encode_utf16().count())
}

/// Convert (line, UTF-16 column) into a byte offset, clamped to the line.
pub fn offset(text: &str, line: usize, col: usize) -> usize {
    let mut start = 0;
    for _ in 0..line {
        match text[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return text.len(),
        }
    }
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let mut units = 0;
    for (i, c) in text[start..end].char_indices() {
        // The character containing column `col`.
        if units + c.len_utf16() > col {
            return start + i;
        }
        units += c.len_utf16();
    }
    end
}

fn range_json(text: &str, lo: usize, hi: usize) -> String {
    let (l1, c1) = position(text, lo);
    let (l2, c2) = position(text, hi);
    format!("{{\"start\":{{\"line\":{l1},\"character\":{c1}}},\"end\":{{\"line\":{l2},\"character\":{c2}}}}}")
}

#[derive(Default)]
pub struct Server {
    docs: HashMap<String, String>,
    shutdown: bool,
    exited: bool,
}

impl Server {
    pub fn new() -> Server {
        Server::default()
    }

    /// Whether the client asked the server to exit.
    pub fn exited(&self) -> bool {
        self.exited
    }

    /// Exit code the process should end with: 0 after a `shutdown` request.
    pub fn exit_code(&self) -> i32 {
        if self.shutdown { 0 } else { 1 }
    }

    /// Handle one message; returns the messages to send back, in order.
    pub fn handle(&mut self, msg: &str) -> Vec<String> {
        let Some(v) = json::parse(msg) else {
            return vec![error_response("null", -32700, "parse error")];
        };
        let id = v.get("id").map(Value::to_json);
        let method = v.get("method").and_then(Value::as_str).unwrap_or("");
        let params = v.get("params").cloned().unwrap_or(Value::Null);
        let mut out = vec![];
        let result = match method {
            "initialize" => Some(format!(
                "{{\"capabilities\":{{\"textDocumentSync\":1,\"hoverProvider\":true,\"documentFormattingProvider\":true}},\"serverInfo\":{{\"name\":\"siq\",\"version\":{}}}}}",
                json::str(env!("CARGO_PKG_VERSION"))
            )),
            "shutdown" => {
                self.shutdown = true;
                Some("null".into())
            }
            "exit" => {
                self.exited = true;
                None
            }
            "textDocument/didOpen" => {
                let doc = params.get("textDocument");
                if let (Some(uri), Some(text)) = (doc.and_then(|d| d.get("uri")).and_then(Value::as_str), doc.and_then(|d| d.get("text")).and_then(Value::as_str)) {
                    self.docs.insert(uri.to_string(), text.to_string());
                    out.push(self.publish(uri));
                }
                None
            }
            "textDocument/didChange" => {
                let uri = params.get("textDocument").and_then(|d| d.get("uri")).and_then(Value::as_str);
                // Full synchronization: the last change holds the whole text.
                let text = params.get("contentChanges").and_then(Value::as_array).and_then(|c| c.last()).and_then(|c| c.get("text")).and_then(Value::as_str);
                if let (Some(uri), Some(text)) = (uri, text) {
                    self.docs.insert(uri.to_string(), text.to_string());
                    out.push(self.publish(uri));
                }
                None
            }
            "textDocument/didClose" => {
                if let Some(uri) = params.get("textDocument").and_then(|d| d.get("uri")).and_then(Value::as_str) {
                    self.docs.remove(uri);
                    out.push(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[]}}}}", json::str(uri)));
                }
                None
            }
            "textDocument/hover" => Some(self.hover(&params)),
            "textDocument/formatting" => Some(self.formatting(&params)),
            _ => {
                if let Some(id) = &id {
                    out.push(error_response(id, -32601, &format!("method not found: {method}")));
                }
                return out;
            }
        };
        if let (Some(id), Some(result)) = (id, result) {
            out.push(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}"));
        }
        out
    }

    /// The open document a request names: its uri and text.
    fn document<'a>(&'a self, params: &'a Value) -> Option<(&'a str, &'a str)> {
        let uri = params.get("textDocument")?.get("uri")?.as_str()?;
        self.docs.get(uri).map(|t| (uri, t.as_str()))
    }

    /// The `publishDiagnostics` notification for a document.
    fn publish(&self, uri: &str) -> String {
        let text = &self.docs[uri];
        let file = SourceFile::new(uri, text.clone());
        let mut diags = vec![];
        crate::driver::check(&file, &mut diags);
        diags.sort_by_key(|d| d.span.lo);
        let items: Vec<String> = diags.iter().map(|d| diagnostic_json(text, d)).collect();
        format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[{}]}}}}", json::str(uri), items.join(","))
    }

    fn hover(&self, params: &Value) -> String {
        let Some((uri, text)) = self.document(params) else { return "null".into() };
        let (Some(line), Some(col)) = (
            params.get("position").and_then(|p| p.get("line")).and_then(Value::as_i64),
            params.get("position").and_then(|p| p.get("character")).and_then(Value::as_i64),
        ) else {
            return "null".into();
        };
        let file = SourceFile::new(uri, text.to_string());
        let Ok(project) = crate::tools::Project::load(&file) else { return "null".into() };
        let at = offset(text, line.max(0) as usize, col.max(0) as usize) as u32;
        match crate::tools::type_at(&project, at) {
            Some((ty, span)) => format!(
                "{{\"contents\":{{\"kind\":\"markdown\",\"value\":{}}},\"range\":{}}}",
                json::str(&format!("```siqod\n{ty}\n```")),
                range_json(text, span.lo as usize, span.hi as usize)
            ),
            None => "null".into(),
        }
    }

    fn formatting(&self, params: &Value) -> String {
        let Some((_, text)) = self.document(params) else { return "null".into() };
        match crate::fmt::format(text) {
            Some(formatted) if formatted != *text => {
                format!("[{{\"range\":{},\"newText\":{}}}]", range_json(text, 0, text.len()), json::str(&formatted))
            }
            _ => "[]".into(),
        }
    }
}

fn error_response(id: &str, code: i32, message: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":{}}}}}", json::str(message))
}

/// A diagnostic in LSP form; its machine-applicable fix travels in `data`.
fn diagnostic_json(text: &str, d: &Diag) -> String {
    let mut message = d.msg.clone();
    for n in &d.notes {
        message.push('\n');
        message.push_str(n);
    }
    let severity = if d.severity == Severity::Error { 1 } else { 2 };
    let edits: Vec<String> = d
        .fixes
        .iter()
        .map(|f| format!("{{\"range\":{},\"newText\":{}}}", range_json(text, f.span.lo as usize, f.span.hi as usize), json::str(&f.with)))
        .collect();
    format!(
        "{{\"range\":{},\"severity\":{severity},\"code\":{},\"source\":\"siq\",\"message\":{},\"data\":{{\"safe\":{},\"edits\":[{}]}}}}",
        range_json(text, d.span.lo as usize, d.span.hi.max(d.span.lo + 1).min(text.len() as u32) as usize),
        json::str(d.code),
        json::str(&message),
        d.safe_fix(),
        edits.join(",")
    )
}

/// Reads `Content-Length` framed messages until `exit` or end of input.
pub fn serve(mut input: impl BufRead, mut output: impl Write) -> i32 {
    let mut server = Server::new();
    loop {
        let mut length = None;
        loop {
            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => return server.exit_code(),
                Ok(_) => {}
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length:") {
                length = n.trim().parse::<usize>().ok();
            }
        }
        let Some(n) = length else { continue };
        let mut body = vec![0; n];
        if input.read_exact(&mut body).is_err() {
            return server.exit_code();
        }
        for reply in server.handle(&String::from_utf8_lossy(&body)) {
            let _ = write!(output, "Content-Length: {}\r\n\r\n{}", reply.len(), reply);
        }
        let _ = output.flush();
        if server.exited() {
            return server.exit_code();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_count_utf16_units() {
        let text = "ab\n😀x\n";
        assert_eq!(position(text, 0), (0, 0));
        assert_eq!(position(text, 3), (1, 0));
        assert_eq!(position(text, 7), (1, 2)); // after the emoji (two units)
        assert_eq!(position(text, 8), (1, 3));
        assert_eq!(offset(text, 1, 2), 7);
        assert_eq!(offset(text, 1, 1), 3, "inside a surrogate pair rounds to its start");
        assert_eq!(offset(text, 0, 99), 2, "clamped to the end of the line");
        assert_eq!(offset(text, 9, 0), text.len());
    }
}
