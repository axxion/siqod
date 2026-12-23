//! 5.9c: a netplay game's headless test. `examples/netplay_pong` is a lockstep pong over `std.netplay`: the host and a guest run the same
//! whole-number rules, send only their inputs four frames ahead over a simulated network that loses 10% of the datagrams and jitters by 60 ms,
//! and end in the same state with the same history (a hash of every frame's state). `expected.txt` holds the three lines, which are the same on
//! the interpreter and in a native program (the simulator's clock and loss are seeded).

mod common;

use std::path::Path;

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

fn expected() -> String {
    std::fs::read_to_string(common::root().join("examples/netplay_pong/expected.txt")).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_pong_rules_pass_their_test() {
    let dir = common::scratch("netplay-pong-rules");
    copy(&common::root().join("examples/netplay_pong"), &dir);
    let o = common::siq_in(&dir, &["test", "src/game.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn both_sides_end_equal_on_the_interpreter() {
    let dir = common::scratch("netplay-pong-interp");
    copy(&common::root().join("examples/netplay_pong"), &dir);
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, expected());
    assert!(o.stdout.contains("same state: true; same history: true"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn both_sides_end_equal_natively_with_the_same_lines() {
    let dir = common::scratch("netplay-pong-native");
    copy(&common::root().join("examples/netplay_pong"), &dir);
    let exe = dir.join(if cfg!(windows) { "pong.exe" } else { "pong" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), expected());
    let _ = std::fs::remove_dir_all(&dir);
}
