//! `std.pg` (6.6): a client of PostgreSQL's protocol in pure Siqod. The package `tests/pg` has the scripts of `scripts/` (statements, with parameters and
//! the answers to print), run by `src/run.sq` over a socket and by `src/core_replay.sq` on the protocol core alone, and `expected/` has what they print.
//! The conversations in `recorded/` were made by `tools/pgtool.py record` (a proxy) between `run.sq` and a real PostgreSQL 18 (SCRAM-SHA-256, a fixed
//! client nonce): the core is fed the server's side in pieces of 0 (whole), 1 and 7 bytes and must send the client's side byte for byte; `pgtool.py serve`
//! replays the server's side on a socket (plain, over TLS 1.3 with the certificates of `tests/ws/certs`, and refusing TLS) and `run.sq` must print the same.
//! `src/props.sq` has the messages made by hand (every way a server can break the protocol, every decoder, dates, URLs). The test against a real server
//! starts one of its own (`initdb` and `postgres` of `SIQ_PG_BIN`, of the PATH or of a usual place; it is skipped, with a line on standard error, where there
//! is none or where `postgres` refuses to run, as it does for root) and runs every script against it.

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SCRIPTS: [&str; 4] = ["basic", "types", "extended", "copy"];

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/pg"), &dir);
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
    lf(&std::fs::read_to_string(common::root().join("compiler/tests/pg/expected").join(format!("{name}.txt"))).unwrap())
}

fn assert_text(got: &str, want: &str, what: &str) {
    let got = lf(got);
    if got != want {
        let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
        let first = g.iter().zip(w.iter()).position(|(a, b)| a != b).unwrap_or(g.len().min(w.len()));
        panic!("{what}: differs from the recorded lines, first at line {}:\n got: {}\nwant: {}", first + 1, g.get(first).unwrap_or(&"(none)"), w.get(first).unwrap_or(&"(none)"));
    }
}

/// A Python 3 (3.8 or later) with `ssl`.
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-I", "-c", "import sys, ssl; sys.exit(0 if sys.version_info >= (3, 8) else 1)"]).output().is_ok_and(|o| o.status.success()))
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

/// `pgtool.py serve REC [MODE...]`: a server that replays a recording, once; `port` is where it listens.
struct Replay {
    child: Child,
    reader: BufReader<std::process::ChildStdout>,
    port: String,
}

fn serve(py: &str, dir: &Path, rec: &str, mode: &[String]) -> Replay {
    serve_with(py, dir, rec, mode, true)
}

/// `strict: false` for a client that is meant to leave before it has sent what the recording has.
fn serve_with(py: &str, dir: &Path, rec: &str, mode: &[String], strict: bool) -> Replay {
    let mut child = Command::new(py).env("SIQ_PG_SERVE_STRICT", if strict { "1" } else { "0" }).arg("-I").arg(dir.join("tools/pgtool.py")).arg("serve").arg(dir.join("recorded").join(format!("{rec}.rec"))).args(mode).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let port = line.trim().strip_prefix("port ").unwrap_or_else(|| panic!("pgtool said `{line}`")).to_string();
    Replay { child, reader, port }
}

impl Replay {
    /// What the server said after its port, once the conversation has ended: empty when the client sent what the recording has.
    fn finish(mut self, what: &str) -> String {
        let status = wait_for(&mut self.child, 60, what);
        let mut rest = String::new();
        while self.reader.read_line(&mut rest).unwrap_or(0) > 0 {}
        assert!(status.success(), "{what}: the replaying server says: {rest}");
        rest
    }
}

fn tls_mode() -> Vec<String> {
    let certs = common::root().join("compiler/tests/ws/certs");
    vec!["tls".into(), certs.join("chain.pem").to_string_lossy().into_owned(), certs.join("key.pem").to_string_lossy().into_owned()]
}

#[test]
fn the_messages_made_by_hand_and_the_laws_hold() {
    let dir = package("pg-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fake server (a task of the test over `net.fake`'s loopback, no socket and no PostgreSQL) speaks the protocol to `pg.connect`: every login
/// method (SCRAM against a test-side server written from the RFC), the extended query, errors in the middle of an answer, transactions, streamed
/// COPY, a cancel request, TLS refused, a server that stalls and a hostile one.
#[test]
fn a_fake_server_over_the_loopback_speaks_every_login_and_a_hostile_one_ends_in_an_error() {
    let dir = package("pg-fake");
    let o = common::siq_in(&dir, &["test", "src/fake.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SCRAM-SHA-256-PLUS (6.6h1) and TLS channel binding (`tls-server-end-point`, `tls-exporter`).
#[test]
fn scram_sha_256_plus_and_tls_channel_binding_hold() {
    let dir = package("pg-plus");
    let o = common::siq_in(&dir, &["test", "src/plus.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The client needs `!net` and nothing hides it: `siq check --effects` lists it and a ceiling without it refuses the program.
#[test]
fn the_example_client_needs_net_and_a_ceiling_without_it_refuses_it() {
    let dir = common::root().join("examples/pgclient");
    let o = common::siq_in(&dir, &["check", "--effects", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("main: env net stdio"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["run", "--ceiling", "stdio,env", "src/main.sq"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("effects over the ceiling: net") || o.stdout.contains("effects over the ceiling: net"), "{}{}", o.stdout, o.stderr);
    // Without SIQ_PG_URL it does nothing and says so (the live run below is opt in).
    if std::env::var_os("SIQ_PG_URL").is_none() {
        let o = common::siq_in(&dir, &["run", "src/main.sq"]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
        assert!(o.stdout.contains("skipped: SIQ_PG_URL is not set"), "{}", o.stdout);
    }
}

/// Opt in: `SIQ_PG_URL=postgres://user:password@host:5432/db?sslmode=require cargo test --release --test pg a_live_server_at_siq_pg_url` runs
/// `examples/pgclient` (login, parameters, a prepared statement, a rolled back transaction, COPY in and out, on temporary tables) against that server.
/// Skipped without the variable.
#[test]
fn a_live_server_at_siq_pg_url_runs_the_example_client() {
    if std::env::var_os("SIQ_PG_URL").is_none() {
        eprintln!("skipped: SIQ_PG_URL is not set");
        return;
    }
    let dir = common::root().join("examples/pgclient");
    let o = common::siq_in(&dir, &["test", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
}

#[test]
fn the_fuzz_blocks_replay_their_seeds() {
    let o = common::siq_in(&common::root(), &["test", "examples/fuzz/parsers.sq", "--filter", "pg_"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
}

/// The protocol core is fed every recording whole and in pieces of one and seven bytes, and sends the client's side of it exactly.
#[test]
fn the_core_replays_every_recording_in_any_size_of_pieces() {
    let dir = package("pg-core");
    let jobs: Vec<(&str, &str)> = SCRIPTS.iter().flat_map(|s| ["0", "1", "7"].map(|p| (*s, p))).collect();
    let results = common::parallel(&jobs, |(script, piece)| {
        let rec = format!("recorded/{script}.rec");
        let sc = format!("scripts/{script}.script");
        let o = common::siq_in(&dir, &["run", "src/core_replay.sq", "--", &rec, &sc, piece]);
        (o.status, o.stderr.clone(), o.stdout.clone())
    });
    for ((script, piece), (status, stderr, stdout)) in jobs.iter().zip(results) {
        assert_eq!((status, stderr.as_str()), (0, ""), "{script}, pieces of {piece}");
        assert_text(&stdout, &expected(script), &format!("{script}, pieces of {piece}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `run.sq` against the server that replays a recording; `how` says how `run.sq` runs.
fn socket_run(py: &str, dir: &Path, how: &dyn Fn(&[String]) -> common::Out, script: &str, mode: &[String], client: &[&str]) {
    let server = serve(py, dir, script, mode);
    let mut args: Vec<String> = vec![server.port.clone(), format!("scripts/{script}.script"), "fixed".into()];
    args.extend(client.iter().map(|s| s.to_string()));
    let o = how(&args);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{script} {client:?}");
    assert_text(&o.stdout, &expected(script), &format!("{script} {client:?}"));
    let said = server.finish(&format!("{script} {client:?}"));
    assert_eq!(said, "", "{script} {client:?}");
}

#[test]
fn a_socket_server_replaying_the_recordings_gives_the_same_answers_on_the_interpreter() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with ssl");
        return;
    };
    let dir = package("pg-socket");
    let how = |args: &[String]| {
        let mut a: Vec<&str> = vec!["run", "src/run.sq", "--"];
        a.extend(args.iter().map(String::as_str));
        common::siq_in(&dir, &a)
    };
    for s in SCRIPTS {
        socket_run(py, &dir, &how, s, &[], &[]);
    }
    // TLS 1.3: the server answers the SSLRequest with S and the conversation goes through std.tls; `prefer` against a server that says N stays plain.
    socket_run(py, &dir, &how, "basic", &tls_mode(), &["require"]);
    socket_run(py, &dir, &how, "extended", &tls_mode(), &["prefer"]);
    socket_run(py, &dir, &how, "basic", &["refuse".to_string()], &["prefer"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `require` against a server that says N is an error, and so is a certificate that is not trusted.
#[test]
fn tls_that_is_required_and_not_given_is_refused() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with ssl");
        return;
    };
    let dir = package("pg-tls-refused");
    let server = serve_with(py, &dir, "basic", &["refuse".to_string()], false);
    let o = common::siq_in(&dir, &["run", "src/run.sq", "--", &server.port, "scripts/basic.script", "fixed", "require"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("connect: tls Bad(\"the server does not speak TLS\")"), "{}", o.stderr);
    // The client left without sending its startup message: the server says so and that is all.
    let said = server.finish("refused");
    assert!(said.is_empty() || said.contains("the client sent 0 bytes"), "{said}");
    let server = serve_with(py, &dir, "basic", &tls_mode(), false);
    let o = common::siq_in(&dir, &["run", "src/run.sq", "--", &server.port, "scripts/basic.script", "fixed", "require-verify"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("connect: tls Cert("), "{}", o.stderr);
    let said = server.finish("verify");
    assert!(said.is_empty() || said.contains("handshake failed"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_socket_server_replaying_the_recordings_gives_the_same_answers_natively_for_every_number_of_threads() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with ssl");
        return;
    };
    let dir = package("pg-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/run.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let how = |args: &[String]| {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads).args(args).current_dir(&dir)).unwrap();
            common::Out { status: ran.status.code().unwrap_or(-1), stdout: common::text(&ran.stdout), stderr: common::text(&ran.stderr) }
        };
        for s in SCRIPTS {
            socket_run(py, &dir, &how, s, &[], &[]);
        }
        socket_run(py, &dir, &how, "extended", &tls_mode(), &["require"]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Answers that once cost many times their size: `src/mem.sq` feeds one to the core and waits, and the peak of its memory is measured. A date value,
/// a command tag and a SCRAM message of 16 MB of separators, a `bytea` shown as text and in text form, and 3,200,000 empty answers.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "linux")))]
#[test]
fn a_hostile_answer_costs_a_few_times_its_size_and_no_more() {
    let dir = package("pg-mem");
    let exe = dir.join(if cfg!(windows) { "mem.exe" } else { "mem" });
    let o = common::siq_in(&dir, &["build", "src/mem.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let mut over = vec![];
    // the mode, the line it prints, and the most memory in MiB (the messages alone take up to 70)
    for (mode, says, limit) in [("date", "ok 1", 200), ("tag", "ok 1", 200), ("sasl", "auth", 200), ("hex", "8000002", 100), ("bytea", "ok 1", 120), ("answers", "proto", 160)] {
        let mut child = Command::new(&exe).arg(mode).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let peak = common::memory_kb(child.id()) / 1024;
        drop(child.stdin.take());
        let status = wait_for(&mut child, 60, mode);
        assert!(status.success(), "{mode}: {status}");
        assert_eq!(line.trim(), says, "{mode}");
        assert!(peak > 0, "{mode}: no measure");
        if peak > limit {
            over.push(format!("{mode}: {peak} MiB, at most {limit}"));
        }
    }
    assert!(over.is_empty(), "{over:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------ a real server

fn tool(dir: &Path, name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let p = dir.join(&exe);
    p.is_file().then_some(p)
}

/// The directory with `initdb` and `postgres`: `SIQ_PG_BIN`, the PATH, or a place PostgreSQL usually goes.
fn pg_bin() -> Option<PathBuf> {
    let has = |d: &Path| tool(d, "initdb").is_some() && tool(d, "postgres").is_some();
    if let Ok(d) = std::env::var("SIQ_PG_BIN") {
        let d = PathBuf::from(d);
        return has(&d).then_some(d);
    }
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            if has(&d) {
                return Some(d);
            }
        }
    }
    let mut roots: Vec<PathBuf> = vec![];
    for base in ["C:/Program Files/PostgreSQL", "/usr/lib/postgresql", "/opt/homebrew/opt", "/usr/local/opt", "/Applications/Postgres.app/Contents/Versions"] {
        if let Ok(rd) = std::fs::read_dir(base) {
            let mut found: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
            found.sort();
            found.reverse();
            roots.extend(found);
        }
    }
    roots.into_iter().map(|r| r.join("bin")).find(|d| has(d))
}

/// A PostgreSQL started for one test, on a free port, with a scram-sha-256 user `siq` (password `siqtestpw`), TLS on; stopped and removed when dropped.
struct Server {
    child: Child,
    port: u16,
    dir: PathBuf,
    bin: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        // A fast shutdown of its own server (`pg_ctl stop`: the backends end, nothing is left in shared memory); the process is killed only when that does not end it.
        if let Some(ctl) = tool(&self.bin, "pg_ctl") {
            if let Ok(mut stop) = Command::new(ctl).arg("stop").arg("-D").arg(self.dir.join("data")).args(["-m", "fast", "-t", "30"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                let end = Instant::now() + Duration::from_secs(45);
                while stop.try_wait().ok().flatten().is_none() && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = stop.kill();
            }
            let end = Instant::now() + Duration::from_secs(15);
            while self.child.try_wait().ok().flatten().is_none() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start_server(bin: &Path, certs: &Path) -> Result<Server, String> {
    let dir = common::scratch_kept("pg-live");
    let data = dir.join("data");
    std::fs::write(dir.join("pw.txt"), "siqtestpw").unwrap();
    let init = Command::new(tool(bin, "initdb").unwrap())
        .arg("-D")
        .arg(&data)
        .args(["-U", "siq", "--auth=scram-sha-256", "-E", "UTF8", "--locale=C", "--no-sync"])
        .arg(format!("--pwfile={}", dir.join("pw.txt").display()))
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("initdb: {e}"))?;
    if !init.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("initdb failed: {}", String::from_utf8_lossy(&init.stderr)));
    }
    let key = dir.join("key.pem");
    std::fs::copy(certs.join("key.pem"), &key).unwrap();
    std::fs::copy(certs.join("chain.pem"), dir.join("chain.pem")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let slash = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    let log = std::fs::File::create(dir.join("server.log")).unwrap();
    let mut child = Command::new(tool(bin, "postgres").unwrap())
        .arg("-D")
        .arg(&data)
        .args(["-p", &port.to_string(), "-c", "listen_addresses=127.0.0.1", "-c", "unix_socket_directories=", "-c", "fsync=off", "-c", "ssl=on"])
        .args(["-c", &format!("ssl_cert_file={}", slash(dir.join("chain.pem")))])
        .args(["-c", &format!("ssl_key_file={}", slash(key))])
        .env("LC_ALL", "C")
        .stdout(Stdio::from(log.try_clone().unwrap()))
        .stderr(Stdio::from(log))
        .spawn()
        .map_err(|e| format!("postgres: {e}"))?;
    let end = Instant::now() + Duration::from_secs(90);
    loop {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        if let Some(status) = child.try_wait().unwrap() {
            let log = std::fs::read_to_string(dir.join("server.log")).unwrap_or_default();
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("postgres ended ({status}): {log}"));
        }
        if Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&dir);
            return Err("postgres did not listen within 90 seconds".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // The server is up when it answers, and a second after that it has finished starting.
    std::thread::sleep(Duration::from_millis(500));
    Ok(Server { child, port, dir, bin: bin.to_path_buf() })
}

/// Every script against a real PostgreSQL, with a random nonce: the same lines as the recordings gave, over TCP, over TLS, and the errors of the login.
#[test]
fn a_real_server_gives_what_the_recordings_have() {
    let Some(bin) = pg_bin() else {
        eprintln!("skipped: no PostgreSQL (initdb and postgres) found; set SIQ_PG_BIN");
        return;
    };
    // The recorded lines have `'Infinity'::numeric` and the like: PostgreSQL 14 and later.
    let version = Command::new(tool(&bin, "postgres").unwrap()).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let major: u32 = version.split_whitespace().last().and_then(|v| v.split('.').next()).and_then(|m| m.parse().ok()).unwrap_or(0);
    if major < 14 {
        eprintln!("skipped: PostgreSQL 14 or later is needed, this is `{}`", version.trim());
        return;
    }
    let server = match start_server(&bin, &common::root().join("compiler/tests/ws/certs")) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("skipped: {why}");
            return;
        }
    };
    let dir = package("pg-live-run");
    let port = server.port.to_string();
    let run = |script: &str, tls: &str, password: &str| common::siq_in(&dir, &["run", "src/run.sq", "--", &port, &format!("scripts/{script}.script"), "random", tls, password]);
    let jobs: Vec<(&str, &str)> = SCRIPTS.iter().flat_map(|s| ["plain", "require"].map(|t| (*s, t))).collect();
    let results = common::parallel(&jobs, |(script, tls)| {
        let o = run(script, tls, "");
        (o.status, o.stderr.clone(), o.stdout.clone())
    });
    for ((script, tls), (status, stderr, stdout)) in jobs.iter().zip(results) {
        assert_eq!((status, stderr.as_str()), (0, ""), "{script} {tls}");
        assert_text(&stdout, &expected(script), &format!("{script} over {tls}, a real server"));
    }
    // The server says the connection is encrypted when it is, and SCRAM-SHA-256-PLUS succeeds with channel_binding=Require.
    let o = run("tls", "require-cb", "");
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("row Bool(true) | Text(\"TLSv1.3\")"), "{}", o.stdout);
    let o = run("basic", "plain-cb", "");
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("connect: auth channel binding is required"), "{}", o.stderr);
    let o = run("tls", "require", "");
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert!(o.stdout.contains("row Bool(true) | Text(\"TLSv1.3\")"), "{}", o.stdout);
    let o = run("tls", "prefer", "");
    assert!(o.stdout.contains("row Bool(true) | Text(\"TLSv1.3\")"), "{}", o.stdout);
    let o = run("tls", "plain", "");
    assert!(o.stdout.contains("row Bool(false) | Null"), "{}", o.stdout);
    // A wrong password is the server's 28P01, and a certificate that is not trusted is refused before anything is sent.
    let o = run("basic", "plain", "not the password");
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("connect: server 28P01 AuthFailed"), "{}", o.stderr);
    let o = run("basic", "require-verify", "");
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("connect: tls Cert("), "{}", o.stderr);
    // Another task cancels a statement that would run for half a minute: 57014, and the connection is good afterwards.
    // The same over TLS, where the cancel request goes over TLS too.
    for mode in ["plain", "require"] {
        let o = common::siq_in(&dir, &["run", "src/cancel.sq", "--", &port, mode]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{mode}: {}", o.stdout);
        assert_text(&o.stdout, "cancelled: server 57014 QueryCanceled
quick: true
then Text(\"still here\")
cancelled later: 0
ended: server 57P01 Shutdown, open: false
", &format!("cancel, {mode}"));
    }
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}
