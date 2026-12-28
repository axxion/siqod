//! `std.input_evdev` (5.9b3, Linux): the backend against the kernel. `input_evdev/uinput.sq` makes a virtual Xbox 360 pad through
//! `/dev/uinput` (a real `/dev/input/eventN` node, so the ioctls, the read, the inotify watch and the node's removal are the kernel's own), has the
//! backend find it, presses and moves it, remaps a button, and removes it. Where `/dev/uinput` cannot be opened the program prints `skipped: ...`
//! and the test passes. The decoder and the mapping tables are checked on every system by `input.rs`; the other systems' backends need their
//! devices.

mod common;

#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_virtual_pad_is_found_read_remapped_and_removed() {
    let src = std::fs::read_to_string(common::root().join("compiler/tests/input_evdev/uinput.sq")).unwrap().replace("\r\n", "\n");
    let want = std::fs::read_to_string(common::root().join("compiler/tests/input_evdev/expected.txt")).unwrap().replace("\r\n", "\n");
    let dir = common::program("uinput.sq", &src);
    let exe = dir.join("uinput");
    let o = common::siq_in(&dir, &["build", "uinput.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    let out = common::text(&ran.stdout);
    // A kernel can have uinput and no evdev (`CONFIG_INPUT_EVDEV`): the pad is made and never gets an `eventN` node. The kernel lists its input handlers.
    let handlers = std::fs::read_to_string("/proc/bus/input/handlers").unwrap_or_default();
    if !handlers.is_empty() && !handlers.contains("Name=evdev") && out.contains("found false") {
        eprintln!("skipped: this kernel has no evdev, a virtual pad gets no node in /dev/input");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    if !out.starts_with("skipped:") {
        assert_eq!(out, want);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The backend polls with or without nodes: nothing to find is no pad and no error, on any Linux.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn polling_without_a_pad_finds_none() {
    let src = "use std.input\nuse std.input_evdev\n\nfn main() !ui {\n    var pads = input.pads()\n    var ev = input_evdev.open()\n    for _n in 0..5 {\n        input_evdev.poll(mut ev, mut pads)\n    }\n    print(pads.connected() <= 4)\n    input_evdev.close(mut ev)\n}\n";
    let dir = common::program("poll.sq", src);
    let exe = dir.join("poll");
    let o = common::siq_in(&dir, &["build", "poll.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr), common::text(&ran.stdout)), (Some(0), String::new(), "true\n".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// On the interpreter the C library cannot be called: a program that names the backend still checks and runs as long as it does not poll
/// (the mappings are plain data), so a game's headless test can set up its pads.
#[test]
fn the_mappings_of_a_backend_are_data_on_the_interpreter() {
    let src = "use std.input_evdev\nuse std.input_map\n\nfn main() {\n    var ev = input_evdev.new()\n    print(ev.add_mappings(\"030000001234000078560000010000000,Pad,a:b3,\"))\n    print(ev.mappings().lines().len())\n}\n";
    let dir = common::program("data.sq", src);
    let o = common::siq_in(&dir, &["run", "data.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, "1\n1\n");
    let _ = std::fs::remove_dir_all(&dir);
}
