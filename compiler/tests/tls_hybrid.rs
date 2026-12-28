//! The hybrid key exchange group `X25519MLKEM768` of `std.tls` (item 9.445, draft-ietf-tls-ecdhe-mlkem):
//! - the sessions in memory (`slow/tls_hybrid.sq.in`, with the vectors of `slow/tls_hybrid_vectors.sq.in`, joined to a copy of `std/tls.sq`): the wire layout and the secret from the ML-KEM vectors of NIST ACVP and the
//!   X25519 vectors of RFC 7748, every pair of modes, the HelloRetryRequest, every wrong share with its alert;
//! - the client and the server over the loopback interface, natively and on the interpreter (`slow/tls_hybrid_loopback.sq`, the same lines);
//! - the cost (`slow/tls_hybrid_cost.sq.in`): the bytes exactly and the time against a bound;
//! - interop with a peer that has the group: node (OpenSSL 3.5 inside) when it has it, and `openssl s_server` and `s_client` when `SIQ_INTEROP_OPENSSL` names one that has it (3.5 or later). Without such a
//!   peer the interop tests print `skipped: ...` and pass; with one, every scenario must give the group it names.

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// A scratch directory with a copy of `std/` whose `tls.sq` has the files `extra` (under `tests/slow`) appended.
fn std_with(tag: &str, extra: &[&str]) -> (PathBuf, PathBuf) {
    let dir = common::scratch(tag);
    let copy = dir.join("std");
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(manifest().join("std")).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, copy.join(p.file_name().unwrap())).unwrap();
        }
    }
    let mut tls = std::fs::read_to_string(copy.join("tls.sq")).unwrap();
    for f in extra {
        tls.push_str(&std::fs::read_to_string(manifest().join("tests/slow").join(f)).unwrap());
    }
    std::fs::write(copy.join("tls.sq"), tls).unwrap();
    (dir, copy)
}

#[test]
fn the_sessions_in_memory_pass_every_hybrid_test() {
    let (dir, copy) = std_with("tls-hybrid-sessions", &["tls_hybrid_vectors.sq.in", "tls_hybrid.sq.in"]);
    let o = common::siq_in(&dir, &["test", "std.tls", "--std", &copy.to_string_lossy()]);
    assert!(o.status == 0 && o.stdout.contains("29 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

fn expected_loopback() -> String {
    std::fs::read_to_string(manifest().join("tests/slow/tls_hybrid_loopback.out")).unwrap().replace("\r\n", "\n")
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_loopback_connections_agree_natively() {
    let dir = common::scratch("tls-hybrid-loopback-native");
    std::fs::copy(manifest().join("tests/slow/tls_hybrid_loopback.sq"), dir.join("loop.sq")).unwrap();
    let exe = if cfg!(windows) { "loop.exe" } else { "loop" };
    let o = common::siq_in(&dir, &["build", "loop.sq", "-o", exe]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let run = common::run_exe(&dir.join(exe), &[]);
    assert_eq!((run.status.code(), text(&run.stderr)), (Some(0), String::new()));
    assert_eq!(text(&run.stdout), expected_loopback());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_loopback_connections_agree_on_the_interpreter() {
    let dir = common::scratch("tls-hybrid-loopback-interp");
    std::fs::copy(manifest().join("tests/slow/tls_hybrid_loopback.sq"), dir.join("loop.sq")).unwrap();
    let o = common::siq_in(&dir, &["run", "loop.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, expected_loopback());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bytes the hybrid group adds are exact (the ClientHello grows by the 1,216-byte share, its 4-byte header and the 2 bytes of the group in `supported_groups`; the ServerHello by the
/// 1,120-byte share less the 32 bytes of X25519) and the time of a whole handshake (both ends, native) is within a bound of the classical one.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_hybrid_handshake_costs_what_was_measured() {
    let (dir, copy) = std_with("tls-hybrid-cost", &["tls_hybrid_cost.sq.in"]);
    std::fs::write(dir.join("drv.sq"), "use std.tls\nprint(tls.hy_cost())\n").unwrap();
    let exe = if cfg!(windows) { "drv.exe" } else { "drv" };
    let o = common::siq_in(&dir, &["build", "drv.sq", "--std", &copy.to_string_lossy(), "-o", exe]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let run = common::run_exe(&dir.join(exe), &[]);
    let out = text(&run.stdout);
    assert_eq!((run.status.code(), text(&run.stderr)), (Some(0), String::new()), "{out}");
    eprintln!("{out}");
    let num = |line: &str, key: &str| -> i64 {
        let at = line.find(key).unwrap() + key.len();
        line[at..].trim_start().split(' ').next().unwrap().parse().unwrap()
    };
    let lines: Vec<&str> = out.lines().collect();
    let (off, on) = (lines[0], lines[1]);
    assert!(off.contains("complete true") && on.contains("complete true"), "{out}");
    assert_eq!(num(on, "ClientHello flight") - num(off, "ClientHello flight"), 1222, "{out}");
    assert_eq!(num(on, "client to server") - num(off, "client to server"), 1222, "{out}");
    // the ServerHello record: the 1,120-byte share in place of the 32-byte one
    assert_eq!(num(on, "ServerHello record") - num(off, "ServerHello record"), 1088, "{out}");
    // the stated bound: a hybrid handshake takes at most twice the CPU time of a classical one (measured: about 1.1 times) and a client hello under 1.5 KB
    let (t_off, t_on) = (num(off, "best"), num(on, "best"));
    assert!(t_on <= 2 * t_off, "{out}");
    assert!(num(on, "ClientHello flight") < 1500, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- interop

fn works(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null()).output().is_ok_and(|o| o.status.success())
}

/// Node with the group (its OpenSSL is 3.5 or later), `SIQ_INTEROP_NODE` or `node`.
fn node() -> Option<String> {
    let cmd = std::env::var("SIQ_INTEROP_NODE").unwrap_or_else(|_| "node".to_string());
    works(Command::new(&cmd).args(["-e", "require('tls').createSecureContext({ecdhCurve:'X25519MLKEM768'})"])).then_some(cmd)
}

/// The `openssl` that `SIQ_INTEROP_OPENSSL` names, when it lists the group (3.5 or later: 3.0 has no ML-KEM).
fn openssl() -> Option<String> {
    let cmd = std::env::var("SIQ_INTEROP_OPENSSL").ok().filter(|s| !s.is_empty())?;
    let o = Command::new(&cmd).args(["list", "-tls-groups"]).stdin(Stdio::null()).output().ok()?;
    text(&o.stdout).contains("X25519MLKEM768").then_some(cmd)
}

struct Kit {
    dir: PathBuf,
    client: PathBuf,
    server: PathBuf,
}

/// The programs of this side built once: the client and the server of `slow/tls_interop_*.sq` and a certificate with its key.
fn kit(tag: &str) -> Kit {
    let dir = common::scratch(tag);
    for f in ["tls_interop_client.sq", "tls_interop_server.sq", "tls_interop_mkcert.sq"] {
        std::fs::copy(manifest().join("tests/slow").join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(manifest().join("tests/slow/tls_interop_node.js"), dir.join("tls_interop_node.js")).unwrap();
    let ext = if cfg!(windows) { ".exe" } else { "" };
    for (src, out) in [("tls_interop_client.sq", "client"), ("tls_interop_server.sq", "server"), ("tls_interop_mkcert.sq", "mkcert")] {
        let o = common::siq_in(&dir, &["build", src, "-o", &format!("{out}{ext}")]);
        assert_eq!(o.status, 0, "{}", o.stderr);
    }
    let run = common::output_within(Command::new(dir.join(format!("mkcert{ext}"))).current_dir(&dir)).unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(dir.join("key.pem").exists());
    Kit { client: dir.join(format!("client{ext}")), server: dir.join(format!("server{ext}")), dir }
}

/// A child whose standard output is read line by line from a thread, so that a line can be waited for with a limit.
struct Peer {
    child: Child,
    lines: std::sync::mpsc::Receiver<String>,
}

impl Peer {
    fn start(cmd: &mut Command) -> Peer {
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let out = child.stdout.take().unwrap();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
        let err = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(err).lines().map_while(Result::ok) {
                let _ = tx2.send(format!("stderr {l}"));
            }
        });
        Peer { child, lines: rx }
    }

    /// The next line that starts with `prefix`, or the end after 60 seconds.
    fn line(&self, prefix: &str) -> String {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let mut seen = String::new();
        loop {
            let left = end.saturating_duration_since(std::time::Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(l) if l.starts_with(prefix) => return l,
                Ok(l) => {
                    seen.push_str(&l);
                    seen.push('\n');
                }
                Err(_) => panic!("no line starting with `{prefix}`; the peer said:\n{seen}"),
            }
        }
    }

    /// Every line until the child ends (killed after 60 seconds).
    fn rest(mut self) -> String {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            if let Ok(Some(_)) = self.child.try_wait() {
                break;
            }
            if std::time::Instant::now() > end {
                let _ = self.child.kill();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let mut all = String::new();
        while let Ok(l) = self.lines.try_recv() {
            all.push_str(&l);
            all.push('\n');
        }
        all
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Waits until something accepts connections on `port` (a connection that is made and dropped: `s_server` buffers its standard output on a pipe, so its `ACCEPT` line cannot be waited for).
fn wait_port(port: &str) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < end {
        if std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("nothing listens on port {port}");
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn run_ours(exe: &Path, args: &[&str]) -> String {
    let run = common::run_exe(exe, args);
    text(&run.stdout)
}

/// Our client against node's server that offers `groups`: what our client says.
fn ours_to_node(k: &Kit, node: &str, groups: &str, mode: &str) -> String {
    let cert = k.dir.join("cert.pem");
    let key = k.dir.join("key.pem");
    let peer = Peer::start(Command::new(node).current_dir(&k.dir).args(["tls_interop_node.js", "server", &cert.to_string_lossy(), &key.to_string_lossy(), groups, "1"]));
    let port = peer.line("port ").trim_start_matches("port ").to_string();
    let out = run_ours(&k.client, &[&port, &cert.to_string_lossy(), mode]);
    let _ = peer.rest();
    out
}

/// Node's client with `groups` against our server in `mode`: (what our server says, what node says).
fn node_to_ours(k: &Kit, node: &str, groups: &str, mode: &str) -> (String, String) {
    let cert = k.dir.join("cert.pem");
    let key = k.dir.join("key.pem");
    let ours = Peer::start(Command::new(&k.server).args([&*cert.to_string_lossy(), &*key.to_string_lossy(), mode, "1"]));
    let port = ours.line("port ").trim_start_matches("port ").to_string();
    let theirs = common::output_within(Command::new(node).current_dir(&k.dir).args(["tls_interop_node.js", "client", &port, &cert.to_string_lossy(), groups])).unwrap();
    // node names the groups its own way (`X25519`, `prime256v1`): compared in lower case, with the name of the standard
    let mut said = text(&theirs.stdout).to_lowercase().replace("prime256v1", "secp256r1");
    let ours = ours.rest();
    // Some versions of node (22) have no name for a group that is no Diffie-Hellman group (`getEphemeralKeyInfo` gives an empty object) and the program prints
    // `group ?`. The handshake ended and data came over it, so node has the keys of the group our server names; it is one node was allowed to use.
    if said.contains("group ?") && said.contains("data hi") && ours.contains("group X25519MLKEM768 ") && groups.contains("X25519MLKEM768") {
        eprintln!("this node does not name the hybrid group: taken from the server ({groups}, {mode})");
        said = said.replace("group ?", "group x25519mlkem768");
    }
    (ours, said)
}

#[test]
fn interop_with_node() {
    let Some(node) = node() else {
        eprintln!("skipped: no node with X25519MLKEM768 (OpenSSL 3.5 inside; `SIQ_INTEROP_NODE` names another)");
        return;
    };
    if !cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        eprintln!("skipped: no native build on this host");
        return;
    }
    let k = kit("tls-hybrid-node");
    // our client, node's server
    assert!(ours_to_node(&k, &node, "X25519MLKEM768", "prefer").starts_with("group X25519MLKEM768 post_quantum true\ndata hi"), "hybrid only");
    assert!(ours_to_node(&k, &node, "X25519MLKEM768:X25519", "off").starts_with("group x25519 post_quantum false\ndata hi"), "classical client, hybrid server");
    assert!(ours_to_node(&k, &node, "X25519", "prefer").starts_with("group x25519 post_quantum false\ndata hi"), "a server without the group");
    assert!(ours_to_node(&k, &node, "X25519MLKEM768:X25519:secp256r1", "require").starts_with("group X25519MLKEM768 post_quantum true\ndata hi"), "require");
    assert!(ours_to_node(&k, &node, "X25519MLKEM768", "off").starts_with("refused"), "hybrid-only server, classical client");
    assert!(ours_to_node(&k, &node, "X25519", "require").starts_with("refused"), "classical-only server, require client");
    // node's client, our server
    let (s, c) = node_to_ours(&k, &node, "X25519MLKEM768", "prefer");
    assert!(s.contains("group X25519MLKEM768 post_quantum true") && c.contains("group x25519mlkem768") && c.contains("data hi"), "{s}{c}");
    let (s, c) = node_to_ours(&k, &node, "X25519MLKEM768:X25519", "require");
    assert!(s.contains("group X25519MLKEM768 post_quantum true") && c.contains("group x25519mlkem768"), "{s}{c}");
    // a client that lists the hybrid group but sends the share of its first group only (P-256): our server, which has the hybrid group first, asks for the hybrid share (HelloRetryRequest) in prefer
    // and in require mode; a client that does not list the group gets the P-256 share it sent taken
    let (s, c) = node_to_ours(&k, &node, "secp256r1:X25519MLKEM768", "prefer");
    assert!(s.contains("group X25519MLKEM768 post_quantum true") && c.contains("group x25519mlkem768"), "after a HelloRetryRequest, prefer: {s}{c}");
    let (s, c) = node_to_ours(&k, &node, "secp256r1:X25519MLKEM768", "require");
    assert!(s.contains("group X25519MLKEM768 post_quantum true") && c.contains("group x25519mlkem768"), "after a HelloRetryRequest, require: {s}{c}");
    let (s, c) = node_to_ours(&k, &node, "secp256r1:X25519", "prefer");
    assert!(s.contains("group secp256r1 post_quantum false") && c.contains("group secp256r1"), "{s}{c}");
    let (s, c) = node_to_ours(&k, &node, "X25519", "prefer");
    assert!(s.contains("group x25519 post_quantum false") && c.contains("group x25519"), "{s}{c}");
    let (s, _c) = node_to_ours(&k, &node, "X25519", "require");
    assert!(s.contains("refused"), "{s}");
    let _ = std::fs::remove_dir_all(&k.dir);
}

#[test]
fn interop_with_openssl() {
    let Some(openssl) = openssl() else {
        eprintln!("skipped: SIQ_INTEROP_OPENSSL does not name an openssl with X25519MLKEM768 (3.5 or later; 3.0 has no ML-KEM)");
        return;
    };
    if !cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        eprintln!("skipped: no native build on this host");
        return;
    }
    let k = kit("tls-hybrid-openssl");
    let cert = k.dir.join("cert.pem").to_string_lossy().into_owned();
    let key = k.dir.join("key.pem").to_string_lossy().into_owned();
    // our client against `openssl s_server -www`
    for (groups, mode, want) in [("X25519MLKEM768", "prefer", "group X25519MLKEM768"), ("X25519MLKEM768:X25519", "off", "group x25519"), ("X25519", "prefer", "group x25519")] {
        let port = free_port().to_string();
        let server = Peer::start(Command::new(&openssl).args(["s_server", "-accept", &port, "-cert", &cert, "-key", &key, "-tls1_3", "-groups", groups, "-www", "-naccept", "2"]));
        wait_port(&port);
        let out = run_ours(&k.client, &[&port, &cert, mode]);
        assert!(out.starts_with(want), "s_server -groups {groups}, our mode {mode}: {out}");
        let _ = server.rest();
    }
    // `openssl s_client` against our server
    for (groups, mode, want) in [("X25519MLKEM768", "prefer", "X25519MLKEM768"), ("secp256r1:X25519MLKEM768", "require", "X25519MLKEM768"), ("X25519", "prefer", "x25519")] {
        let ours = Peer::start(Command::new(&k.server).args([&cert, &key, mode, "1"]));
        let port = ours.line("port ").trim_start_matches("port ").to_string();
        let mut c = Command::new(&openssl);
        c.args(["s_client", "-connect", &format!("127.0.0.1:{port}"), "-tls1_3", "-groups", groups, "-CAfile", &cert, "-verify_return_error", "-brief", "-servername", "localhost"]);
        let theirs = common::output_within_input(&mut c, Some(b"hello\n")).unwrap();
        let said = format!("{}{}", text(&theirs.stdout), text(&theirs.stderr));
        // 3.5 says `Negotiated TLS1.3 group: X25519MLKEM768` for a hybrid group and `Peer Temp Key: X25519, 253 bits` for a classical one
        let low = said.to_lowercase();
        let w = want.to_lowercase();
        assert!(low.contains(&format!("negotiated tls1.3 group: {w}")) || low.contains(&format!("peer temp key: {w}")), "s_client -groups {groups}, our mode {mode}: {said}");
        assert!(ours.rest().contains(&format!("group {want}")), "our server for s_client -groups {groups}");
    }
    let _ = std::fs::remove_dir_all(&k.dir);
}
