//! 6.6g5: an HTTP/2 header block that trickles for ever is cut by a time of its own, and `http.read_request`
//! (the WebSocket handshake) reads a head by the framing rules of the server.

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
