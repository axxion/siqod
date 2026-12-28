//! 9.271, graceful shutdown (RFC 9113 6.8, RFC 6455 7.4.1): `http.Server.shutdown` against a raw peer that is not ours (`tests/httpsrv/tools/raw_shutdown.py`, Python 3 over
//! sockets) and over the network for tests. The server (`tests/httpsrv/src/shutdown.sq`) serves HTTP/1.1, h2c and WebSockets; the peer prints how each connection ended
//! (`tests/httpsrv/expected/shutdown.txt`): the idle ones at once, a request in flight finished, a request sent between the two GOAWAY frames answered, a close frame 1001 on a
//! WebSocket (and the one that does not answer cut when the grace is over). The same lines on the interpreter and natively (1 and 8 threads). `tests/shutdown/*.sq` are the
//! programs of the other rows (the connections that wait are woken, not polled; a signal ends the program with status 0).

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/httpsrv"), &dir);
    std::fs::copy(common::root().join("compiler/tests/h2/tools/golden_codec.py"), dir.join("tools").join("golden_codec.py")).unwrap();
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

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)"]).output().is_ok_and(|o| o.status.success()))
}

fn build(dir: &Path, name: &str) -> PathBuf {
    let exe = dir.join(format!("{name}{}", if cfg!(windows) { ".exe" } else { "" }));
    let args = ["build".to_string(), format!("src/{name}.sq"), "-o".into(), exe.to_string_lossy().into_owned(), "--check-leaks".into()];
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let o = common::siq_in(dir, &a);
    assert_eq!(o.status, 0, "{name}: {}", o.stderr);
    exe
}

/// The server and the peer once: what the peer printed, then `--`, then what the server printed. The server must end by itself with status 0 and print nothing on standard error.
fn run_once(py: &str, dir: &Path, exe: Option<(&Path, &str)>) -> String {
    let portfile = dir.join("port.txt");
    let _ = std::fs::remove_file(&portfile);
    let mut cmd = match exe {
        None => {
            let mut c = Command::new(common::siq());
            c.args(["run", "src/shutdown.sq", "--"]);
            c
        }
        Some((exe, threads)) => {
            let mut c = Command::new(exe);
            c.env("SIQ_THREADS", threads);
            c
        }
    };
    let mut server = cmd.arg(&portfile).current_dir(dir).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(120);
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
    let mut peer = Command::new(py);
    peer.arg(dir.join("tools").join("raw_shutdown.py")).arg(&port);
    let o = common::output_within(&mut peer).unwrap();
    if !o.status.success() {
        let _ = server.kill();
        panic!("raw_shutdown.py: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
    }
    let end = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(s) = server.try_wait().unwrap() {
            break s;
        }
        if Instant::now() > end {
            let _ = server.kill();
            panic!("the server did not end by itself after the shutdown");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut out = String::new();
    server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let mut err = String::new();
    server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    assert_eq!((status.code(), err.as_str()), (Some(0), ""), "the server: {out}");
    format!("{}--\n{}", common::text(&o.stdout), common::text(out.as_bytes()))
}

#[test]
fn a_shutdown_tells_every_kind_of_connection_and_ends_what_is_left() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let want = lf(&std::fs::read_to_string(common::root().join("compiler/tests/httpsrv/expected/shutdown.txt")).unwrap());
    let dir = package("shutdown-raw");
    let got = lf(&run_once(py, &dir, None));
    assert_eq!(got, want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "shutdown");
        for threads in ["1", "8"] {
            let got = lf(&run_once(py, &dir, Some((&exe, threads))));
            assert_eq!(got, want, "native, {threads} threads");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn sim_run(args: &[&str]) -> common::Out {
    let dir = common::scratch("shutdown-sim");
    std::fs::copy(common::root().join("compiler/tests/shutdown/sim_shutdown.sq"), dir.join("sim_shutdown.sq")).unwrap();
    let mut all = vec!["test", "sim_shutdown.sq"];
    all.extend_from_slice(args);
    common::siq_in(&dir, &all)
}

/// `siq test`, and `--sim` with 100 seeds that reorder the tasks and cut, delay or duplicate what a connection carries: what is asserted holds for every seed
/// (the idle connections end in less than a quarter of a second of virtual time, a request in flight is answered whole, a WebSocket is told 1001 or the link
/// lost the frame, nothing is left), and the same seeds give the same traces in a second interpreter.
#[test]
fn the_shutdown_under_the_simulation() {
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

const CHAIN: &str = "answer 200 hello /x\necho hi\nstopping on Interrupt\nwebsocket saw close 1001\nafter: true\nshutdown took under 250 ms: true\nbye 0\n";

fn chain_source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/shutdown/chain.sq")).unwrap().replace("\r\n", "\n")
}

/// 9.271 (d) on the interpreter, with the fake signal: the signal calls `shutdown`, the connections are told, `main` returns with status 0.
#[test]
fn a_fake_signal_shuts_the_server_down_on_the_interpreter() {
    let dir = common::scratch("shutdown-chain");
    std::fs::write(dir.join("chain.sq"), chain_source()).unwrap();
    let o = common::siq_in(&dir, &["run", "chain.sq", "--", "fake"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, CHAIN, ""));
}

const H2WS: &str = "client: close 1001\nserver: peer's close 1001\nshutdown under 400 ms: true\n";

fn h2ws_source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/shutdown/h2ws.sq")).unwrap().replace("\r\n", "\n")
}

/// 9.271 (b) over HTTP/2: a WebSocket on a stream (RFC 8441) is told 1001 too, and the shutdown does not use up its grace.
#[test]
fn a_websocket_on_an_http2_stream_is_told_to_close() {
    let dir = common::scratch("shutdown-h2ws");
    std::fs::write(dir.join("h2ws.sq"), h2ws_source()).unwrap();
    let o = common::siq_in(&dir, &["run", "h2ws.sq"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, H2WS, ""));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
mod native {
    use super::*;

    /// The chain with the real signal of the system (Ctrl+C on Windows, SIGINT elsewhere) and with the fake one: the same lines, status 0, on 1 and on 8 threads.
    #[test]
    fn a_signal_shuts_the_server_down_natively_and_the_status_is_zero() {
        let exe = common::build_exe("t", &chain_source(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        for threads in ["1", "8"] {
            for args in [&[][..], &["fake"][..]] {
                let mut cmd = Command::new(&exe);
                cmd.args(args).env("SIQ_THREADS", threads);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let o = common::output_within(&mut cmd).unwrap();
                let got = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
                assert_eq!((o.status.code(), got.as_str(), String::from_utf8_lossy(&o.stderr).as_ref()), (Some(0), CHAIN, ""), "{threads} threads, {args:?}");
            }
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn a_websocket_on_an_http2_stream_is_told_to_close_natively() {
        let exe = common::build_exe("t", &h2ws_source(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        for threads in ["1", "8"] {
            let o = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            let got = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
            assert_eq!((o.status.code(), got.as_str(), String::from_utf8_lossy(&o.stderr).as_ref()), (Some(0), H2WS, ""), "{threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The rule for a kept-alive connection (`siq topic httpserver`), on the network for tests.
#[test]
fn a_request_that_arrived_before_the_shutdown_was_told_is_answered_with_close() {
    let dir = common::scratch("shutdown-kept");
    std::fs::copy(common::root().join("compiler/tests/httpsrv/fake/kept.sq"), dir.join("kept.sq")).unwrap();
    let o = common::siq_in(&dir, &["test", "kept.sq"]);
    assert!(o.status == 0 && o.stdout.contains("1 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
}
