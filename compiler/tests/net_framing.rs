//! The framing of answers without content, the lengths of HTTP/2 messages, the end of a stream whose head or trailers cannot be
//! sent, the limit of a long line, repeated handshake headers and the startup parameters of `std.pg`, on 127.0.0.1.

mod common;

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/net_framing/main.sq")).unwrap()
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/net_framing/main.out")).unwrap().replace("\r\n", "\n")
}

#[test]
fn on_the_interpreter() {
    let out = common::interp(&source()).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out.replace("\r\n", "\n"), expected());
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn in_native_code() {
    let path = common::build_exe("net-framing", &source(), &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), expected());
}
