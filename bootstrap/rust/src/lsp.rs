//! `siq lsp`: a language server over standard input and output.
//!
//! Documents are synchronized in full. Every change is re-checked and its
//! diagnostics published, with each diagnostic's fix attached as data for
//! editors. Requests: hover (the type under the cursor), go to definition,
//! document symbols, code actions (the fixes of diagnostics), completion and
//! formatting. Positions count UTF-16 code units, as the protocol says.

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
    /// The latest text of each document that parsed, for completion in code being typed.
    good: HashMap<String, String>,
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
                "{{\"capabilities\":{{\"textDocumentSync\":1,\"hoverProvider\":true,\"documentFormattingProvider\":true,\"definitionProvider\":true,\"documentSymbolProvider\":true,\"codeActionProvider\":true,\"completionProvider\":{{\"triggerCharacters\":[\".\"]}}}},\"serverInfo\":{{\"name\":\"siq\",\"version\":{}}}}}",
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
                    self.good.remove(uri);
                    out.push(format!("{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":{},\"diagnostics\":[]}}}}", json::str(uri)));
                }
                None
            }
            "textDocument/hover" => Some(self.hover(&params)),
            "textDocument/definition" => Some(self.definition(&params)),
            "textDocument/documentSymbol" => Some(self.symbols(&params)),
            "textDocument/codeAction" => Some(self.code_actions(&params)),
            "textDocument/completion" => Some(self.completion(&params)),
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
    fn publish(&mut self, uri: &str) -> String {
        let text = &self.docs[uri];
        let file = SourceFile::new(uri, text.clone());
        let mut diags = vec![];
        if crate::driver::check(&file, &mut diags).is_some() {
            self.good.insert(uri.to_string(), text.clone());
        }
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

    /// The cursor of a request: byte offset into the document.
    fn cursor(text: &str, params: &Value) -> Option<usize> {
        let p = params.get("position")?;
        Some(offset(text, p.get("line")?.as_i64()?.max(0) as usize, p.get("character")?.as_i64()?.max(0) as usize))
    }

    fn definition(&self, params: &Value) -> String {
        let Some((uri, text)) = self.document(params) else { return "null".into() };
        let Some(at) = Self::cursor(text, params) else { return "null".into() };
        let file = SourceFile::new(uri, text.to_string());
        let Ok(project) = crate::tools::Project::load(&file) else { return "null".into() };
        match project.definition(text, at) {
            Some(span) => format!("{{\"uri\":{},\"range\":{}}}", json::str(uri), range_json(text, span.lo as usize, span.hi as usize)),
            None => "null".into(),
        }
    }

    fn symbols(&self, params: &Value) -> String {
        let Some((uri, text)) = self.document(params) else { return "[]".into() };
        let file = SourceFile::new(uri, text.to_string());
        let Ok(project) = crate::tools::Project::load(&file) else { return "[]".into() };
        fn symbol_json(text: &str, s: &crate::tools::Symbol) -> String {
            let children: Vec<String> = s.children.iter().map(|c| symbol_json(text, c)).collect();
            format!(
                "{{\"name\":{},\"kind\":{},\"range\":{},\"selectionRange\":{},\"children\":[{}]}}",
                json::str(&s.name),
                s.kind,
                range_json(text, s.range.lo as usize, s.range.hi as usize),
                range_json(text, s.selection.lo as usize, s.selection.hi as usize),
                children.join(",")
            )
        }
        format!("[{}]", project.symbols().iter().map(|s| symbol_json(text, s)).collect::<Vec<_>>().join(","))
    }

    /// Quick fixes for the diagnostics that touch the requested range.
    fn code_actions(&self, params: &Value) -> String {
        let Some((uri, text)) = self.document(params) else { return "[]".into() };
        let range = params.get("range");
        let end_of = |key: &str| -> Option<usize> {
            let p = range?.get(key)?;
            Some(offset(text, p.get("line")?.as_i64()?.max(0) as usize, p.get("character")?.as_i64()?.max(0) as usize))
        };
        let (Some(lo), Some(hi)) = (end_of("start"), end_of("end")) else { return "[]".into() };
        let file = SourceFile::new(uri, text.to_string());
        let mut diags = vec![];
        crate::driver::check(&file, &mut diags);
        let mut actions = vec![];
        for d in diags.iter().filter(|d| !d.fixes.is_empty() && (d.span.lo as usize) <= hi && (d.span.hi as usize) >= lo) {
            let edits: Vec<String> = d
                .fixes
                .iter()
                .map(|f| format!("{{\"range\":{},\"newText\":{}}}", range_json(text, f.span.lo as usize, f.span.hi as usize), json::str(&f.with)))
                .collect();
            let title = match d.fixes.as_slice() {
                [f] if !f.with.is_empty() && f.with.len() <= 40 && !f.with.contains('\n') => format!("{}: change to `{}`", d.code, f.with),
                _ => format!("{}: apply the suggested fix", d.code),
            };
            actions.push(format!(
                "{{\"title\":{},\"kind\":\"quickfix\",\"isPreferred\":{},\"diagnostics\":[{}],\"edit\":{{\"changes\":{{{}:[{}]}}}}}}",
                json::str(&title),
                d.safe_fix(),
                diagnostic_json(text, d),
                json::str(uri),
                edits.join(",")
            ));
        }
        format!("[{}]", actions.join(","))
    }

    fn completion(&self, params: &Value) -> String {
        let Some((uri, text)) = self.document(params) else { return "[]".into() };
        let Some(at) = Self::cursor(text, params) else { return "[]".into() };
        let prefix_lo = text[..at].rfind(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
        let prefix = &text[prefix_lo..at];
        let items = if text[..prefix_lo].ends_with('.') { self.member_completions(uri, text, prefix_lo - 1) } else { self.scope_completions(uri, text, at) };
        let kept: Vec<String> = items
            .iter()
            .filter(|c| c.label.starts_with(prefix))
            .map(|c| format!("{{\"label\":{},\"kind\":{},\"detail\":{}}}", json::str(&c.label), c.kind, json::str(&c.detail)))
            .collect();
        format!("[{}]", kept.join(","))
    }

    /// Names after `receiver.`: the members of a module or type, or the methods
    /// and fields of the value's type. The unfinished member is cut out so the
    /// rest of the file still checks.
    fn member_completions(&self, uri: &str, text: &str, dot: usize) -> Vec<crate::tools::Completion> {
        let end = text[dot..].find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).map_or(text.len(), |i| dot + i);
        let cut = format!("{}{}", &text[..dot], &text[end..]);
        let file = SourceFile::new(uri, cut.clone());
        let Ok(project) = crate::tools::Project::load(&file) else { return vec![] };
        let Some(&last) = cut.as_bytes()[..dot].last() else { return vec![] };
        let _ = last;
        // A bare name before the dot may be a module or a type.
        if let Some((lo, hi)) = crate::tools::word_at(&cut, dot) {
            let word = &cut[lo..hi];
            if hi == dot && !cut[..lo].ends_with('.') {
                if let Some(module) = project.is_module(word) {
                    return project.module_members(&module);
                }
                if word.starts_with(|c: char| c.is_uppercase()) {
                    return project.type_members(word);
                }
            }
        }
        let Some((ty, _)) = crate::tools::type_at(&project, (dot - 1) as u32) else { return vec![] };
        let head = ty.split('[').next().unwrap_or(&ty).trim().to_string();
        let mut out = project.fields_of(&head);
        out.extend(project.methods_of(&head).into_iter().filter(|c| c.kind == 2));
        out
    }

    /// Names visible at the cursor, from the file as it last parsed when it does not now.
    fn scope_completions(&self, uri: &str, text: &str, at: usize) -> Vec<crate::tools::Completion> {
        let file = SourceFile::new(uri, text.to_string());
        if let Ok(project) = crate::tools::Project::load(&file) {
            return project.names_in_scope(at as u32);
        }
        match self.good.get(uri) {
            Some(old) => match crate::tools::Project::load(&SourceFile::new(uri, old.clone())) {
                Ok(project) => project.names_in_scope(u32::MAX),
                Err(_) => vec![],
            },
            None => vec![],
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
