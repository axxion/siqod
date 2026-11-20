//! `std.input` (5.9b): game controllers in one model, pure Siqod. `input/pads.sq` scripts plugs, presses, axes and rumble through the test backend
//! (`input.fake()`) and prints what the program sees (the dead zones radial and axial, the events, several pads, hot-plug, rumble);
//! `input/expected.txt` holds the lines, which are the same on the interpreter and natively. `input/xinput.sq` polls the real XInput
//! (Windows) with or without a pad plugged in and checks that what it reads is in range. The real pads are the user's check.

mod common;

fn program(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/input").join(name)).unwrap().replace("\r\n", "\n")
}

#[test]
fn scripted_pads_give_the_same_lines_on_the_interpreter() {
    let want = program("expected.txt");
    let dir = common::program("pads.sq", &program("pads.sq"));
    let o = common::siq_in(&dir, &["run", "pads.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn scripted_pads_give_the_same_lines_natively() {
    let want = program("expected.txt");
    let dir = common::program("pads.sq", &program("pads.sq"));
    let exe = dir.join(if cfg!(windows) { "pads.exe" } else { "pads" });
    let o = common::siq_in(&dir, &["build", "pads.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn xinput_polls_with_or_without_a_pad() {
    let dir = common::program("xinput.sq", &program("xinput.sq"));
    let exe = dir.join("xinput.exe");
    let o = common::siq_in(&dir, &["build", "xinput.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), "polled ten times, values in range: true\nplugs minus unplugs equal the pads connected: true\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The module is linked for `input.pads(` or `use std.input`, not for a variable that happens to be called `input`.
#[test]
fn a_variable_called_input_does_not_link_the_module() {
    let src = "struct Keys {\n    left: Bool\n}\n\nfn main() {\n    let input = Keys { left: true }\n    print(input.left)\n}\n";
    let dir = common::program("input-var.sq", src);
    let o = common::siq_in(&dir, &["run", "input-var.sq"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, "true\n", ""));
    let auto = "fn main() {\n    let pads = input.pads()\n    print(pads.connected())\n}\n";
    let dir2 = common::program("input-auto.sq", auto);
    let o = common::siq_in(&dir2, &["run", "input-auto.sq"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, "0\n", ""));
}
