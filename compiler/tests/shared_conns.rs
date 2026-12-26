//! A copy of a connection is a handle to the same connection (`tls.Conn`, `ws.Conn`; `http.Client` shares what it keeps; `pg.Conn` is in `pg/src/fake.sq`).
//! `shared_conns/NAME.sq` print the same on the interpreter and natively for every number of threads: old and new copies used in turn, several tasks that
//! write and read at once (a record or a frame out of order would not decrypt or parse), a cancel in the middle of a read and of a write, one close for
//! all, and what the end of a `with` sends after a block that went well, one that failed and one that was cancelled.
mod common;

fn check(name: &str) {
    let dir = common::root().join("compiler/tests/shared_conns");
    let lf = |s: &str| s.replace("\r\n", "\n");
    let text = lf(&std::fs::read_to_string(dir.join(format!("{name}.sq"))).unwrap());
    let want = lf(&std::fs::read_to_string(dir.join(format!("expected/{name}.txt"))).unwrap());
    let scratch = common::scratch(&format!("shared-conns-{name}"));
    std::fs::write(scratch.join("a.sq"), &text).unwrap();
    let o = common::siq_in(&scratch, &["run", "a.sq"]);
    assert_eq!((o.status, lf(&o.stdout).as_str()), (0, want.as_str()), "interpreter: {}", o.stderr);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe(&format!("shared_{name}"), &text, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        for threads in ["1", "2", "8"] {
            let mut c = std::process::Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = common::run_limited(c, 120);
            assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, want.as_str(), ""), "{threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[test]
fn copies_of_a_tls_connection_are_one_connection() {
    check("tls");
}

#[test]
fn copies_of_a_websocket_are_one_connection() {
    check("ws");
}

/// The kept connections are shared, each request has one for itself, and one that was made without a check of the certificate, or with other roots,
/// is never given to a copy that asks for more.
#[test]
fn copies_of_an_http_client_share_what_it_keeps_but_not_its_trust() {
    check("http");
}
