//! `siq mcp`, the Model Context Protocol server (6.2c): a conversation over standard input and output, recorded in
//! `tests/expect/mcp/conversation.txt` and replayed (every reply is compared with the recording, as the language
//! server's conversations are), and the answers that depend on files or on the length of the specification,
//! checked by what they say.
//!
//! The protocol is JSON-RPC 2.0, one message per line (the stdio transport of the Model Context Protocol). The
//! server speaks the handshake of 2024-11-05 to 2025-11-25 and the per-request form of 2026-07-28.
mod common;

use common::json;
use common::record::Recording;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    rec: Option<Recording>,
    next_id: i64,
}

impl Client {
    fn start(recording: Option<&str>) -> Client {
        // Windows' canonical paths (`\?\C:\...`) are not for the command shell the server starts its children with.
        let exe = std::path::PathBuf::from(common::siq().to_string_lossy().trim_start_matches("\\\\?\\").to_string());
        let mut child = Command::new(&exe).arg("mcp").arg("--exe").arg(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Client { child, stdin, out, rec: recording.map(Recording::open), next_id: 1 }
    }

    fn send(&mut self, body: &str) {
        writeln!(self.stdin, "{body}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// The next reply line (`None` at the end of the output).
    fn read(&mut self) -> Option<String> {
        let mut bytes = vec![];
        if self.out.read_until(10, &mut bytes).unwrap() == 0 {
            return None;
        }
        Some(String::from_utf8_lossy(&bytes).trim_end().to_string())
    }

    /// Send a request and return its reply; a recorded reply is compared.
    fn raw(&mut self, label: &str, body: &str) -> String {
        self.send(body);
        let r = self.read().expect("the server ended");
        if let Some(rec) = &mut self.rec {
            let n = rec.len() + 1;
            rec.check(&format!("{n:03} {label}"), &r);
        }
        r
    }

    fn request(&mut self, method: &str, params: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        self.raw(&format!("{method} {params}"), &format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}"))
    }

    fn notify(&mut self, method: &str) {
        self.send(&format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\"}}"));
    }

    /// `tools/call`: the text of the answer, and whether the call itself was refused.
    fn tool(&mut self, name: &str, args: &str) -> (String, bool) {
        let r = self.request("tools/call", &format!("{{\"name\":\"{name}\",\"arguments\":{args}}}"));
        let v = json::parse(&r).unwrap_or_else(|| panic!("not JSON: {r}"));
        let res = v.get("result").unwrap_or_else(|| panic!("no result: {r}"));
        let text = res.get("content").and_then(|c| c.as_array()).and_then(|c| c.first()).and_then(|c| c.get("text")).and_then(|t| t.as_str()).unwrap().to_string();
        let failed = matches!(res.get("isError"), Some(json::Value::Bool(true)));
        (text, failed)
    }

    fn finish(mut self) {
        drop(self.stdin);
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the server ends with status 0 at the end of its input");
        if let Some(rec) = self.rec {
            rec.finish();
        }
    }
}

const BROKEN: &str = "fn f()->Int{\n\"a\"\n}\nprint(f())";
const FIXABLE: &str = "fn f(x:Int)->Float{\nx.to[Float]()+1\n}\nprint(f(2))";

#[test]
fn the_mcp_server_answers_what_was_recorded() {
    let mut c = Client::start(Some("mcp/conversation"));
    let init = c.request("initialize", "{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"1\"}}");
    assert!(init.contains("\"protocolVersion\":\"2025-06-18\"") && init.contains("\"tools\":{"), "{init}");
    c.notify("notifications/initialized");
    c.request("ping", "{}");
    let list = c.request("tools/list", "{}");
    let names: Vec<String> = json::parse(&list).unwrap().get("result").unwrap().get("tools").unwrap().as_array().unwrap().iter().map(|t| t.get("name").unwrap().as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["check", "fix", "ctx", "api", "query", "explain", "topic", "run", "test", "fmt", "build"]);

    // check: brief by default, one line per finding
    let (text, failed) = c.tool("check", &format!("{{\"source\":{}}}", json::str("print(1)")));
    assert!(!failed && text.trim() == "ok", "{text}");
    let (text, failed) = c.tool("check", &format!("{{\"source\":{}}}", json::str(BROKEN)));
    assert!(!failed && text.contains("main.sq:2:1 E0400") && text.contains("[exit status 1]"), "{text}");
    let (text, _) = c.tool("check", &format!("{{\"source\":{},\"format\":\"json\"}}", json::str(FIXABLE)));
    assert!(text.contains("\"code\":\"E0400\"") && text.contains("\"fix\""), "{text}");
    // fix returns the program with the safe patches applied
    let (text, _) = c.tool("fix", &format!("{{\"source\":{}}}", json::str(FIXABLE)));
    assert!(text.contains("1.0"), "{text}");
    c.tool("fmt", &format!("{{\"source\":{}}}", json::str("fn  f( x : Int )->Int{\n    x+1\n}\nprint( f(1) )")));
    c.tool("fmt", &format!("{{\"source\":{},\"check\":true}}", json::str("fn  f( x : Int )->Int{\n    x+1\n}\nprint( f(1) )")));
    // run: output, arguments, the status of a trap with its message
    let (text, _) = c.tool("run", &format!("{{\"source\":{},\"args\":[\"1\",\"2\",\"3\"]}}", json::str("print(args().ints().sum())")));
    assert_eq!(text, "6\n");
    c.tool("run", &format!("{{\"source\":{}}}", json::str("let xs=[1,2]\nprint(xs[5])")));
    c.tool("test", &format!("{{\"source\":{}}}", json::str("fn f(x:Int)->Int{\nx+1\n}\ntest\"adds\"{\nassert f(1)==2\n}\ntest\"fails\"{\nassert f(1)==3\n}")));
    c.tool("explain", "{\"code\":\"E0400\"}");
    // a call that is wrong is an answer with isError, not a protocol error
    let (text, failed) = c.tool("ctx", "{}");
    assert!(failed && text.contains("needs `path` and `symbol`"), "{text}");
    let (text, failed) = c.tool("check", "{}");
    assert!(failed && text.contains("give `path`"), "{text}");
    // protocol errors
    let bad = c.request("tools/call", "{\"name\":\"nope\",\"arguments\":{}}");
    assert!(bad.contains("\"code\":-32602") && bad.contains("Unknown tool: nope"), "{bad}");
    c.request("no/such/method", "{}");
    c.raw("parse error", "{not json");
    // the per-request form of 2026-07-28
    let meta = "\"_meta\":{\"io.modelcontextprotocol/protocolVersion\":\"2026-07-28\",\"io.modelcontextprotocol/clientInfo\":{\"name\":\"t\",\"version\":\"1\"},\"io.modelcontextprotocol/clientCapabilities\":{}}";
    let d = c.request("server/discover", &format!("{{{meta}}}"));
    assert!(d.contains("\"supportedVersions\":[\"2026-07-28\"") && d.contains("\"resultType\":\"complete\""), "{d}");
    let r = c.request("tools/call", &format!("{{\"name\":\"explain\",\"arguments\":{{\"code\":\"E0430\"}},{meta}}}"));
    assert!(r.contains("\"resultType\":\"complete\"") && r.contains("E0430"), "{r}");
    let old = c.request("tools/list", "{\"_meta\":{\"io.modelcontextprotocol/protocolVersion\":\"1900-01-01\"}}");
    assert!(old.contains("\"code\":-32022") && old.contains("\"supported\":[\"2026-07-28\""), "{old}");
    c.finish();
}

/// The version asked for in `initialize` is answered when known, else the newest of the handshake era.
#[test]
fn initialize_negotiates_the_version() {
    let mut c = Client::start(None);
    for (asked, answered) in [("2024-11-05", "2024-11-05"), ("2025-03-26", "2025-03-26"), ("2025-11-25", "2025-11-25"), ("2030-01-01", "2025-11-25")] {
        let r = c.request("initialize", &format!("{{\"protocolVersion\":\"{asked}\",\"capabilities\":{{}},\"clientInfo\":{{\"name\":\"t\",\"version\":\"1\"}}}}"));
        let v = json::parse(&r).unwrap();
        assert_eq!(v.get("result").unwrap().get("protocolVersion").unwrap().as_str(), Some(answered), "{r}");
        assert!(v.get("result").unwrap().get("resultType").is_none(), "the handshake era has no resultType: {r}");
    }
    c.finish();
}

/// Output is sized for a context window: cut at a line end, with the offset that continues, and the pieces put
/// together are the whole.
#[test]
fn long_output_is_cut_with_a_hint_and_continues() {
    let mut c = Client::start(None);
    let full = std::fs::read_to_string(common::root().join("spec/siqod.llms.md")).unwrap().replace("\r\n", "\n");
    let mut got = String::new();
    let mut offset = 0;
    let mut pieces = 0;
    loop {
        let (text, failed) = c.tool("topic", &format!("{{\"name\":\"full\",\"max_chars\":3000,\"offset\":{offset}}}"));
        assert!(!failed, "{text}");
        assert!(text.chars().count() < 3300, "a piece of {} characters", text.chars().count());
        pieces += 1;
        match text.rfind("\n[truncated: lines ") {
            Some(at) => {
                got.push_str(&text[..at]);
                got.push('\n');
                let hint = &text[at..];
                let next: usize = hint.split("offset=").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
                assert!(next > offset, "the offset does not advance: {hint}");
                offset = next;
            }
            None => {
                // The last piece is marked with the lines it holds.
                let body = text.strip_prefix(&format!("[lines {}-", offset + 1)).map(|r| r.split_once("]\n").unwrap().1).unwrap_or(&text);
                got.push_str(body.trim_end_matches('\n'));
                break;
            }
        }
        assert!(pieces < 20);
    }
    assert!(pieces >= 4, "{pieces} pieces");
    assert_eq!(got.trim_end(), full.trim_end(), "the pieces are not the whole reference");
    // Past the end, and a limit smaller than a line.
    let (text, _) = c.tool("topic", "{\"name\":\"core\",\"offset\":100000}");
    assert!(text.starts_with("[nothing at line 100000"), "{text}");
    let (text, _) = c.tool("topic", "{\"name\":\"core\",\"max_chars\":10}");
    assert!(text.contains("[truncated:"), "{text}");
    c.finish();
}

/// The tools that take paths: `ctx`, `api`, `query`, `check` and `fix` on a file, `test` on a file, `build`.
#[test]
fn tools_work_on_files() {
    let dir = common::scratch("mcp");
    let file = dir.join("shapes.sq");
    std::fs::write(&file, "/// Twice.\npub fn twice(x:Int)->Int{\nx*2\n}\npub fn use_it()->Int{\ntwice(3)\n}\ntest\"twice\"{\nassert twice(2)==4\n}\n").unwrap();
    let p = file.to_string_lossy().replace('\\', "/");
    let mut c = Client::start(None);
    let (text, failed) = c.tool("ctx", &format!("{{\"path\":{},\"symbol\":\"twice\"}}", json::str(&p)));
    assert!(!failed && text.contains("fn twice(x:Int)->Int") || text.contains("twice"), "{text}");
    let (text, _) = c.tool("api", &format!("{{\"target\":{}}}", json::str(&p)));
    assert!(text.contains("twice") && !text.contains("x*2"), "{text}");
    let (text, _) = c.tool("api", "{\"target\":\"std.math\"}");
    assert!(text.contains("clamp"), "{text}");
    let (text, _) = c.tool("query", &format!("{{\"kind\":\"callers\",\"path\":{},\"function\":\"twice\"}}", json::str(&p)));
    assert!(text.contains("shapes.sq:6"), "{text}");
    let (text, _) = c.tool("query", &format!("{{\"kind\":\"type\",\"position\":{}}}", json::str(&format!("{p}:6:1"))));
    assert!(text.contains("Int"), "{text}");
    let (text, _) = c.tool("test", &format!("{{\"path\":{}}}", json::str(&p)));
    assert!(text.contains("1 passed, 0 failed"), "{text}");
    let (text, _) = c.tool("check", &format!("{{\"path\":{}}}", json::str(&p)));
    assert_eq!(text.trim(), "ok");
    // fix by path changes the file in place
    let broken = dir.join("broken.sq");
    std::fs::write(&broken, FIXABLE).unwrap();
    let bp = broken.to_string_lossy().replace('\\', "/");
    let (text, _) = c.tool("fix", &format!("{{\"path\":{}}}", json::str(&bp)));
    assert!(text.contains("1 fix applied"), "{text}");
    assert!(std::fs::read_to_string(&broken).unwrap().contains("+1.0"));
    // build writes where asked
    let out = dir.join(if cfg!(windows) { "shapes.exe" } else { "shapes_out" });
    std::fs::write(dir.join("hello.sq"), "print(\"hi\")\n").unwrap();
    let hp = dir.join("hello.sq").to_string_lossy().replace('\\', "/");
    let (text, _) = c.tool("build", &format!("{{\"path\":{},\"output\":{}}}", json::str(&hp), json::str(&out.to_string_lossy().replace('\\', "/"))));
    assert!(text.contains("wrote") && out.exists(), "{text}");
    c.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Servers that start at the same moment (the tests of this file do) keep their files apart: each runs its own
/// programs and gets its own answers, call after call.
#[test]
fn servers_started_together_never_share_files() {
    let ids: Vec<usize> = (0..6).collect();
    let bad: Vec<String> = common::parallel(&ids, |i| {
        let mut c = Client::start(None);
        let mut wrong = String::new();
        for k in 0..6 {
            let want = i * 100 + k;
            let (text, failed) = c.tool("run", &format!("{{\"source\":{}}}", json::str(&format!("print({want})"))));
            if failed || text.trim() != want.to_string() {
                wrong = format!("server {i} call {k}: wanted {want}, got {text:?}");
                break;
            }
        }
        c.finish();
        wrong
    })
    .into_iter()
    .filter(|w| !w.is_empty())
    .collect();
    assert!(bad.is_empty(), "{bad:?}");
}
