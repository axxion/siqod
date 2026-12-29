//! 6.6g5: an HTTP/2 header block that trickles for ever is cut by a time of its own, and `http.read_request`
//! (the WebSocket handshake) reads a head by the framing rules of the server.
//! Over TLS a refused client that is slow gets its answer too (`tls.sq`).

mod common;

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/http_hardening/main.sq")).unwrap()
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/http_hardening/main.out")).unwrap().replace("\r\n", "\n")
}

#[test]
fn on_the_interpreter() {
    let out = common::interp(&source()).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out.replace("\r\n", "\n"), expected());
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn in_native_code() {
    let path = common::build_exe("http-hardening", &source(), &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), expected());
}

fn tls_file(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/http_hardening").join(name)).unwrap().replace("\r\n", "\n")
}

/// The certificate, key and root of `tests/h2/certs`, the arguments of `tls.sq`.
fn certs() -> [String; 3] {
    let dir = std::fs::canonicalize(common::root().join("compiler/tests/h2/certs")).unwrap();
    ["chain.pem", "key.pem", "root.pem"].map(|f| dir.join(f).to_str().unwrap().trim_start_matches(r"\\?\").to_string())
}

#[test]
fn over_tls_on_the_interpreter() {
    let certs = certs();
    let args: Vec<&str> = certs.iter().map(String::as_str).collect();
    let out = common::interp_named("t.sq", &tls_file("tls.sq"), &args, &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out.replace("\r\n", "\n"), tls_file("tls.out"));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn over_tls_in_native_code() {
    let path = common::build_exe("http-hardening-tls", &tls_file("tls.sq"), &[]).unwrap_or_else(|e| panic!("{e}"));
    let certs = certs();
    let args: Vec<&str> = certs.iter().map(String::as_str).collect();
    let o = common::run_exe(&path, &args);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), tls_file("tls.out"));
}
