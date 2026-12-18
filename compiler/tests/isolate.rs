//! 9.347: a server that survives a bad request, `http.Server.isolate()`. `compiler/tests/isolate/*.sq` are the programs: each runs a server and its clients on the
//! loopback (real sockets) on the interpreter, and `expected/NAME.txt` is what it prints. The rows: a handler that traps gets a 500 with a fixed body and the
//! request number, the connection and the next request go on, a request in flight finishes (i01); a trap after `x.start` closes the connection and the client sees
//! a body that is not whole (i02); 300 connections at once with every third handler trapping (i03); the leak budget ends the server with status 101 (i04);
//! `serve_upgrade`: a handler and a `takeover` that trap (i05); the same over HTTP/2 (i07); the log has one line for each trap. The server in a process of its own
//! (i08) gets a flood of connections from threads of this test. `tests/i06_isolate_sim.sq` runs under `siq test` and under `--sim` with 100 seeds. A native build
//! of a program that calls `isolate` is refused with `E0526`; one that does not is not touched.

mod common;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn dir() -> PathBuf {
    common::root().join("compiler/tests/isolate")
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// The program `name` run on the interpreter in a scratch directory: its output.
fn run(name: &str, args: &[&str]) -> common::Out {
    let scratch = common::scratch("isolate");
    std::fs::copy(dir().join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
    let file = format!("{name}.sq");
    let mut all = vec!["run", file.as_str()];
    all.extend_from_slice(args);
    common::siq_in(&scratch, &all)
}

fn expected(name: &str) -> String {
    lf(&std::fs::read_to_string(dir().join(format!("expected/{name}.txt"))).unwrap())
}

/// The lines of the log (standard error) that are a contained trap, in order of their number.
fn log_lines(stderr: &str) -> Vec<String> {
    stderr.lines().filter(|l| l.starts_with("http: request ")).map(|l| l.to_string()).collect()
}

fn row(name: &str, traps: usize) {
    row_of(name, traps, true)
}

/// `numbered`: the lines count from 1 in order (one server); the HTTP/2 row has two servers, each with its own count.
fn row_of(name: &str, traps: usize, numbered: bool) {
    let o = run(name, &[]);
    assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
    assert_eq!(lf(&o.stdout), expected(name), "{name}\n{}", o.stderr);
    let log = log_lines(&o.stderr);
    assert_eq!(log.len(), traps, "{name}: one log line for each contained trap:\n{}", o.stderr);
    for (i, l) in log.iter().enumerate() {
        assert!(!numbered || l.ends_with(&format!("contained trap {}", i + 1)) || traps > 20, "{name}: {l}");
        assert!(l.contains("index") && l.contains("out of bounds") && l.contains("(in boom)"), "{name}: the log line names the trap: {l}");
    }
}

#[test]
fn a_handler_that_traps_is_a_500_and_the_connection_goes_on() {
    row("i01_plain", 2);
}

#[test]
fn a_trap_after_the_head_cuts_the_body_short() {
    row("i02_stream", 6);
}

#[test]
fn three_hundred_connections_every_third_handler_traps() {
    if common::left_out_here(&dir().join("i03_flood.sq")) {
        return;
    }
    row("i03_flood", 100);
}

#[test]
fn a_handler_and_a_takeover_that_trap_under_serve_upgrade() {
    row("i05_upgrade", 2);
}

#[test]
fn the_same_over_http2() {
    row_of("i07_h2", 3, false);
}

/// The budget of 5 contained traps: the sixth request is not served, the server ends with the trap of its own (status 101, one `error:` report), and the log
/// has one line for each of the five.
#[test]
fn the_leak_budget_ends_the_server_with_status_101() {
    let o = run("i04_budget", &[]);
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
    assert_eq!(lf(&o.stdout), expected("i04_budget"), "{}", o.stderr);
    assert_eq!(log_lines(&o.stderr).len(), 5, "{}", o.stderr);
    assert_eq!(o.stderr.matches("error: ").count(), 1, "{}", o.stderr);
    assert!(o.stderr.contains("5 contained traps used up the budget of 5"), "{}", o.stderr);
}

/// What the server sends for one request on a connection of its own (it says `Connection: close`).
fn get(port: u16, path: &str) -> std::io::Result<String> {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(60)))?;
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes())?;
    let mut all = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => all.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(String::from_utf8_lossy(&all).into_owned())
}

/// A server in a process of its own and 200 clients from this process at once (threads), each asking four times on one kept connection, one request in five
/// trapping, one in five slow: every answer is the right 200 or the fixed 500 with a request number, a request after a trap on the same connection is
/// answered, no client is left without an answer, the server's own count and log say how many trapped, and it ends by itself with status 0.
#[test]
fn a_flood_of_real_connections_with_traps_among_them() {
    if common::left_out_here(&dir().join("i08_server_process.sq")) {
        return;
    }
    let scratch = common::scratch("isolate-proc");
    std::fs::copy(dir().join("i08_server_process.sq"), scratch.join("i08_server_process.sq")).unwrap();
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut c = Command::new(common::siq());
    c.current_dir(&scratch).args(["run", "i08_server_process.sq", "--", &port.to_string()]);
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let start = std::time::Instant::now();
    loop {
        match get(port, "/up") {
            Ok(b) if b.starts_with("HTTP/1.1 200") => break,
            _ if start.elapsed().as_secs() < 90 => std::thread::sleep(std::time::Duration::from_millis(100)),
            other => {
                let _ = child.kill();
                panic!("the server never answered: {other:?}");
            }
        }
    }
    let clients: Vec<_> = (0..200)
        .map(|i| {
            std::thread::spawn(move || {
                let mut bad = Vec::new();
                let mut trapped = 0;
                let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.set_read_timeout(Some(std::time::Duration::from_secs(60))).unwrap();
                for k in 0..4 {
                    let n = i * 4 + k;
                    let (path, boom) = if n % 5 == 0 {
                        (format!("/boom/{n}"), true)
                    } else if n % 5 == 1 {
                        (format!("/slow/{n}"), false)
                    } else {
                        (format!("/p/{n}"), false)
                    };
                    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
                    // One answer, up to its Content-Length.
                    let mut got = Vec::new();
                    let mut chunk = [0u8; 4096];
                    let text = loop {
                        let n = s.read(&mut chunk).unwrap_or(0);
                        if n == 0 {
                            break String::from_utf8_lossy(&got).into_owned();
                        }
                        got.extend_from_slice(&chunk[..n]);
                        let t = String::from_utf8_lossy(&got).into_owned();
                        if let Some(h) = t.find("\r\n\r\n") {
                            let len = t[..h].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                            if got.len() >= h + 4 + len {
                                break t;
                            }
                        }
                    };
                    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                    if boom {
                        trapped += 1;
                        if !(text.starts_with("HTTP/1.1 500") && body.starts_with("internal server error (request ") && !body.contains("index")) {
                            bad.push(format!("{path}: {text}"));
                        }
                    } else {
                        let want = if path.starts_with("/slow") { format!("slow {path}") } else { format!("path {path}") };
                        if !(text.starts_with("HTTP/1.1 200") && body == want) {
                            bad.push(format!("{path}: {text}"));
                        }
                    }
                }
                (bad, trapped)
            })
        })
        .collect();
    let mut bad = Vec::new();
    let mut trapped = 0;
    for c in clients {
        let (b, t) = c.join().unwrap();
        bad.extend(b);
        trapped += t;
    }
    assert!(bad.is_empty(), "{} wrong answers, the first: {:?}", bad.len(), bad.first());
    assert_eq!(trapped, 160, "one request in five of 800");
    let quit = get(port, "/quit").unwrap();
    assert!(quit.contains("bye"), "{quit}");
    let mut status = None;
    for _ in 0..300 {
        if let Some(s) = child.try_wait().unwrap() {
            status = Some(s.code());
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let (mut out, mut err) = (String::new(), String::new());
    let _ = child.stdout.take().unwrap().read_to_string(&mut out);
    let _ = child.stderr.take().unwrap().read_to_string(&mut err);
    assert_eq!(status, Some(Some(0)), "the server ends by itself: {out}{err}");
    assert_eq!(lf(&out).trim(), "traps 160", "{err}");
    assert_eq!(log_lines(&err).len(), 160, "one log line for each trap");
}

fn sim_run(args: &[&str]) -> common::Out {
    let scratch = common::scratch("isolate-sim");
    std::fs::copy(dir().join("tests/i06_isolate_sim.sq"), scratch.join("i06_isolate_sim.sq")).unwrap();
    let mut all = vec!["test", "i06_isolate_sim.sq"];
    all.extend_from_slice(args);
    common::siq_in(&scratch, &all)
}

/// `siq test`, and `--sim` with 100 seeds that reorder the tasks and cut or duplicate what a connection carries: what is asserted holds for every seed, and the
/// same seeds give the same traces twice.
#[test]
fn the_isolated_server_under_the_simulation() {
    let plain = sim_run(&[]);
    assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
    assert!(plain.stdout.contains("3 passed, 0 failed"), "{}", plain.stdout);
    let hashes = |o: &common::Out| -> Vec<String> { o.stdout.lines().filter_map(|l| l.split("trace ").nth(1)).map(|h| h.trim_end_matches(')').to_string()).collect() };
    let first = sim_run(&["--sim", "--verify"]);
    assert_eq!(first.status, 0, "{}{}", first.stdout, first.stderr);
    assert!(first.stdout.contains("100 seeds") && first.stdout.contains("3 passed, 0 failed"), "{}", first.stdout);
    let second = sim_run(&["--sim", "--verify"]);
    assert_eq!(hashes(&first).len(), 3, "{}", first.stdout);
    assert_eq!(hashes(&first), hashes(&second), "the same seeds, the same traces");
}

/// A program that calls `isolate` is refused by every build with `E0526` (a native trap ends the process until 9.350) and checked by `siq check`; a server
/// that does not call it builds natively as before.
#[test]
fn a_native_build_refuses_isolate_and_builds_a_plain_server() {
    let scratch = common::scratch("isolate-native");
    std::fs::copy(dir().join("i01_plain.sq"), scratch.join("i01.sq")).unwrap();
    std::fs::write(
        scratch.join("plain.sq"),
        "use std.http\nfn main()!net!async{\n    let srv=http.listen(\"127.0.0.1\",0).unwrap()\n    let _e=srv.with_timeout(1).serve(|req|http.reply(200,\"x {req.path}\"))\n}\n",
    )
    .unwrap();
    let ok = common::siq_in(&scratch, &["check", "i01.sq"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    for target in ["windows", "linux", "freestanding", "wasm"] {
        let o = common::siq_in(&scratch, &["build", "i01.sq", "--target", target, "-o", "i01.out"]);
        assert_eq!(o.status, 1, "{target}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("error[E0526]") && o.stderr.contains("`http.Server.isolate`") && o.stderr.contains("siq explain E0526"), "{target}: {}", o.stderr);
    }
    for target in ["windows", "linux"] {
        let o = common::siq_in(&scratch, &["build", "plain.sq", "--target", target, "-o", "plain.out"]);
        assert_eq!(o.status, 0, "{target}: a server that does not isolate builds: {}{}", o.stdout, o.stderr);
    }
}

/// The probe of 9.341 (the 21st) with `isolate()` over `net.fake`: the client sees the 500 and the next request is served.
#[test]
fn the_fake_network_row_of_the_handler_probe() {
    row("i10_fake_server", 1);
}

/// The default budget: a thousand requests that trap are each answered with the 500, then the server ends with status 101 and one report; the log has a
/// line for each of the thousand.
#[test]
fn the_default_budget_is_a_thousand_contained_traps() {
    let o = run("i09_default_budget", &[]);
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr.lines().take(5).collect::<Vec<_>>().join("\n"));
    assert_eq!(lf(&o.stdout).trim(), "answered 1000");
    assert_eq!(log_lines(&o.stderr).len(), 1000);
    assert_eq!(o.stderr.matches("error: ").count(), 1);
    assert!(o.stderr.contains("1000 contained traps used up the budget of 1000"));
}
