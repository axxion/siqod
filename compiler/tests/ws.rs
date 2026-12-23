//! `std.ws` (6.6) and the UDP calls of `std.net` against peers that are not ours. `tests/ws/tools/peer.py` is an RFC 6455 client and server
//! written for the tests (its own framing, handshake and checks: it shares nothing with `std/ws.sq`); `udp_peer.py` is a UDP peer on Python's
//! `socket`; node's built-in `WebSocket` is a third client where this node has one. The Siqod programs of `tests/ws/src` (`cli.sq`, `srv.sq`,
//! `udp.sq`) print what they see, the peers print what they saw, and `tests/ws/expected` holds both, the same on the interpreter, natively (1, 2
//! and 8 threads), over TLS (`wss`, natively), and, where `qemu-aarch64` or `qemu-riscv64` run loopback, on `linux-arm64` and `linux-riscv64`.
//! `codec.sq` is the framing alone (no socket, so also on wasm): 2,926 lines that `tools/golden_codec.py` writes from a second implementation.
//! The laws and the hand-written cases (`src/props.sq`) run on the interpreter; `src/fuzz.sq` is fuzzed by `siq fuzz`. Tests that need a peer are
//! skipped (with a line on standard error) where there is no Python 3 (or no node with `WebSocket`).

mod common;

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/ws"), &dir);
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
    lf(&std::fs::read_to_string(common::root().join("compiler/tests/ws/expected").join(name)).unwrap())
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

/// A node whose `WebSocket` exists (22 and later).
fn node() -> Option<&'static str> {
    ["node"].into_iter().find(|c| Command::new(c).args(["-e", "process.exit(typeof WebSocket === 'undefined' ? 1 : 0)"]).output().is_ok_and(|o| o.status.success()))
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

/// How a program of `tests/ws/src` runs.
#[derive(Clone)]
enum How {
    Interpreter,
    /// An executable (and the emulator that runs it, for another architecture) with this many threads.
    Exe(PathBuf, Option<String>, &'static str),
}

impl How {
    fn command(&self, dir: &Path, name: &str, args: &[String]) -> Command {
        let mut c;
        match self {
            How::Interpreter => {
                c = Command::new(common::siq());
                c.args(["run", &format!("src/{name}.sq")]);
            }
            How::Exe(exe, emu, threads) => {
                c = match emu {
                    Some(q) => {
                        let mut c = Command::new(q);
                        c.arg(exe);
                        c
                    }
                    None => Command::new(exe),
                };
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

/// Starts `python tools/FILE args...`, whose first line is `port N`.
fn start_peer(py: &str, dir: &Path, file: &str, args: &[String]) -> Peer {
    let mut child = Command::new(py).arg(dir.join("tools").join(file)).args(args).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let port = line.trim().strip_prefix("port ").unwrap_or_else(|| panic!("{file} said `{line}`")).to_string();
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
    assert_eq!((o.status.code(), err.as_str()), (Some(0), ""), "{what}");
    common::text(&o.stdout)
}

/// A client program against the Python server: (what the client printed, what the peer printed). `tls` names the directory of the test certificates.
fn client_run(py: &str, dir: &Path, how: &How, tls: bool) -> (String, String) {
    let certs = dir.join("certs");
    let mut pargs = vec!["serve".to_string(), "38".to_string()];
    let mut cargs = vec![];
    if tls {
        pargs.extend([certs.join("chain.pem").to_string_lossy().into_owned(), certs.join("key.pem").to_string_lossy().into_owned()]);
    }
    let peer = start_peer(py, dir, "peer.py", &pargs);
    cargs.push(peer.port.clone());
    if tls {
        cargs.push(certs.join("root.pem").to_string_lossy().into_owned());
    }
    let out = run_program(how.command(dir, "cli", &cargs), "the client");
    (out, peer.finish("peer.py serve"))
}

/// A server program against the Python client (or node's): (what the server printed, what the client printed).
fn server_run(py: &str, dir: &Path, how: &How, tls: bool, node_client: Option<&str>) -> (String, String) {
    let certs = dir.join("certs");
    let portfile = dir.join("port.txt");
    let _ = std::fs::remove_file(&portfile);
    let count = if node_client.is_some() { "3" } else { "50" };
    let mut sargs = vec![portfile.to_string_lossy().into_owned(), count.to_string()];
    if tls {
        sargs.extend([certs.join("chain.pem").to_string_lossy().into_owned(), certs.join("key.pem").to_string_lossy().into_owned()]);
    }
    let mut server = how.command(dir, "srv", &sargs).spawn().unwrap();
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
    let peer_out = match node_client {
        Some(node) => {
            let o = common::output_within(Command::new(node).arg(dir.join("tools/node_client.mjs")).arg(&port)).unwrap();
            assert!(o.status.success(), "node: {}", String::from_utf8_lossy(&o.stderr));
            common::text(&o.stdout)
        }
        None => {
            let mut a = vec!["client".to_string(), port.clone()];
            if tls {
                a.push(certs.join("root.pem").to_string_lossy().into_owned());
            }
            let o = common::output_within(Command::new(py).arg(dir.join("tools/peer.py")).args(&a)).unwrap();
            assert!(o.status.success(), "peer.py client: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
            common::text(&o.stdout)
        }
    };
    let mut out = String::new();
    server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let mut err = String::new();
    server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let status = wait_for(&mut server, 60, "the server");
    assert_eq!((status.code(), err.as_str()), (Some(0), ""), "the server: {out}");
    (common::text(out.as_bytes()), peer_out)
}

/// The one-port server (`hws`: HTTP routes and WebSocket on one `http.Server`) against `tools/hpeer.py` (or node's `fetch` and `WebSocket`): (what the server printed, what the client printed). The client ends the server with a request for `/quit`.
fn hws_run(py: &str, dir: &Path, how: &How, tls: bool, node_client: Option<&str>) -> (String, String) {
    let certs = dir.join("certs");
    let portfile = dir.join("hws_port.txt");
    let _ = std::fs::remove_file(&portfile);
    let mut sargs = vec![portfile.to_string_lossy().into_owned()];
    if tls {
        sargs.extend([certs.join("chain.pem").to_string_lossy().into_owned(), certs.join("key.pem").to_string_lossy().into_owned()]);
    }
    let mut server = how.command(dir, "hws", &sargs).spawn().unwrap();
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
            panic!("the one-port server wrote no port: {e}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let peer = match node_client {
        Some(node) => {
            let o = common::output_within(Command::new(node).arg(dir.join("tools/node_hws.mjs")).arg(&port)).unwrap();
            assert!(o.status.success(), "node: {}", String::from_utf8_lossy(&o.stderr));
            o
        }
        None => {
            let mut a = vec![dir.join("tools/hpeer.py").to_string_lossy().into_owned(), port.clone()];
            if tls {
                a.push(certs.join("root.pem").to_string_lossy().into_owned());
            }
            let o = common::output_within(Command::new(py).args(&a)).unwrap();
            assert!(o.status.success(), "hpeer.py: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
            o
        }
    };
    let mut out = String::new();
    server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let mut err = String::new();
    server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let status = wait_for(&mut server, 60, "the one-port server");
    assert_eq!((status.code(), err.as_str()), (Some(0), ""), "the one-port server: {out}");
    (common::text(out.as_bytes()), common::text(&peer.stdout))
}

fn udp_run(py: &str, dir: &Path, how: &How) -> (String, String) {
    let peer = start_peer(py, dir, "udp_peer.py", &[]);
    let out = run_program(how.command(dir, "udp", &[peer.port.clone()]), "the UDP program");
    (out, peer.finish("udp_peer.py"))
}

/// Every scenario for one way of running (`how` names the program: `cli`, `srv` or `udp`).
fn check_all(py: &str, dir: &Path, how: &dyn Fn(&str) -> How, label: &str, tls_too: bool) {
    let (c, p) = client_run(py, dir, &how("cli"), false);
    assert_text(&c, &expected("cli.txt"), &format!("{label}: the client"));
    assert_text(&p, &expected("peer_serve.txt"), &format!("{label}: the server peer"));
    let (s, p) = server_run(py, dir, &how("srv"), false, None);
    assert_text(&s, &expected("srv.txt"), &format!("{label}: the server"));
    assert_text(&p, &expected("peer_client.txt"), &format!("{label}: the client peer"));
    if let Some(n) = node() {
        let (s, p) = server_run(py, dir, &how("srv"), false, Some(n));
        assert_text(&s, &expected("srv_node.txt"), &format!("{label}: the server (node)"));
        assert_text(&p, &expected("peer_node.txt"), &format!("{label}: node"));
    } else {
        eprintln!("{label}: node's WebSocket skipped: no node 22 here");
    }
    // HTTP routes and a WebSocket on one server and one port: keep-alive, pipelining, a body before the upgrade, refusals, 12 clients at once.
    let (s, p) = hws_run(py, dir, &how("hws"), false, None);
    assert_text(&s, &expected("hws_srv.txt"), &format!("{label}: the one-port server"));
    assert_text(&p, &expected("hws_peer.txt"), &format!("{label}: the one-port peer"));
    if let Some(n) = node() {
        let (s, p) = hws_run(py, dir, &how("hws"), false, Some(n));
        assert_text(&s, &expected("hws_srv.txt"), &format!("{label}: the one-port server (node)"));
        assert_text(&p, &expected("hws_node.txt"), &format!("{label}: the one-port node"));
    }
    let (u, p) = udp_run(py, dir, &how("udp"));
    assert_text(&u, &expected("udp.txt"), &format!("{label}: UDP"));
    assert_text(&p, &expected("peer_udp.txt"), &format!("{label}: the UDP peer"));
    if tls_too {
        // The same over TLS; Python cannot half-close an SSL socket, so its line for the cut frame is not printed.
        let (c, p) = client_run(py, dir, &how("cli"), true);
        assert_text(&c, &expected("cli.txt"), &format!("{label}: the client over TLS"));
        assert_text(&p, &expected("peer_serve.txt"), &format!("{label}: the server peer over TLS"));
        let (s, p) = server_run(py, dir, &how("srv"), true, None);
        assert_text(&s, &expected("srv.txt"), &format!("{label}: the server over TLS"));
        let want: String = expected("peer_client.txt").lines().filter(|l| !l.starts_with("peer: frame cut")).map(|l| format!("{l}\n")).collect();
        assert_text(&p, &want, &format!("{label}: the client peer over TLS"));
        // One port, HTTPS routes and wss: the same lines as without TLS.
        let (s, p) = hws_run(py, dir, &how("hws"), true, None);
        assert_text(&s, &expected("hws_srv.txt"), &format!("{label}: the one-port server over TLS"));
        assert_text(&p, &expected("hws_peer.txt"), &format!("{label}: the one-port peer over TLS"));
    }
}

#[test]
fn the_framing_agrees_with_a_second_implementation() {
    let dir = package("ws-codec");
    let o = common::siq_in(&dir, &["run", "src/codec.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_text(&o.stdout, &expected("codec.txt"), "interpreter");
    if let Some(py) = python() {
        let ran = Command::new(py).arg(dir.join("tools/golden_codec.py")).arg(common::root().join("compiler/tests/ws/expected/codec.txt")).output().unwrap();
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    } else {
        eprintln!("skipped: no Python 3");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_framing_is_the_same_natively_for_every_number_of_threads() {
    let dir = package("ws-codec-native");
    let exe = build(&dir, "codec", None);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_text(&common::text(&ran.stdout), &expected("codec.txt"), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The framing needs no socket, so it builds for `wasm`; the calls that do are refused with E0218 like `std.net`'s.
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

#[test]
fn the_framing_runs_on_wasm_and_sockets_are_refused_there() {
    let dir = package("ws-wasm");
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

/// The hand-written cases and the laws (`siq test`: RFC 6455's examples, a loopback exchange between two tasks, the framing's rules).
#[test]
fn the_cases_and_the_laws_hold() {
    let dir = package("ws-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fuzz blocks find nothing (a few seconds each; `siq fuzz` for longer).
#[test]
fn the_frame_parser_survives_fuzzing() {
    let dir = package("ws-fuzz");
    let o = common::siq_in(&dir, &["fuzz", "src/fuzz.sq", "--time", "4", "--no-save"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("no crash") && !o.stdout.contains("crash saved"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clients_and_servers_agree_with_the_peers_on_the_interpreter() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("ws-peers-interp");
    check_all(py, &dir, &|_| How::Interpreter, "interpreter", false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn clients_and_servers_agree_with_the_peers_natively_for_every_number_of_threads_and_over_tls() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("ws-peers-native");
    let exes: Vec<(&str, PathBuf)> = ["cli", "srv", "hws", "udp"].iter().map(|n| (*n, build(&dir, n, None))).collect();
    for threads in ["1", "2", "8"] {
        let how = |n: &str| How::Exe(exes.iter().find(|(m, _)| *m == n).unwrap().1.clone(), None, threads);
        check_all(py, &dir, &how, &format!("native, {threads} threads"), threads == "1");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The programs built for `linux-arm64` and `linux-riscv64` meet the same peers under qemu-user, where qemu passes the loopback through (skipped
/// where it is missing, or where the emulated program cannot reach the Python peer).
#[test]
fn the_peers_agree_under_qemu_on_arm64_and_riscv64() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = package(&format!("ws-qemu-{target}"));
        // The emulator must run a program that connects to a closed port of the loopback and be told so (`Net(Refused)`); where the sandbox
        // gives no loopback, or no sockets, the answer is another one and the target is skipped.
        let probe = common::output_within(Command::new(qemu).arg(build(&dir, "connect", Some(target))).env("SIQ_THREADS", "1"));
        if !probe.as_ref().is_ok_and(|o| o.status.success() && common::text(&o.stdout).trim() == "Net(Refused)") {
            eprintln!("skipped: {qemu} gives no loopback to the {target} program here ({:?})", probe.map(|o| common::text(&o.stdout)));
            let _ = std::fs::remove_dir_all(&dir);
            continue;
        }
        let how = |n: &str| How::Exe(build(&dir, n, Some(target)), Some(qemu.to_string()), "1");
        let (c, p) = client_run(py, &dir, &how("cli"), false);
        assert_text(&c, &expected("cli.txt"), &format!("{target}: the client"));
        assert_text(&p, &expected("peer_serve.txt"), &format!("{target}: the server peer"));
        let (s, p) = server_run(py, &dir, &how("srv"), false, None);
        assert_text(&s, &expected("srv.txt"), &format!("{target}: the server"));
        assert_text(&p, &expected("peer_client.txt"), &format!("{target}: the client peer"));
        let (u, p) = udp_run(py, &dir, &how("udp"));
        assert_text(&u, &expected("udp.txt"), &format!("{target}: UDP"));
        assert_text(&p, &expected("peer_udp.txt"), &format!("{target}: the UDP peer"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
