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

/// `std.input_map` (5.9b3): SDL's mapping lines, the decoder of `input_event` records (synthetic byte sequences), the choice of a
/// mapping for a node, remapping and its text. `input/map_expected.txt` holds the lines, the same on the interpreter and natively.
#[test]
fn mapping_tables_and_the_evdev_decoder_give_the_same_lines_on_the_interpreter() {
    let want = program("map_expected.txt");
    let dir = common::program("map.sq", &program("map.sq"));
    let o = common::siq_in(&dir, &["run", "map.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn mapping_tables_and_the_evdev_decoder_give_the_same_lines_natively() {
    let want = program("map_expected.txt");
    let dir = common::program("map.sq", &program("map.sq"));
    let exe = dir.join(if cfg!(windows) { "map.exe" } else { "map" });
    let o = common::siq_in(&dir, &["build", "map.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pads of the browser that have no standard mapping (`input_web.poll_mapped`), on the page for tests: the same lines on the interpreter and natively.
/// The browser's own run of them is `the_gamepad_api_reads_pads_of_other_layouts` in `web.rs`.
#[test]
fn pads_of_other_layouts_in_a_page_for_tests_on_the_interpreter() {
    let want = program("web_pads_expected.txt");
    let dir = common::program("web_pads.sq", &program("web_pads.sq"));
    let o = common::siq_in(&dir, &["run", "web_pads.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn pads_of_other_layouts_in_a_page_for_tests_natively() {
    let want = program("web_pads_expected.txt");
    let dir = common::program("web_pads.sq", &program("web_pads.sq"));
    let exe = dir.join(if cfg!(windows) { "web_pads.exe" } else { "web_pads" });
    let o = common::siq_in(&dir, &["build", "web_pads.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `input_web.attach_pointers` (5.12l, 5.12m) on the page for tests: the browser's pointer events of a canvas (mouse, two fingers with ids, a pen, the wheel in lines and pixels,
/// a cancel, enter and leave) become the polled state of `std.input`, the same lines on the interpreter and natively.
#[test]
fn a_page_feeds_the_polled_pointer_state_on_the_interpreter() {
    let want = program("web_pointers_expected.txt");
    let dir = common::program("web_pointers.sq", &program("web_pointers.sq"));
    let o = common::siq_in(&dir, &["run", "web_pointers.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn a_page_feeds_the_polled_pointer_state_natively() {
    let want = program("web_pointers_expected.txt");
    let dir = common::program("web_pointers.sq", &program("web_pointers.sq"));
    let exe = dir.join(if cfg!(windows) { "web_pointers.exe" } else { "web_pointers" });
    let o = common::siq_in(&dir, &["build", "web_pointers.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The polled mouse, touch and pen state (5.12l, 5.12m): `input/pointers.sq` replays scripted events in frames and prints what the program
/// reads (clicks, drags, double clicks, the wheel, a locked pointer, taps, a pinch with a pan, a cancel, a finger standing for the mouse, a pen,
/// a recording as text): the same lines on the interpreter and natively, no window and no device.
#[test]
fn scripted_pointers_give_the_same_lines_on_the_interpreter() {
    let want = program("pointers_expected.txt");
    let dir = common::program("pointers.sq", &program("pointers.sq"));
    let o = common::siq_in(&dir, &["run", "pointers.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn scripted_pointers_give_the_same_lines_natively() {
    let want = program("pointers_expected.txt");
    let dir = common::program("pointers.sq", &program("pointers.sq"));
    let exe = dir.join(if cfg!(windows) { "pointers.exe" } else { "pointers" });
    let o = common::siq_in(&dir, &["build", "pointers.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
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
