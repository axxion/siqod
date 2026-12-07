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
    let portfile = dir.join("port.txt");
    let _ = std::fs::remove_file(&portfile);
    let mut server = how.command(dir, prog, &[path(&portfile)]).spawn().unwrap();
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
    common::text(&o.stdout)
}

/// One server program and one peer, on the interpreter and natively with 1, 2 and 8 threads: the peer prints the lines of `expected/NAME`.
fn check(prog: &str, script: &str, extra: &[&str], want: &str) {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3");
        return;
    };
    let want = expected(want);
    let dir = package(&format!("httpsrv-{prog}-{}", script.trim_end_matches(".py")));
    assert_text(&raw_run(py, &dir, &How::Interpreter, prog, script, extra), &want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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
