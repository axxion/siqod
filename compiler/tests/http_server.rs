//! `std.http` as a server (6.6g): the peer's address, the limits, the drain and the streams of bodies, against raw peers that are not ours (`tests/httpsrv/tools`,
//! Python 3 over sockets; the HTTP/2 ones use the frame writer of `tests/h2/tools/peer.py`). A server program of `tests/httpsrv/src` writes its port to a file and
//! serves until a request for `/quit`; the peer prints what it saw, and `tests/httpsrv/expected` is the record of it. The same lines on the interpreter and
//! natively (1, 2 and 8 threads). Tests that need a peer are skipped (with a line on standard error) where there is no Python 3.

mod common;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/httpsrv"), &dir);
    for f in ["golden_codec.py"] {
        std::fs::copy(common::root().join("compiler/tests/h2/tools").join(f), dir.join("tools").join(f)).unwrap();
    }
    copy(&common::root().join("compiler/tests/h2/certs"), &dir.join("certs"));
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
    lf(&std::fs::read_to_string(common::root().join("compiler/tests/httpsrv/expected").join(name)).unwrap())
}

fn assert_text(got: &str, want: &str, what: &str) {
    let got = lf(got);
    if got != want {
        let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
        let first = g.iter().zip(w.iter()).position(|(a, b)| a != b).unwrap_or(g.len().min(w.len()));
        panic!("{what}: differs from the recorded lines, first at line {}:\n got: {}\nwant: {}\nall:\n{got}", first + 1, g.get(first).unwrap_or(&"(none)"), w.get(first).unwrap_or(&"(none)"));
    }
}

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)"]).output().is_ok_and(|o| o.status.success()))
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

/// How a program of `tests/httpsrv/src` runs.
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

/// Builds `name` as a native executable (`--check-leaks`: a leak is a failure).
fn build(dir: &Path, name: &str) -> PathBuf {
    let exe = dir.join(format!("{name}{}", if cfg!(windows) { ".exe" } else { "" }));
    let args = ["build".to_string(), format!("src/{name}.sq"), "-o".into(), exe.to_string_lossy().into_owned(), "--check-leaks".into()];
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let o = common::siq_in(dir, &a);
    assert_eq!(o.status, 0, "{name}: {}", o.stderr);
    exe
}

fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The server program `prog` against the raw peer `script` (with these extra arguments after the port): what the peer printed. The server must end with status 0,
/// nothing on either stream.
fn raw_run(py: &str, dir: &Path, how: &How, prog: &str, script: &str, extra: &[&str]) -> String {
    raw_run_peak(py, dir, how, prog, script, extra).0
}

/// `raw_run`, and the most memory the server used while the peer ran, in KiB.
fn raw_run_peak(py: &str, dir: &Path, how: &How, prog: &str, script: &str, extra: &[&str]) -> (String, u64) {
    let portfile = dir.join("port.txt");
    let _ = std::fs::remove_file(&portfile);
    // The peers of `raw_tls.py` talk TLS: the server is given the certificate and key of `tests/h2/certs`.
    let mut sargs = vec![path(&portfile)];
    if script == "raw_tls.py" {
        sargs.extend([path(&dir.join("certs").join("chain.pem")), path(&dir.join("certs").join("key.pem"))]);
    }
    let mut server = how.command(dir, prog, &sargs).spawn().unwrap();
    let pid = server.id();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let peak = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let sampler = {
        let (stop, peak) = (stop.clone(), peak.clone());
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                peak.fetch_max(common::memory_kb(pid), std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(20));
            }
        })
    };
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
    let mut cmd = Command::new(py);
    cmd.arg(dir.join("tools").join(script)).arg(&port).args(extra);
    let o = common::output_within(&mut cmd).unwrap();
    if !o.status.success() {
        let _ = server.kill();
        panic!("{script}: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
    }
    let mut out = String::new();
    server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let mut err = String::new();
    server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let status = wait_for(&mut server, 120, "the server");
    assert_eq!((status.code(), err.as_str(), common::text(out.as_bytes())), (Some(0), "", String::new()), "the server");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = sampler.join();
    (common::text(&o.stdout), peak.load(std::sync::atomic::Ordering::Relaxed))
}

/// A node whose `http2` has a client (a feature probe, not a version).
fn node() -> Option<&'static str> {
    ["node"].into_iter().find(|c| Command::new(c).args(["-e", "const h=require('http2'); process.exit(typeof h.connect==='function'?0:1)"]).output().is_ok_and(|o| o.status.success()))
}

/// One server program and one peer, on the interpreter and natively with 1, 2 and 8 threads: the peer prints the lines of `expected/NAME`.
fn check(prog: &str, script: &str, extra: &[&str], want: &str) {
    let tool = if script.ends_with(".mjs") { node() } else { python() };
    let Some(py) = tool else {
        eprintln!("skipped: no {}", if script.ends_with(".mjs") { "node with http2" } else { "Python 3" });
        return;
    };
    let want = expected(want);
    let dir = package(&format!("httpsrv-{prog}-{}", script.trim_end_matches(".py")));
    assert_text(&raw_run(py, &dir, &How::Interpreter, prog, script, extra), &want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, prog);
        for threads in ["1", "2", "8"] {
            assert_text(&raw_run(py, &dir, &How::Exe(exe.clone(), threads), prog, script, extra), &want, &format!("native, {threads} threads"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// F-03: `Request.remote_addr` is the peer of the socket, on HTTP/1.1 (kept connection) and HTTP/2, and no peer can send one.
#[test]
fn a_request_knows_the_address_it_came_from() {
    check("srv", "raw_who.py", &[], "who.txt");
}

/// F-04, HTTP/1.1: the limits of a head, a body and a connection, the time for a head and the idle time (slow-loris), the requests a connection carries, pipelining and the edges of chunked bodies.
#[test]
fn the_limits_of_the_server_hold() {
    check("limits", "raw_limits.py", &[], "limits.txt");
}

/// F-04, HTTP/2: the requests a connection carries (GOAWAY), a body and a header list past the limits, the idle time, the limit of connections.
#[test]
fn the_limits_of_the_server_hold_over_http2() {
    check("limits", "raw_h2limits.py", &[], "h2limits.txt");
}

/// F-05: streaming bodies in both directions, over HTTP/1.1 (content-length, chunked, trailers, `100 Continue`, HEAD, HTTP/1.0, pipelining) and HTTP/2 (windows, trailers, resets).
#[test]
fn bodies_stream_in_both_directions() {
    check("stream", "raw_stream.py", &[], "stream.txt");
}

/// F-05: node's HTTP/2 client against the streaming server (its own framing and flow control): bodies in and out, trailers, an answer that starts early, a reset.
#[test]
fn node_streams_bodies_over_http2() {
    check("stream", "node_stream.mjs", &[], "node_stream.txt");
}

/// F-05 over TLS: bodies in and out of an `https` server, a kept connection that waits (the reads of the server go in slices) and goes on.
#[test]
fn bodies_stream_over_tls() {
    check("stream", "raw_tls.py", &[], "tls.txt");
}

/// S1: a request whose framing is ambiguous or malformed (Transfer-Encoding with Content-Length, two lengths, an unknown coding, obs-fold, a bare LF or CR, a space before the colon,
/// a bad request line or version) gets one 400 and the connection ends, and the server goes on; the HTTP/2 equivalents are refused.
#[test]
fn a_request_with_ambiguous_framing_is_refused() {
    check("limits", "raw_smuggle.py", &[], "smuggle.txt");
}

/// 9.663 (F-017 of the third review): the trailers of a chunked request are limited to 100 lines and 64 KiB together by one function, whichever way the body is read: whole in memory (`serve`, `/echo` of
/// `limits.sq`: 431) and in pieces (`serve_stream`, `/sink` of `stream.sq`: the handler's read fails), and on HTTP/2 the header block of the trailers (`max_list`, with CONTINUATION frames). 99 lines of 600
/// bytes are 60,281 bytes and pass, of 700 bytes are 70,181 and do not. The client's side (a response) is cases 13 and 14 of `raw_badserver.py`.
#[test]
fn the_trailers_of_a_chunked_request_are_limited_on_every_path() {
    check("limits", "raw_trailers.py", &["/echo", "/hello"], "trailers_serve.txt");
    check("stream", "raw_trailers.py", &["/sink", "/whole", "h2"], "trailers_stream.txt");
}

/// 9.268(c), (d): the client of `std.http` against a raw server of `tools/raw_badserver.py`: a head with a bare LF or CR, a control character in a value, a name that is not a token,
/// 101 trailer lines and a chunk extension of 1,100 bytes are each an error and the connection is not used again; what is allowed (a tab, 100 trailer lines, 1,000 bytes of extension)
/// and the bare LF of a `with_lenient_lines(true)` client are answered. The client's lines, then the server's.
#[test]
fn the_client_refuses_a_head_that_is_not_strict() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let want = expected("smuggle_client.txt");
    let dir = package("httpsrv-smuggle-client");
    let run = |how: &How, what: &str| {
        let portfile = dir.join("port.txt");
        let _ = std::fs::remove_file(&portfile);
        let mut server = Command::new(py).arg(dir.join("tools").join("raw_badserver.py")).arg(&portfile).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        let port = loop {
            if let Ok(t) = std::fs::read_to_string(&portfile) {
                if !t.is_empty() {
                    break t;
                }
            }
            assert!(Instant::now() < end && server.try_wait().unwrap().is_none(), "{what}: the bad server wrote no port");
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut cmd = how.command(&dir, "smuggle_client", &[port]);
        let o = common::output_within(&mut cmd).unwrap();
        if !o.status.success() {
            let _ = server.kill();
            panic!("{what}: {}{}", String::from_utf8_lossy(&o.stderr), common::text(&o.stdout));
        }
        let mut theirs = String::new();
        server.stdout.take().unwrap().read_to_string(&mut theirs).unwrap();
        wait_for(&mut server, 30, "the bad server");
        assert_eq!(String::from_utf8_lossy(&o.stderr), "", "{what}: standard error");
        format!("{}--\n{}", common::text(&o.stdout), common::text(theirs.as_bytes()))
    };
    assert_text(&run(&How::Interpreter, "interpreter"), &want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "smuggle_client");
        for threads in ["1", "8"] {
            assert_text(&run(&How::Exe(exe.clone(), threads), &format!("native, {threads} threads")), &want, &format!("native, {threads} threads"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// S2: a body of 100 MB, with a length and chunked, is answered 413 by a server with the default limits, and its memory stays small.
#[test]
fn a_body_past_the_default_limit_is_refused_without_buffering() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("httpsrv-bodylimit");
    let want = expected("bodylimit.txt");
    let (out, _) = raw_run_peak(py, &dir, &How::Interpreter, "srv", "raw_bodylimit.py", &["20"]);
    assert_text(&out, &want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "srv");
        for threads in ["1", "8"] {
            let (out, peak) = raw_run_peak(py, &dir, &How::Exe(exe.clone(), threads), "srv", "raw_bodylimit.py", &["100"]);
            assert_text(&out, &want, &format!("native, {threads} threads"));
            assert!(peak == 0 || peak < 32 * 1024, "native, {threads} threads: the server used {peak} KiB for a body of 100 MB");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// F-04: `Server.shutdown`: idle connections end at once, requests in flight are answered with `Connection: close` or finish before GOAWAY, a stalled one is cut after the grace, nothing new is accepted.
#[test]
fn a_draining_server_finishes_what_it_started() {
    check("limits", "raw_drain.py", &[], "drain.txt");
}

/// Flow control: a body nobody reads stops at the window of its stream while the others go on, reset streams and padding give their windows back, a body a byte at a time costs what it holds, what
/// `serve` reads whole is let in as far as two of the largest fit, answers nobody reads stop the handlers; and the trailers of a request, on both protocols and both ways to serve. The peak memory of
/// the native server is that of the bounds (about 2 MiB of crumbs, 19 MiB of bodies, 16 MiB of answers and their copies), where the peers asked it to hold 335 MiB and 96 MiB.
#[test]
fn a_peer_that_never_reads_or_never_ends_holds_little_memory() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("httpsrv-flow");
    let want = expected("flow.txt");
    let small: String = want.lines().filter(|l| !l.starts_with("bodies ") && !l.starts_with("answers ") && !l.starts_with("  one ended") && !l.starts_with("  a small one") && !l.starts_with("  the slow one") && !l.starts_with("  read at last")).map(|l| format!("{l}\n")).collect();
    let (out, _) = raw_run_peak(py, &dir, &How::Interpreter, "flow", "raw_flow.py", &["0"]);
    assert_text(&out, &small, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "flow");
        for threads in ["1", "2", "8"] {
            let (out, peak) = raw_run_peak(py, &dir, &How::Exe(exe.clone(), threads), "flow", "raw_flow.py", &["1"]);
            assert_text(&out, &want, &format!("native, {threads} threads"));
            eprintln!("native, {threads} threads: peak memory {peak} KiB");
            assert!(peak == 0 || peak < 96 * 1024, "native, {threads} threads: the server used {peak} KiB");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Server.with_queue`: a connection waits for a place in the order of the line, 503 when the line is full or its time is over, a shutdown empties the line.
#[test]
fn a_full_server_has_a_line_with_an_end() {
    check("queue", "raw_queue.py", &[], "queue.txt");
}

/// A time limit that ends just as a place is handed on, many times over, on eight threads: every client has an answer or a 503, and at the end both places are free.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_place_and_a_time_limit_that_meet_lose_nothing() {
    let dir = package("httpsrv-handoff");
    let exe = build(&dir, "handoff");
    for threads in ["2", "8"] {
        let o = common::output_within(&mut How::Exe(exe.clone(), threads).command(&dir, "handoff", &[])).unwrap();
        assert_eq!((o.status.code(), common::text(&o.stdout).trim()), (Some(0), "all answered, 0 open, 0 wait, then 200 200"), "{threads} threads: {}", String::from_utf8_lossy(&o.stderr));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same line under `siq test` and `--sim`, 100 seeds: never more handlers than places, no place is lost, nobody waits past a shutdown. (Not with `--sim-race`: a plain `serve` with `get_within` over `net.fake` stops there with "unbox of an empty word" for some seeds, with or without a line. Overlapping threads are
/// `a_full_server_has_a_line_with_an_end`, natively with 2 and 8.)
#[test]
fn the_line_holds_under_the_simulation() {
    let dir = package("httpsrv-line-sim");
    for how in [&[][..], &["--sim"][..]] {
        let mut args = vec!["test", "tests/overload_sim.sq"];
        args.extend_from_slice(how);
        let o = common::siq_in(&dir, &args);
        assert!(o.status == 0 && o.stdout.contains("3 passed, 0 failed"), "{how:?}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fuzz blocks find nothing (a few seconds each; `siq fuzz` for longer), on the interpreter and natively: what a client may send a server with limits.
#[test]
fn the_server_survives_fuzzing() {
    let dir = package("httpsrv-fuzz");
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

/// The lines `raw_big.py` prints for `mb` MiB.
fn big_expected(mb: u64) -> String {
    let n = mb << 20;
    let last = ((n - 1) * 7) % 251;
    let sink = format!("n={n} first=0 last={last} chunks>1=true biggest<=65536=true expect100=false");
    format!("upload with a length: {sink}\nupload chunked: {sink}\ndownload sized: {n} of {n} bytes, 0 pieces started wrong\ndownload chunked: {n} of {n} bytes, 0 chunks started wrong\nh2 upload: {sink}\nh2 download: {n} of {n} bytes, start right True\nseconds few\n")
}

/// F-05: bodies far bigger than the memory the server may use pass through a handler: 200 MiB in and 200 MiB out over HTTP/1.1 (sized and chunked) and HTTP/2, and the peak
/// memory of the server stays under 48 MiB (a handler that kept the body would need 200). The interpreter runs 8 MiB (its own memory is not the server's to measure).
#[test]
fn a_body_of_200_mb_passes_through_a_small_server() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let dir = package("httpsrv-big");
    let (out, _) = raw_run_peak(py, &dir, &How::Interpreter, "stream", "raw_big.py", &["8"]);
    assert_text(&out, &big_expected(8), "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = build(&dir, "stream");
        for threads in ["1", "8"] {
            let (out, peak) = raw_run_peak(py, &dir, &How::Exe(exe.clone(), threads), "stream", "raw_big.py", &["200"]);
            assert_text(&out, &big_expected(200), &format!("native, {threads} threads"));
            eprintln!("native, {threads} threads: peak memory {peak} KiB");
            assert!(peak == 0 || peak < 48 * 1024, "native, {threads} threads: the server used {peak} KiB for bodies of 200 MiB");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
