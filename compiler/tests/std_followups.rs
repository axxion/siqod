//! The library calls of the demo-run items 9.529 to 9.542 print the same lines on the interpreter, natively and on wasm: `lib/std_followups.sq`
//! has one line for each (`json.pretty`, `csv.parse_lines`, `cli.try_parse`, `crypto.try_argon2` and `try_x25519_base`, `Dec.sqrt`, `decimal.pi`
//! and `e`, `of_big`, `Channel.try_send` (also on a full channel, 9.609) and `is_closed`, `date.duration` of `duration_text`, 9.612), and `lib/std_followups.out` is what they print.

mod common;

use std::process::Command;

const SRC: &str = include_str!("lib/std_followups.sq");

fn want() -> String {
    include_str!("lib/std_followups.out").replace("\r\n", "\n")
}

#[test]
fn the_lines_are_the_same_on_the_interpreter_natively_and_on_wasm() {
    let dir = common::scratch("std-followups");
    std::fs::write(dir.join("main.sq"), SRC.replace("\r\n", "\n")).unwrap();
    let o = common::siq_in(&dir, &["run", "main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), want(), "interpreter");
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
        let b = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(b.status, 0, "{}", b.stderr);
        let ran = common::output_within(&mut Command::new(&exe)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "native");
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want(), "native");
    }
    let module = dir.join("main.wasm");
    let b = common::siq_in(&dir, &["build", "main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        let ran = Command::new("node").arg("--no-warnings").arg(script).arg(&module).output().unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "wasm");
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want(), "wasm");
    } else {
        eprintln!("skipped the run on wasm: no node");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.612: `date.duration` reads back `date.duration_text` for every count (negative ones, `Int.min_value()+1` and `Int.max_value()` included),
/// as a property on the interpreter; the same edges print on every back end in `lib/std_followups.sq`.
#[test]
fn duration_reads_back_what_duration_text_writes() {
    let dir = common::scratch("date-duration");
    std::fs::write(dir.join("d.sq"), include_str!("lib/date_duration.sq").replace("\r\n", "\n")).unwrap();
    let o = common::siq_in(&dir, &["test", "d.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("2 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The paths for short inputs of `std.compress.deflate` and `decimal.parse` give the bytes and the values of the general paths.
#[test]
fn short_inputs_give_what_the_general_paths_give() {
    let dir = common::scratch("short-inputs");
    std::fs::write(dir.join("s.sq"), include_str!("lib/short_inputs.sq").replace("\r\n", "\n")).unwrap();
    let native = cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))));
    let args: &[&str] = if native { &["test", "--native", "s.sq"] } else { &["test", "s.sq"] };
    let o = common::siq_in(&dir, args);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("5 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}
