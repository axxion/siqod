//! What a format of the standard library writes it reads back as the same value (9.688, finding 008 of an outside fuzz campaign: `toml.write` puts
//! the scalars of a table before its sub-tables, so the keys of `i.f = 1\nb = 2\n` came back in another order and `==` of the two values was false).
//! `roundtrip/main.sq` makes random documents of `json`, `cbor`, `toml`, `csv`, `base64` and `semver` from a fixed seed, writes and reads each of
//! them and prints one line per format (`expected.txt`), on the interpreter and as a native program.

mod common;

use std::process::Command;

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/roundtrip/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn program() -> std::path::PathBuf {
    let dir = common::scratch("roundtrip");
    std::fs::copy(common::root().join("compiler/tests/roundtrip/main.sq"), dir.join("main.sq")).unwrap();
    dir
}

#[test]
fn every_format_reads_back_what_it_wrote_on_the_interpreter() {
    let dir = program();
    let o = common::siq_in(&dir, &["run", "main.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, expected().as_str()), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_format_reads_back_what_it_wrote_natively() {
    let dir = program();
    let exe = dir.join("main.exe");
    let b = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let o = common::run_limited(Command::new(&exe), 300);
    assert_eq!((o.status, o.stdout.as_str()), (0, expected().as_str()), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
