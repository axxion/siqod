//! The gaps an outside model met while building a chat service in Siqod (9.400): `ws.Conn.split`, the accept loop (`is_fatal`, `serve_with`,
//! `shutdown`), `tls.self_signed`, bounded broadcast (`task.hub`, `ws.forward`) and `task.read_line_within`.
//!
//! The programs of `compiler/tests/relay` print what they see; each runs on the interpreter and natively (with 1, 2 and 8 threads, with
//! `--check-leaks`), the outputs must be equal, and equal to the recorded lines in `relay/expected` (`SIQ_BLESS=1` writes them: read the diff).
//! The certificate is also checked by tools that did not write it (OpenSSL's strict verification, Python's `ssl` with strict verification
//! as a client of a Siqod TLS server), where they are installed. The standard input test feeds a native program through a pipe, a line at a
//! time with pauses, and needs no terminal (a console is not automated: see the topic).

mod common;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join(format!("compiler/tests/relay/{name}.sq"))).unwrap().replace("\r\n", "\n")
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn expected_path(name: &str) -> PathBuf {
    common::root().join(format!("compiler/tests/relay/expected/{name}.txt"))
}

fn check_recorded(name: &str, got: &str) {
    let path = expected_path(name);
    if std::env::var("SIQ_BLESS").is_ok_and(|v| !v.is_empty()) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = lf(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e} (SIQ_BLESS=1 records it)", path.display())));
    assert_eq!(got, want, "{name}: differs from {}", path.display());
}

//// Runs the program on the interpreter and natively (with `--check-leaks`, for each number of threads); the outputs are equal and recorded.
fn both(name: &str, threads: &[&str]) -> String {
    let src = source(name);
    let interp = common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
    let interp = lf(&interp);
    check_recorded(name, &interp);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe(name, &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
        for t in threads {
            let args: Vec<&str> = vec![];
            let want = interp.clone();
            let o = common::run_exe_env(&exe, &args, &[("SIQ_THREADS", std::ffi::OsStr::new(t))]);
            let out = lf(&common::text(&o.stdout));
            assert_eq!(o.status.code(), Some(0), "{name} ({t} threads): {}{}", out, common::text(&o.stderr));
            assert_eq!(common::text(&o.stderr), "", "{name} ({t} threads)");
            assert_eq!(out, want, "{name}: native with {t} threads differs from the interpreter");
        }
    }
    interp
}

#[test]
fn a_split_connection_reads_in_one_task_and_writes_in_another() {
    let out = both("split", &["1", "2", "4", "8"]);
    assert!(out.contains("wss: [\"echo m0\", \"echo m1\", \"echo m2\""), "{out}");
    assert!(out.contains("abort: reader: the WebSocket connection is closed writer closed true send true"), "{out}");
}

#[test]
fn a_stray_connection_does_not_stop_a_server() {
    let out = both("serve", &["1", "2", "4", "8"]);
    assert!(out.contains("manual: echo hello refused true fatal none"), "{out}");
    assert!(out.contains("timeout fatal false reset false in use true other true"), "{out}");
}

#[test]
fn a_slow_subscriber_costs_a_bounded_queue() {
    let out = both("hub", &["1", "2", "4", "8"]);
    assert!(out.contains("queued 16 dropped 99984 other queued 16"), "{out}");
    assert!(out.contains("then close 1008 too slow"), "{out}");
}

#[test]
fn a_writer_blocked_in_a_write_does_not_hold_up_a_ping_or_an_abort() {
    let out = both("stall", &["1", "2", "8"]);
    assert!(out.contains("ws: stalled true; abort ended both halves true quickly true"), "{out}");
    assert!(out.contains("wss: stalled true; abort ended both halves true quickly true"), "{out}");
}

#[test]
fn hostile_input_to_the_halves_ends_every_connection() {
    both("fuzzsplit", &["1", "2", "4", "8"]);
}

#[test]
fn a_self_signed_certificate_is_accepted_by_the_library_and_refuses_hostile_names() {
    let out = both("selfsigned", &["1"]);
    assert!(out.contains("localhost: ok pong / ping"), "{out}");
    assert!(out.contains("untrusted: true / true"), "{out}");
}

fn tool(name: &str, probe: &[&str]) -> Option<&'static str> {
    let n: &'static str = Box::leak(name.to_string().into_boxed_str());
    Command::new(n).args(probe).output().ok().filter(|o| o.status.success()).map(|_| n)
}

/// The certificate and the key of `tlsserve.sq` meet tools that did not write them: OpenSSL (`verify -x509_strict`, host and address
/// checks, the key matches) and Python's `ssl` with strict verification as the client of a Siqod TLS server, by name and by address.
#[test]
fn other_tools_accept_the_certificate() {
    let py = ["python3", "python"].into_iter().find_map(|c| tool(c, &["-c", "import ssl"]));
    let openssl = tool("openssl", &["version"]);
    if py.is_none() && openssl.is_none() {
        eprintln!("skipped: no Python 3 and no OpenSSL");
        return;
    }
    let dir = common::scratch("relay-tls");
    let src = source("tlsserve");
    let dir_s = dir.to_string_lossy().replace('\\', "/");
    let exe = common::build_exe("tlsserve", &src, &[]).unwrap();
    let serve = |tag: &str| {
        let _ = std::fs::remove_file(dir.join("port.txt"));
        let child = Command::new(&exe).arg(&dir_s).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        for _ in 0..200 {
            if dir.join("port.txt").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(dir.join("port.txt").exists(), "{tag}: the server did not start");
        child
    };
    if let Some(openssl) = openssl {
        let mut child = serve("openssl");
        let cert = dir.join("cert.pem");
        let verify = |args: &[&str]| {
            let mut a = vec!["verify", "-x509_strict", "-CAfile", cert.to_str().unwrap()];
            a.extend_from_slice(args);
            a.push(cert.to_str().unwrap());
            let o = Command::new(openssl).args(&a).output().unwrap();
            assert!(o.status.success(), "openssl {a:?}: {}{}", common::text(&o.stdout), common::text(&o.stderr));
        };
        verify(&[]);
        verify(&["-verify_hostname", "localhost"]);
        verify(&["-verify_ip", "127.0.0.1"]);
        verify(&["-verify_ip", "::1"]);
        let wrong = Command::new(openssl).args(["verify", "-CAfile", cert.to_str().unwrap(), "-verify_hostname", "other.test", cert.to_str().unwrap()]).output().unwrap();
        assert!(!wrong.status.success(), "a name that is not in the certificate verified");
        let key = Command::new(openssl).args(["pkey", "-in", dir.join("key.pem").to_str().unwrap(), "-pubout"]).output().unwrap();
        let from_cert = Command::new(openssl).args(["x509", "-in", cert.to_str().unwrap(), "-pubkey", "-noout"]).output().unwrap();
        assert!(key.status.success() && key.stdout == from_cert.stdout, "the key is not the certificate's");
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(py) = py {
        for host in ["localhost", "127.0.0.1"] {
            let mut child = serve("python");
            let script = "import ssl,socket,sys\nd=sys.argv[1];host=sys.argv[2]\nport=int(open(d+'/port.txt').read())\nc=ssl.create_default_context(cafile=d+'/cert.pem')\nc.verify_flags|=ssl.VERIFY_X509_STRICT\ns=socket.create_connection(('127.0.0.1',port),timeout=10)\nt=c.wrap_socket(s,server_hostname=host)\nt.sendall(b'hi\\n')\nprint(t.recv(100).decode().strip())\n";
            let o = Command::new(py).args(["-I", "-c", script, &dir_s, host]).output().unwrap();
            assert!(o.status.success() && common::text(&o.stdout).trim() == "hello from siqod", "python ({host}): {}{}", common::text(&o.stdout), common::text(&o.stderr));
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// `task.read_line_within`: lines fed through a pipe with pauses, one of them in two pieces, and a last one without a newline.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_task_waiting_on_standard_input_does_not_stop_the_others() {
    let exe = common::build_exe("stdin", &source("stdin"), &["--check-leaks"]).unwrap();
    let mut child = Command::new(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    // Nothing is sent until the program has waited for input once and said its ticker ran meanwhile: no timing to get wrong on a loaded machine.
    let mut seen = String::new();
    let mut byte = [0u8; 1];
    while !seen.contains("quiet: the ticker ran true
") {
        assert_eq!(stdout.read(&mut byte).unwrap(), 1, "the program ended before it waited: {seen}");
        seen.push(byte[0] as char);
        assert!(seen.len() < 200, "{seen}");
    }
    for piece in ["one
", "tw", "o
three
", "last"] {
        std::thread::sleep(Duration::from_millis(100));
        input.write_all(piece.as_bytes()).unwrap();
        input.flush().unwrap();
    }
    std::thread::sleep(Duration::from_millis(100));
    drop(input);
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    let mut err = String::new();
    child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    let status = child.wait().unwrap();
    let out = lf(&(seen + &rest));
    assert!(status.success() && err.is_empty(), "{out}{err}");
    assert_eq!(
        out,
        "quiet: the ticker ran true
line 1: one
line 2: two
line 3: three
line 4: last
end: standard input has ended
lines 4
ticks while waiting true idle true
text input: [\"a\", \"b\", \"last\"]
"
    );
}

/// An interpreted program has no way to ask whether input is there, so it waits in the read like `read_line` and still gets every line.
#[test]
fn the_interpreter_waits_like_read_line() {
    let src = "use std.io\nuse std.task\nfn main()!stdio!async{\nloop{\nmatch task.read_line_within(10){\nok(some(l))=>print(\"got {l}\")\nok(none)=>{}\nerr(_)=>break\n}\n}\nprint(\"done\")\n}\n";
    let o = common::interp_stdin("w.sq", src, b"a\nb\nc");
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(lf(&o.stdout), "got a\ngot b\ngot c\ndone\n");
}

/// A backlog in a subscriber's queue: taking the oldest value moves the others only now and then, and the values, their order and
/// the counts are the same whenever that happens.
#[test]
fn a_backlog_keeps_its_order_and_its_counts() {
    const SRC: &str = r#"use std.task
fn main(){
let h:task.Hub[Str]=task.hub(100,task.Slow.DropOldest)
let big=h.subscribe()
var next=0
var got:List[Str]=[]
for round in 0..200{
for _i in 0..3{
let _c=h.publish("v{next}")
next+=1
}
match big.recv(){
some(x)=>got.push(x)
none=>{}
}
if round==20 or round==199{
print("queued {big.queued()} dropped {big.dropped()}")
}
}
while big.queued()>40{
let _x=big.recv()
}
for i in 0..50{
let _c=h.publish("w{i}")
}
h.close()
var rest:List[Str]=[]
loop{
match big.recv(){
some(x)=>rest.push(x)
none=>break
}
}
print("{got.len()} {got[0]} {got[50]} {got[199]}")
print("{rest.len()} {rest[0]} {rest[39]} {rest[40]} {rest[rest.len()-1]} dropped {big.dropped()} queued {big.queued()}")
let d:task.Hub[Int]=task.hub(3,task.Slow.Disconnect)
let slow=d.subscribe()
for i in 0..5{
print("cut {d.publish(i)} queued {slow.queued()}")
}
print("{slow.recv().show()} {slow.was_slow()} {d.subscribers()}")
let l=d.subscribe()
let _c=d.publish(7)
l.leave()
print("{l.recv().show()} {l.queued()}")
}
"#;
    let want = r#"queued 42 dropped 0
queued 99 dropped 301
200 v0 v53 v500
90 v560 v599 w0 w49 dropped 301 queued 0
cut 0 queued 1
cut 0 queued 2
cut 0 queued 3
cut 1 queued 0
cut 0 queued 0
none true 0
none 0
"#;
    let got = common::interp_named("backlog.sq", SRC, &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(got.replace("\r\n", "\n"), want);
    let exe = common::build_exe("backlog", SRC, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
