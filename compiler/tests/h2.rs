//! `std.http` over HTTP/2 (`std.h2`, `std.hpack`, 6.6) against peers that are not ours. Node's `http2` is the independent peer in both directions:
//! `src/cli.sq` (our client) against `tools/node_server.mjs`, and `tools/node_client.mjs` against `src/srv.sq` (our server), over h2c with prior
//! knowledge and over TLS (ALPN `h2`, the certificates of `tests/h2/certs`); both clients print the same lines, so `expected/cli.txt` is the record
//! for all four meetings, the same on the interpreter and natively (1, 2 and 8 threads). `src/codec.sq` is the framing and HPACK alone (no socket,
//! so also on wasm): the examples of RFC 7541 appendix C and the lines `tools/golden_codec.py` writes from a second implementation. `src/props.sq`
//! holds the laws and the hand-written cases (two `Core`s talking, flow control, hostile frames, our server against `tools/peer.py`'s raw peer), and
//! `src/fuzz.sq` is fuzzed by `siq fuzz`. Tests that need a peer are skipped (with a line on standard error) where there is no Python 3 or no node
//! with `http2`.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/h2"), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn expected(name: &str) -> String {
    lf(&std::fs::read_to_string(common::root().join("compiler/tests/h2/expected").join(name)).unwrap())
}

fn assert_text(got: &str, want: &str, what: &str) {
    let got = lf(got);
    if got != want {
        let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
        let first = g.iter().zip(w.iter()).position(|(a, b)| a != b).unwrap_or(g.len().min(w.len()));
        panic!("{what}: differs from the recorded lines, first at line {}:\n got: {}\nwant: {}", first + 1, g.get(first).unwrap_or(&"(none)"), w.get(first).unwrap_or(&"(none)"));
    }
}

/// A Python 3 (3.8 or later).
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)"]).output().is_ok_and(|o| o.status.success()))
}

/// A node whose `http2` has a client and a server (a feature probe, not a version).
fn node() -> Option<&'static str> {
    ["node"].into_iter().find(|c| Command::new(c).args(["-e", "const h=require('http2'); process.exit(typeof h.connect==='function'&&typeof h.createServer==='function'?0:1)"]).output().is_ok_and(|o| o.status.success()))
}

fn wait_for(child: &mut Child, secs: u64, what: &str) -> std::process::ExitStatus {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(s) = child.try_wait().unwrap() {
            return s;
        }
        if Instant::now() > end {
            let _ = child.kill();
            panic!("{what}: no end within {secs} seconds");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// How a program of `tests/h2/src` runs.
#[derive(Clone)]
enum How {
    Interpreter,
    /// An executable with this many threads.
    Exe(PathBuf, &'static str),
}

impl How {
    fn command(&self, dir: &Path, name: &str, args: &[String]) -> Command {
        let mut c;
        match self {
            How::Interpreter => {
                c = Command::new(common::siq());
                c.args(["run", &format!("src/{name}.sq")]);
                if !args.is_empty() {
                    c.arg("--");
                }
            }
            How::Exe(exe, threads) => {
                c = Command::new(exe);
                c.env("SIQ_THREADS", threads);
            }
        }
        c.args(args).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped());
        c
    }
}

/// Builds `name` as a native executable for `target` (`None`: this host).
fn build(dir: &Path, name: &str, target: Option<&str>) -> PathBuf {
    let exe = dir.join(format!("{name}{}", if target.is_none() && cfg!(windows) { ".exe" } else { "" }));
    let mut args = vec!["build".to_string(), format!("src/{name}.sq"), "-o".into(), exe.to_string_lossy().into_owned(), "--check-leaks".into()];
    if let Some(t) = target {
        args.extend(["--target".into(), t.into()]);
    }
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let o = common::siq_in(dir, &a);
    assert_eq!(o.status, 0, "{name}: {}", o.stderr);
    exe
}

struct Peer {
    child: Child,
    reader: BufReader<std::process::ChildStdout>,
    port: String,
}

/// Starts `cmd`, whose first line is `port N`.
fn start_peer(mut cmd: Command, what: &str) -> Peer {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let port = line.trim().strip_prefix("port ").unwrap_or_else(|| panic!("{what} said `{line}`")).to_string();
    Peer { child, reader, port }
}

impl Peer {
    /// What the peer printed after its port, when it ends.
    fn finish(mut self, what: &str) -> String {
        let mut rest = String::new();
        self.reader.read_to_string(&mut rest).unwrap();
        let s = wait_for(&mut self.child, 60, what);
        assert!(s.success(), "{what}: the peer ended with {s}:\n{rest}");
        rest
    }
}

fn run_program(mut cmd: Command, what: &str) -> String {
    let o = common::output_within(&mut cmd).unwrap();
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert_eq!((o.status.code(), err.as_str()), (Some(0), ""), "{what}: {}", common::text(&o.stdout));
    common::text(&o.stdout)
}

fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Our client against node's server: what the client printed (and what node printed, which is nothing).
fn client_run(node: &str, dir: &Path, how: &How, tls: bool) -> String {
    client_run_of(node, dir, how, tls, "node_server.mjs", "cli", "")
}

/// `client_run` for any pair of a node server (`script`, which prints what is in `rest_want` when it ends) and a client program of `src`.
fn client_run_of(node: &str, dir: &Path, how: &How, tls: bool, script: &str, prog: &str, rest_want: &str) -> String {
    let certs = dir.join("certs");
    let mut cmd = Command::new(node);
    cmd.arg(dir.join("tools").join(script));
    if tls {
        cmd.args([path(&certs.join("chain.pem")), path(&certs.join("key.pem"))]);
    }
    let peer = start_peer(cmd, "node_server.mjs");
    let mut cargs = vec![peer.port.clone()];
    if tls {
        cargs.push(path(&certs.join("root.pem")));
    }
    let out = run_program(how.command(dir, prog, &cargs), "the client");
    let rest = peer.finish(script);
    assert_eq!(lf(&rest), rest_want, "node's server printed something else at the end");
    out
}

/// Our server against node's client: what the client printed (and what the server printed).
fn server_run(node: &str, dir: &Path, how: &How, tls: bool) -> String {
    server_run_of(node, dir, how, tls, "srv", "node_client.mjs")
}

/// `server_run` for any pair of a server program of `src` and a node client (`script`).
fn server_run_of(node: &str, dir: &Path, how: &How, tls: bool, prog: &str, script: &str) -> String {
    let certs = dir.join("certs");
    let portfile = dir.join("port.txt");
    let _ = std::fs::remove_file(&portfile);
    let mut sargs = vec![path(&portfile)];
    if tls {
        sargs.extend([path(&certs.join("chain.pem")), path(&certs.join("key.pem"))]);
    }
    let mut server = how.command(dir, prog, &sargs).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    let port = loop {
        if let Ok(t) = std::fs::read_to_string(&portfile) {
            if !t.is_empty() {
                break t;
            }
        }
        if Instant::now() > end || server.try_wait().unwrap().is_some() {
            let _ = server.kill();
            let mut e = String::new();
            let _ = server.stderr.take().unwrap().read_to_string(&mut e);
            panic!("the server wrote no port: {e}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut cmd = Command::new(node);
    cmd.arg(dir.join("tools").join(script)).arg(&port);
    if tls {
        cmd.arg(path(&certs.join("root.pem")));
    }
    let o = common::output_within(&mut cmd).unwrap();
    assert!(o.status.success(), "node: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
    let mut out = String::new();
    server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let mut err = String::new();
    server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let status = wait_for(&mut server, 60, "the server");
    assert_eq!((status.code(), err.as_str(), common::text(out.as_bytes())), (Some(0), "", String::new()), "the server");
    common::text(&o.stdout)
}

/// Our server against the raw peer of `tools/peer.py` (frames written by hand: the windows to the byte, the connection errors, a flood of resets).
fn raw_run(py: &str, dir: &Path, how: &How) -> String {
    raw_run_of(py, dir, how, "srv", "peer.py")
}

/// `raw_run` for any server program of `src` and raw peer of `tools`.
fn raw_run_of(py: &str, dir: &Path, how: &How, prog: &str, script: &str) -> String {
    let portfile = dir.join("port.txt");
    let _ = std::fs::remove_file(&portfile);
    let mut server = how.command(dir, prog, &[path(&portfile)]).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    let port = loop {
        if let Ok(t) = std::fs::read_to_string(&portfile) {
            if !t.is_empty() {
                break t;
            }
        }
        if Instant::now() > end || server.try_wait().unwrap().is_some() {
            let _ = server.kill();
            panic!("the server wrote no port");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let o = common::output_within(Command::new(py).arg(dir.join("tools").join(script)).arg(&port)).unwrap();
    if !o.status.success() {
        let _ = server.kill();
        panic!("{script}: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
    }
    let mut out = String::new();
    server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let mut err = String::new();
    server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let status = wait_for(&mut server, 60, "the server");
    assert_eq!((status.code(), err.as_str(), common::text(out.as_bytes())), (Some(0), "", String::new()), "the server");
    common::text(&o.stdout)
}

/// Both directions, h2c and TLS, for one way of running.
fn check_all(node: &str, dir: &Path, how: &dyn Fn(&str) -> How, label: &str, tls_too: bool) {
    let want = expected("cli.txt");
    assert_text(&client_run(node, dir, &how("cli"), false), &want, &format!("{label}: our client against node (h2c)"));
    assert_text(&server_run(node, dir, &how("srv"), false), &want, &format!("{label}: node against our server (h2c)"));
    if tls_too {
        assert_text(&client_run(node, dir, &how("cli"), true), &want, &format!("{label}: our client against node (TLS)"));
        assert_text(&server_run(node, dir, &how("srv"), true), &want, &format!("{label}: node against our server (TLS)"));
    }
}

#[test]
fn our_client_and_server_agree_with_node_on_the_interpreter() {
    let Some(node) = node() else {
        eprintln!("skipped: no node with http2");
        return;
    };
    let dir = package("h2-peers-interp");
    check_all(node, &dir, &|_| How::Interpreter, "interpreter", true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn our_client_and_server_agree_with_node_natively_for_every_number_of_threads() {
    let Some(node) = node() else {
        eprintln!("skipped: no node with http2");
        return;
    };
    let dir = package("h2-peers-native");
    let exes: Vec<(&str, PathBuf)> = ["cli", "srv"].iter().map(|n| (*n, build(&dir, n, None))).collect();
    for threads in ["1", "2", "8"] {
        let how = |n: &str| How::Exe(exes.iter().find(|(m, _)| *m == n).unwrap().1.clone(), threads);
        check_all(node, &dir, &how, &format!("native, {threads} threads"), threads == "1");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn our_server_answers_a_raw_peer_and_refuses_what_the_rfc_forbids() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("h2-raw-interp");
    assert_text(&raw_run(py, &dir, &How::Interpreter), &expected("peer_srv.txt"), "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let dir = package("h2-raw-native");
        let exe = build(&dir, "srv", None);
        for threads in ["1", "8"] {
            assert_text(&raw_run(py, &dir, &How::Exe(exe.clone(), threads)), &expected("peer_srv.txt"), &format!("native, {threads} threads"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A node whose `http2` has the setting of extended CONNECT (RFC 8441): a feature probe, not a version.
fn node_connect() -> Option<&'static str> {
    node().filter(|c| Command::new(c).args(["-e", "const h=require('http2'); process.exit('enableConnectProtocol' in h.getDefaultSettings()?0:1)"]).output().is_ok_and(|o| o.status.success()))
}

/// WebSocket over HTTP/2 (6.6e2): our client against node's server and node's client against our server print the same 13 lines (ordinary requests,
/// WebSocket streams, a refusal, all on one connection), in both directions, over h2c and TLS.
fn check_ws(node: &str, dir: &Path, how: &dyn Fn(&str) -> How, label: &str, tls_too: bool) {
    let want = expected("ws.txt");
    for tls in [false, true] {
        if tls && !tls_too {
            continue;
        }
        let kind = if tls { "TLS" } else { "h2c" };
        assert_text(&client_run_of(node, dir, &how("wscli"), tls, "node_ws_server.mjs", "wscli", "sessions 1\n"), &want, &format!("{label}: our client against node ({kind})"));
        assert_text(&server_run_of(node, dir, &how("wssrv"), tls, "wssrv", "node_ws_client.mjs"), &want, &format!("{label}: node against our server ({kind})"));
    }
}

#[test]
fn websocket_over_http2_agrees_with_node_on_the_interpreter() {
    let Some(node) = node_connect() else {
        eprintln!("skipped: no node with http2 and extended CONNECT");
        return;
    };
    let dir = package("h2ws-peers-interp");
    check_ws(node, &dir, &|_| How::Interpreter, "interpreter", true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn websocket_over_http2_agrees_with_node_natively_for_every_number_of_threads() {
    let Some(node) = node_connect() else {
        eprintln!("skipped: no node with http2 and extended CONNECT");
        return;
    };
    let dir = package("h2ws-peers-native");
    let exes: Vec<(&str, PathBuf)> = ["wscli", "wssrv"].iter().map(|n| (*n, build(&dir, n, None))).collect();
    for threads in ["1", "2", "8"] {
        let how = |n: &str| How::Exe(exes.iter().find(|(m, _)| *m == n).unwrap().1.clone(), threads);
        check_ws(node, &dir, &how, &format!("native, {threads} threads"), threads == "1");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn our_server_speaks_websocket_over_http2_to_a_raw_peer() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("h2ws-raw-interp");
    assert_text(&raw_run_of(py, &dir, &How::Interpreter, "wssrv", "wspeer.py"), &expected("wspeer.txt"), "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let dir = package("h2ws-raw-native");
        let exe = build(&dir, "wssrv", None);
        for threads in ["1", "2", "8"] {
            assert_text(&raw_run_of(py, &dir, &How::Exe(exe.clone(), threads), "wssrv", "wspeer.py"), &expected("wspeer.txt"), &format!("native, {threads} threads"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The retry of requests the server did not process (after GOAWAY): our client against the raw server of `tools/goaway_server.py`.
fn goaway_run(py: &str, dir: &Path, how: &How) -> (String, String) {
    let mut cmd = Command::new(py);
    cmd.arg(dir.join("tools/goaway_server.py"));
    let peer = start_peer(cmd, "goaway_server.py");
    let out = run_program(how.command(dir, "goaway", &[peer.port.clone()]), "the client");
    let rest = peer.finish("goaway_server.py");
    (out, rest)
}

#[test]
fn requests_the_server_did_not_process_go_again_on_a_new_connection() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("h2-goaway");
    let (out, rest) = goaway_run(py, &dir, &How::Interpreter);
    assert_text(&out, &expected("goaway.txt"), "the client on the interpreter");
    assert_text(&rest, &expected("goaway_srv.txt"), "the server's log, the interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "goaway", None);
        for threads in ["1", "2", "8"] {
            let (out, rest) = goaway_run(py, &dir, &How::Exe(exe.clone(), threads));
            assert_text(&out, &expected("goaway.txt"), &format!("the client natively, {threads} threads"));
            assert_text(&rest, &expected("goaway_srv.txt"), &format!("the server's log, {threads} threads"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `src/wsloop.sq`: servers and clients in one program (the options of `ws.connect_with`, a WebSocket that shares a client's connection), no peer: the same
/// lines on the interpreter and natively with 1, 2 and 8 threads.
#[test]
fn websocket_over_http2_in_one_program_prints_the_same_lines_everywhere() {
    let dir = package("h2ws-loop");
    let certs = dir.join("certs");
    let args: Vec<String> = ["chain.pem", "key.pem", "root.pem"].iter().map(|f| path(&certs.join(f))).collect();
    assert_text(&run_program(How::Interpreter.command(&dir, "wsloop", &args), "the interpreter"), &expected("wsloop.txt"), "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "wsloop", None);
        for threads in ["1", "2", "8"] {
            assert_text(&run_program(How::Exe(exe.clone(), threads).command(&dir, "wsloop", &args), "native"), &expected("wsloop.txt"), &format!("native, {threads} threads"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_framing_and_hpack_agree_with_a_second_implementation() {
    let dir = package("h2-codec");
    let o = common::siq_in(&dir, &["run", "src/codec.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_text(&o.stdout, &expected("codec.txt"), "interpreter");
    if let Some(py) = python() {
        let ran = Command::new(py).arg(dir.join("tools/golden_codec.py")).arg(common::root().join("compiler/tests/h2/expected/codec.txt")).output().unwrap();
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    } else {
        eprintln!("skipped: no Python 3");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_framing_and_hpack_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("h2-codec-native");
    let exe = build(&dir, "codec", None);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_text(&common::text(&ran.stdout), &expected("codec.txt"), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// F-003 of the second review: the accounting of the HPACK decoder (`src/accounting.sq`: the block of the report, a chain of blocks that name one entry, a sweep over random
/// octets) prints the same lines on the interpreter, natively with 1 and 8 threads and on `wasm`; they are in `expected/accounting.txt` (the table never below 0 or over its limit).
#[test]
fn the_accounting_of_hpack_is_the_same_on_every_back_end() {
    let dir = package("h2-accounting");
    let want = expected("accounting.txt");
    let o = common::siq_in(&dir, &["run", "src/accounting.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_text(&o.stdout, &want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "accounting", None);
        for threads in ["1", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
            assert_text(&common::text(&ran.stdout), &want, &format!("native, {threads} threads"));
        }
    }
    let module = dir.join("accounting.wasm");
    let b = common::siq_in(&dir, &["build", "src/accounting.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    match runtime() {
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_text(&common::text(&ran.stdout), &want, "wasm");
        }
        None => eprintln!("the wasm module was not run: no WASI runtime (wasmtime or node)"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

/// The framing and HPACK need no socket, so they build for `wasm`; the calls that do are refused with E0218 like `std.net`'s.
#[test]
fn the_codec_runs_on_wasm_and_sockets_are_refused_there() {
    let dir = package("h2-wasm");
    let module = dir.join("codec.wasm");
    let o = common::siq_in(&dir, &["build", "src/codec.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_text(&common::text(&ran.stdout), &expected("codec.txt"), "wasm");
        }
        None => eprintln!("the wasm module was not run: no WASI runtime (wasmtime or node)"),
    }
    let o = common::siq_in(&dir, &["build", "src/connect.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("E0218") && o.stderr.contains("std.net"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The hand-written cases and the laws (`siq test`: two cores talking, flow control, every frame the RFC forbids, HPACK's limits).
#[test]
fn the_cases_and_the_laws_hold() {
    let dir = package("h2-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fuzz blocks find nothing (a few seconds each; `siq fuzz` for longer), on the interpreter and natively.
#[test]
fn the_parser_the_decoder_and_the_cores_survive_fuzzing() {
    let dir = package("h2-fuzz");
    for native in [false, true] {
        let mut args = vec!["fuzz", "src/fuzz.sq", "--time", "3", "--no-save"];
        if native {
            args.push("--native");
        }
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("no crash") && !o.stdout.contains("crash saved"), "{}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
