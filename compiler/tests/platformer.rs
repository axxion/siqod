//! 5.9c: the platformer of `examples/platformer`, a living test of the games track. Its rules (`src/game.sq`: a tile map, gravity, a jump with a
//! coyote time and a buffered press, coins, spikes, a scrolling camera) are whole numbers and have tests of their own, which `siq test` runs. The
//! headless run (`src/headless.sq`) plays the level with a bot that presses the buttons of a scripted pad (`std.input`'s test backend), draws a
//! frame of 320 by 192 pixels with `gfx.Canvas` every 240 steps and prints the state and the CRC of the pixels; `expected.txt` holds the lines, which
//! are the same on the interpreter and in a native program. The window of Windows, the page and the other systems put the same pixels on a surface.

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
    std::fs::read_to_string(common::root().join("examples/platformer/expected.txt")).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_rules_of_the_platformer_pass_their_tests() {
    let dir = common::scratch("platformer-rules");
    copy(&common::root().join("examples/platformer"), &dir);
    let o = common::siq_in(&dir, &["test", "src/game.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("8 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_headless_run_gives_the_recorded_lines_on_the_interpreter() {
    let dir = common::scratch("platformer-interp");
    copy(&common::root().join("examples/platformer"), &dir);
    let o = common::siq_in(&dir, &["run", "src/headless.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout, expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_headless_run_gives_the_recorded_lines_natively_and_writes_png_frames() {
    let dir = common::scratch("platformer-native");
    copy(&common::root().join("examples/platformer"), &dir);
    let exe = dir.join(if cfg!(windows) { "platformer.exe" } else { "platformer" });
    let o = common::siq_in(&dir, &["build", "src/headless.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), expected());
    // With a folder as argument the same run also writes its frames (the native program is quick; the interpreter's PNG encoder is not).
    let out = dir.join("frames");
    std::fs::create_dir_all(&out).unwrap();
    let ran = common::run_exe(&exe, &[&out.to_string_lossy()]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), expected());
    let png = std::fs::read(out.join("frame480.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The art of `sprites.sq` (the hero's rig and the tiles, baked by `std.art`, drawn with `std.sprite`): a native program bakes it (the interpreter would take
/// minutes) and prints the CRCs of the baked planes and of the frames, the same on every run; the plain headless run above keeps its own CRCs, the art
/// changes only the drawing.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_art_bakes_and_draws_the_recorded_frames_natively() {
    let dir = common::scratch("platformer-art");
    copy(&common::root().join("examples/platformer"), &dir);
    let exe = dir.join(if cfg!(windows) { "art.exe" } else { "art" });
    let o = common::siq_in(&dir, &["build", "src/art_headless.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let want = std::fs::read_to_string(common::root().join("examples/platformer/expected_art.txt")).unwrap().replace("\r\n", "\n");
    let out = dir.join("frames");
    std::fs::create_dir_all(&out).unwrap();
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    let ran = common::run_exe(&exe, &[&out.to_string_lossy()]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The level lit by `std.light` (`src/light_headless.sq`: a dusk, a flickering light on each torch in view, a small gold one on each coin, the frame's planes
/// lit on all cores): the CRCs of the lit frames are the recorded ones, the same on every run and with one thread as with many (the bands of a frame are
/// joined in order), and the lit frames are not the plain art frames. Native only: the interpreter would take minutes to bake the hero.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lit_level_gives_the_recorded_frames_natively_on_any_number_of_threads() {
    let dir = common::scratch("platformer-lit");
    copy(&common::root().join("examples/platformer"), &dir);
    let exe = dir.join(if cfg!(windows) { "lit.exe" } else { "lit" });
    let o = common::siq_in(&dir, &["build", "src/light_headless.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let want = std::fs::read_to_string(common::root().join("examples/platformer/expected_light.txt")).unwrap().replace("\r\n", "\n");
    let plain = std::fs::read_to_string(common::root().join("examples/platformer/expected_art.txt")).unwrap().replace("\r\n", "\n");
    let crcs = |t: &str| t.lines().filter_map(|l| l.rsplit_once(" crc ").map(|p| p.1.to_string())).collect::<Vec<_>>();
    assert_eq!(crcs(&want).len(), 4);
    assert!(crcs(&want).iter().all(|c| !crcs(&plain).contains(c)), "the lit frames are the plain art frames");
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), want);
    let mut one = std::process::Command::new(&exe);
    one.env("SIQ_THREADS", "1");
    let one = one.output().unwrap();
    assert_eq!(common::text(&one.stdout), want, "one thread");
    let out = dir.join("frames");
    std::fs::create_dir_all(&out).unwrap();
    let ran = common::run_exe(&exe, &[&out.to_string_lossy()]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each file of the package checks (the rules and the drawing are plain Siqod, with no page or window in them).
#[test]
fn the_platformer_checks_as_a_package() {
    let dir = common::scratch("platformer-check");
    copy(&common::root().join("examples/platformer"), &dir);
    for file in ["src/game.sq", "src/play.sq", "src/sfx.sq", "src/headless.sq", "src/art_headless.sq", "src/light_headless.sq", "src/hero.sq", "src/sprites.sq", "src/main.sq", "src/win_app.sq", "src/win_main.sq"] {
        let o = common::siq_in(&dir, &["check", file]);
        assert_eq!(o.status, 0, "{file}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
