//! `std.window` (5.6h1): a window on the desktop under the effect `!ui`, written in Siqod over the system's own libraries. Windows is the first
//! system, then macOS (5.6h4) and Linux (5.6h3, X11 by protocol: the tests start a private `Xvfb`, or use the display `SIQ_WINDOW_DISPLAY` names, and
//! skip with a note where there is none); the tests that make a window say so where they cannot. They need a desktop to make a window on (a logged-in session
//! or a runner's desktop): a program that is told by the system there is none prints `skipped: ...` and the test passes with a note, as the
//! browser tests do without a browser. Nothing is shown on the screen: the windows are hidden (`open_with(.., false)`), input is posted to them
//! (`PostMessageW`, so the messages take the window procedure's path like the keyboard's) and the pictures are read back from the window.
//!   - `surface.sq` puts a picture on a window and reads it back at 1:1, at 2x and letterboxed, posts keys (scan codes, the extended flag, a
//!     repeat), text with a surrogate pair, the mouse with its buttons, the wheel, a resize, a close, switches fullscreen, sets the title,
//!     and prints one line per fact (`window/expected.txt`);
//!   - `examples/snake` and `examples/breakout`, the same game source as the browser's, are played in a hidden window by a driver
//!     (`window/snake_drive.sq`, `window/breakout_drive.sq`, copied into the package as `src/drive.sq`).
//! Also here, on every system: the module is linked only for a program that writes `window.open(` or imports it (prose about "the window."
//! does not link its C calls into a page), and the examples still check.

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

/// Whether this host has a backend of `std.window` to run (the examples and the library build for the others from any host).
///
/// On macOS the tests that make windows are opt-in: set `SIQ_WINDOW_TESTS=1`. The windows are hidden (nothing is shown, no focus is taken), but a window belongs to the
/// logged-in desktop session of a person's Mac. They work from a Terminal window and over ssh while someone is logged in at the Mac (checked on macOS 27); with no
/// session the program says `skipped: no window server session` itself (`CGSessionCopyCurrentDictionary`) and the test passes with a note. The clipboard test (a private
/// pasteboard) and the pad test (software controllers) need no window and always run.
fn desktop() -> bool {
    if cfg!(target_os = "macos") {
        return std::env::var("SIQ_WINDOW_TESTS").is_ok_and(|v| v == "1");
    }
    cfg!(windows) || cfg!(target_os = "linux")
}

/// The file that posts keys and mouse events to the window on this host, as `src/post.sq` of a driver's package.
fn post_file() -> String {
    window_file(if cfg!(windows) {
        "post_windows.sq"
    } else if cfg!(target_os = "linux") {
        "post_linux.sq"
    } else {
        "post_mac.sq"
    })
}

fn window_file(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/window").join(name)).unwrap().replace("\r\n", "\n")
}

/// A package around one program with the capabilities a window test needs.
fn package(tag: &str, main: &str) -> std::path::PathBuf {
    let dir = common::scratch(tag);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"ui\", \"io\", \"env\", \"ffi\", \"unsafe\", \"time\"]\n", tag.replace('-', "_"))).unwrap();
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    dir
}

/// Builds `file` of `dir` natively and runs it; the output, or `None` (and a note) when the program found no desktop.
fn build_and_run(dir: &Path, file: &str) -> Option<String> {
    build_and_run_with(dir, file, &[])
}

/// As `build_and_run`, with more options for `siq build`.
fn build_and_run_with(dir: &Path, file: &str, flags: &[&str]) -> Option<String> {
    let exe = dir.join(if cfg!(windows) { "window_test.exe" } else { "window_test" });
    let mut args = vec!["build", file, "-o", exe.to_str().unwrap()];
    args.extend_from_slice(flags);
    let built = common::siq_in(dir, &args);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let mut cmd = std::process::Command::new(&exe);
    cmd.current_dir(dir);
    // Kept until the program is done: the server dies with its guard.
    let _server = if cfg!(target_os = "linux") {
        let Some(server) = common::x_server() else {
            eprintln!("skipped: no X server here (install Xvfb, or name a display in SIQ_WINDOW_DISPLAY)");
            return None;
        };
        cmd.env("DISPLAY", &server.display);
        if server.child.is_some() {
            cmd.env_remove("XAUTHORITY");
        }
        Some(server)
    } else {
        None
    };
    let ran = common::output_within(&mut cmd).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    if out.starts_with("skipped") {
        eprintln!("{}", out.trim());
        return None;
    }
    Some(out)
}

#[test]
fn a_window_shows_its_surface_and_answers_events() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    let (surface, expected) = if cfg!(windows) {
        ("surface.sq", "expected.txt")
    } else if cfg!(target_os = "linux") {
        ("linux_surface.sq", "expected_linux.txt")
    } else {
        ("mac_surface.sq", "expected_mac.txt")
    };
    let dir = package("window-surface", &window_file(surface));
    std::fs::write(dir.join("src/post.sq"), post_file()).unwrap();
    let Some(out) = build_and_run(&dir, "src/main.sq") else { return };
    assert_eq!(out, window_file(expected));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The macOS pointer (5.12l, `window/pointer_mac.sq`), in a hidden window: enter and leave (a tracking area; the events are given to the view as the system gives them) read as the polled
/// state of `std.input`, the pointer not locked and of the mouse's type, and the cursor's shapes (`window.set_cursor`; the system's current cursor is the one asked for). macOS only.
#[test]
fn the_macos_pointer_enters_leaves_and_shows_a_cursor() {
    if !cfg!(target_os = "macos") {
        eprintln!("skipped: the macOS pointer events are macOS-only");
        return;
    }
    if !desktop() {
        eprintln!("skipped: windows on the Mac are opt-in (SIQ_WINDOW_TESTS=1)");
        return;
    }
    let dir = package("window-pointer-mac", &window_file("pointer_mac.sq"));
    std::fs::write(dir.join("src/post.sq"), post_file()).unwrap();
    let Some(out) = build_and_run(&dir, "src/main.sq") else { return };
    assert_eq!(out, window_file("pointer_mac_expected.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a game needs of the Windows desktop (`window/native.sq`): the clipboard (a text of two lines with an accent and an emoji, the old text put back; a clipboard that
/// holds something that is not text is left alone), a surface that follows the client area's device pixels and is read back 1:1 at the display's scale and after a
/// `WM_DPICHANGED` to 150%, and in fullscreen, the cursor held in the window (`ClipCursor`, moves as deltas), and fingers by `WM_POINTER*` messages. Windows only.
#[test]
fn a_window_gives_a_game_the_desktop() {
    if !cfg!(windows) {
        eprintln!("skipped: the clipboard, the cursor lock and the pointer messages are Windows-only so far");
        return;
    }
    let dir = package("window-native", &window_file("native.sq"));
    let Some(out) = build_and_run(&dir, "src/main.sq") else { return };
    let want = window_file("native_expected.txt");
    if out.starts_with("clipboard skipped") {
        // The person's clipboard holds an image or files: not overwritten.
        eprintln!("note: the clipboard holds something that is not text, so its part was skipped");
        let skip = |t: &str| t.lines().filter(|l| !l.starts_with("clipboard")).collect::<Vec<_>>().join("\n");
        assert_eq!(skip(&out), skip(&want));
    } else {
        assert_eq!(out, want);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The X11 clipboard (5.12n, `window/clip_linux.sq`): one program owns `CLIPBOARD` and a second one, another client of the same private `Xvfb`, reads it: a text that fits one
/// request, then 988,889 bytes that go in pieces (INCR), then the reader takes the clipboard over, reads its own text and an empty one, and nobody owns `PRIMARY`. Both ends are
/// ours, so this shows that the protocol is kept between two processes, not that every other toolkit reads it (that is the person's check). Linux only.
#[cfg(target_os = "linux")]
#[test]
fn the_x11_clipboard_is_shared_between_two_clients() {
    use std::io::BufRead;
    let dir = package("window-clip", &window_file("clip_linux.sq"));
    let exe = dir.join("clip_linux");
    let built = common::siq_in(&dir, &["build", "src/main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let Some(server) = common::x_server() else {
        eprintln!("skipped: no X server here (install Xvfb, or name a display in SIQ_WINDOW_DISPLAY)");
        return;
    };
    for (kind, bytes) in [("small", 30), ("big", 988889)] {
        let mut owner = std::process::Command::new(&exe);
        owner.args(["owner", kind]).current_dir(&dir).env("DISPLAY", &server.display).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        if server.child.is_some() {
            owner.env_remove("XAUTHORITY");
        }
        let mut owner = owner.spawn().unwrap();
        let mut first = String::new();
        std::io::BufReader::new(owner.stdout.take().unwrap()).read_line(&mut first).unwrap();
        let mut reader = std::process::Command::new(&exe);
        reader.args(["reader", kind]).current_dir(&dir).env("DISPLAY", &server.display);
        if server.child.is_some() {
            reader.env_remove("XAUTHORITY");
        }
        let ran = common::output_within(&mut reader).unwrap();
        let _ = owner.kill();
        let _ = owner.wait();
        let out = common::text(&ran.stdout);
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
        assert_eq!(first, format!("owned yes bytes {bytes}\n"));
        assert_eq!(out, format!("read {kind} yes bytes {bytes}\nprimary empty yes\ntake over yes\nown text back yes\nempty text yes\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The macOS clipboard (5.12n, `window/clip_mac.sq`): `NSPasteboard` through the Objective-C runtime, tried on a private named pasteboard (`window.pasteboard_text(name)`) so that the
/// person's clipboard is never read or changed (the general pasteboard runs the same code with the empty name). It needs no window, so it runs over ssh too: one process sets and reads
/// texts (two lines with an accent and an emoji, 988,889 bytes, an empty text, `"\r\n"` ends), then one process puts a text and ends and a second reads it (the text outlives its owner:
/// the pasteboard server keeps it). macOS only.
#[cfg(target_os = "macos")]
#[test]
fn the_macos_pasteboard_keeps_text_between_processes() {
    let dir = package("window-clip-mac", &window_file("clip_mac.sq"));
    let exe = dir.join("clip_mac");
    let built = common::siq_in(&dir, &["build", "src/main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let name = format!("siqod.test.clip.{}", std::process::id());
    let run = |mode: &str| {
        let mut cmd = std::process::Command::new(&exe);
        cmd.args([mode, &name]).current_dir(&dir);
        let ran = common::output_within(&mut cmd).unwrap();
        let out = common::text(&ran.stdout);
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
        out
    };
    assert_eq!(run("roundtrip"), window_file("clip_mac_expected.txt"));
    assert_eq!(run("put"), "put yes\n");
    assert_eq!(run("get"), "get yes\n");
    // The roundtrip dropped its pasteboard, so a second one starts from an empty one again.
    assert_eq!(run("roundtrip"), window_file("clip_mac_expected.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `window.attach_pointers` (5.12l, 5.12m, `window/pointers.sq`): the mouse by posted messages and two fingers by `WM_POINTER*`, read as the polled state of
/// `std.input` (a press, a release with its delta, the wheel, two touches and their gesture, the taps, a lost focus letting everything go). Windows only.
#[test]
fn a_window_feeds_the_polled_pointer_state() {
    if !cfg!(windows) {
        eprintln!("skipped: the window's pointer state is tested with Windows messages here (the other systems post other events)");
        return;
    }
    let dir = package("window-pointers", &window_file("pointers.sq"));
    let Some(out) = build_and_run(&dir, "src/main.sq") else { return };
    assert_eq!(out, window_file("pointers_expected.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A window opened, run for some frames and closed leaves no object alive: the program is built with `--check-leaks` (it exits with 102 and `memory leaked`
/// otherwise). Found with a bare window and an empty loop: the block of state was never freed, and `open` made the scheduler of tasks (`sys_pin_main`) that
/// nothing ended.
#[test]
fn a_window_that_was_closed_leaves_nothing_alive() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    let dir = package("window-leaks", &window_file("leaks.sq"));
    let Some(out) = build_and_run_with(&dir, "src/main.sq", &["--check-leaks"]) else { return };
    assert_eq!(out, "frames 3 status 0 open false\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A window that is opened and closed without a frame loop leaves nothing alive (`--check-leaks`): `close()` outside
/// the loop tears the window and the module's state down.
#[test]
fn a_window_closed_without_a_loop_leaves_nothing_alive() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    let dir = package("window-closed", &window_file("closed.sq"));
    let Some(out) = build_and_run_with(&dir, "src/main.sq", &["--check-leaks"]) else { return };
    assert_eq!(out, "open false handle true
");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window's state is in a word of the running program of its own: `time.now()` after `open` reads the clock, and `with time = time.fixed(..)`
/// still replaces it (the word was `time`'s once, and the clock read the window's address).
#[test]
fn a_window_and_the_clock_do_not_share_a_word() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    let dir = package("window-time", &window_file("with_time.sq"));
    let Some(out) = build_and_run(&dir, "src/main.sq") else { return };
    assert_eq!(out, "real clock moves true\nreplaced clock true\nreal clock again true\nwindow open true handle true\nwindow closed true\n");
    let _ = std::fs::remove_dir_all(&dir);
}

fn play(example: &str, driver: &str, want: &[&str]) {
    let dir = common::scratch(&format!("window-{example}"));
    copy(&common::root().join("examples").join(example), &dir);
    std::fs::write(dir.join("src/drive.sq"), window_file(driver)).unwrap();
    std::fs::write(dir.join("src/post.sq"), post_file()).unwrap();
    let Some(out) = build_and_run(&dir, "src/drive.sq") else { return };
    let got: Vec<&str> = out.lines().collect();
    assert_eq!(got, want, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn snake_plays_in_a_window() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    play("snake", "snake_drive.sq", &["ok title", "ok start", "ok right", "ok down", "ok paused", "done"]);
}

#[test]
fn breakout_plays_in_a_window() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    play("breakout", "breakout_drive.sq", &["ok title", "ok serve", "ok mouse", "ok arrow", "ok launch", "ok brick", "ok paused", "ok resumed", "picture true", "done"]);
}

#[test]
fn the_platformer_plays_in_a_window() {
    if !desktop() {
        eprintln!("skipped: no desktop session here (std.window has Windows, macOS and Linux (X11) backends so far; on a Mac run tests/window/mac_verify.sh in Terminal)");
        return;
    }
    play("platformer", "platformer_drive.sq", &["ok picture", "ok run", "ok jump", "ok stop", "done"]);
}

/// The window's calls into the system are linked for a program that names the module, not for a page that mentions "the window.".
#[test]
fn the_module_is_linked_when_named_and_not_for_prose() {
    // Written as `window.open(` with no import: the compiler brings `std.window` (and the program checks under `!ui`).
    let src = "fn main() !ui {\n    let _w = window.open(\"t\", 10, 10)\n}\n";
    let dir = common::program("window-auto.sq", src);
    let o = common::siq_in(&dir, &["check", "window-auto.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // A comment that ends a sentence with the word does not: a wasm module has no C calls and would refuse them.
    let prose = "// Close the window.\nfn main() {\n    print(\"the window.\")\n}\n";
    let dir = common::program("window-prose.sq", prose);
    let out = dir.join("prose.wasm");
    let o = common::siq_in(&dir, &["build", "window-prose.sq", "--target", "wasm", "-o", out.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
}

/// A dependency cannot open a window unless its entry in `[deps]` grants `ui`.
#[test]
fn a_dependency_needs_the_ui_capability_to_open_a_window() {
    let root = common::scratch("window-caps");
    std::fs::create_dir_all(root.join("app/src")).unwrap();
    std::fs::create_dir_all(root.join("lib/src")).unwrap();
    std::fs::write(root.join("lib/siq.toml"), "[package]
name = \"lib\"
version = \"0.1.0\"
edition = \"2027\"
").unwrap();
    std::fs::write(root.join("lib/src/lib.sq"), "use std.window

pub fn show() !ui {
    let _w = window.open(\"t\", 10, 10)
}
").unwrap();
    std::fs::write(root.join("app/src/main.sq"), "use lib

fn main() !ui {
    lib.show()
}
").unwrap();
    let manifest = |caps: &str| format!("[package]
name = \"app\"
version = \"0.1.0\"
edition = \"2027\"

[caps]
allow = [\"ui\"]

[deps]
lib = {{ path = \"../lib\", caps = [{caps}] }}
");
    let app = root.join("app");
    std::fs::write(app.join("siq.toml"), manifest("")).unwrap();
    let denied = common::siq_in(&app, &["check"]);
    assert_ne!(denied.status, 0, "{}{}", denied.stdout, denied.stderr);
    assert!(denied.stderr.contains("E0214") || denied.stdout.contains("E0214"), "{}{}", denied.stdout, denied.stderr);
    std::fs::write(app.join("siq.toml"), manifest("\"ui\"")).unwrap();
    let locked = common::siq_in(&app, &["lock", "--accept-caps"]);
    assert_eq!(locked.status, 0, "{}{}", locked.stdout, locked.stderr);
    let granted = common::siq_in(&app, &["check"]);
    assert_eq!(granted.status, 0, "{}{}", granted.stdout, granted.stderr);
    let _ = std::fs::remove_dir_all(&root);
}

/// The rule that makes a foreign call in `std.window` count as `!ui` is the library module's alone: a package module that happens to be called
/// `window` still needs `!ffi` and `!unsafe` for its own C calls (and its package the capabilities).
#[test]
fn a_package_module_called_window_gets_no_special_effects() {
    let root = common::scratch("window-name");
    std::fs::create_dir_all(root.join("app/src")).unwrap();
    std::fs::create_dir_all(root.join("lib/src")).unwrap();
    std::fs::write(root.join("lib/siq.toml"), "[package]\nname = \"lib\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(root.join("lib/src/window.sq"), "@link(\"user32\")\nextern \"c\" {\n    fn GetDC(h: Ptr[U8]) -> Ptr[U8]\n}\n\npub fn f() !ui {\n    unsafe {\n        let _d = GetDC(Ptr.null())\n    }\n}\n").unwrap();
    std::fs::write(root.join("lib/src/lib.sq"), "pub use window\n").unwrap();
    std::fs::write(root.join("app/src/main.sq"), "use lib.window\n\nfn main() !ui {\n    window.f()\n}\n").unwrap();
    std::fs::write(root.join("app/siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"ui\"]\n\n[deps]\nlib = { path = \"../lib\", caps = [\"ui\"] }\n").unwrap();
    let o = common::siq_in(&root.join("app"), &["check"]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("E0214") && o.stderr.contains("E0440"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&root);
}

/// The examples are one game source for the page and the window: every file checks, and the page's program builds for wasm.
#[test]
fn the_examples_check_for_the_page_and_the_window() {
    for example in ["snake", "breakout"] {
        let dir = common::scratch(&format!("window-check-{example}"));
        copy(&common::root().join("examples").join(example), &dir);
        for file in ["src/game.sq", "src/sfx.sq", "src/main.sq", "src/win_app.sq", "src/win_main.sq"] {
            let o = common::siq_in(&dir, &["check", file]);
            assert_eq!(o.status, 0, "{example} {file}: {}{}", o.stdout, o.stderr);
        }
        let out = dir.join("page.wasm");
        let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "--web", "-o", out.to_str().unwrap()]);
        assert_eq!(o.status, 0, "{example}: {}", o.stderr);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// `examples/audio_test` (sound and a pad, by ear and by hand) checks everywhere and builds natively on Windows.
#[test]
fn the_audio_test_example_checks_and_builds() {
    let dir = common::scratch("window-audio-test");
    copy(&common::root().join("examples/audio_test"), &dir);
    let o = common::siq_in(&dir, &["check", "src/win_main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    if cfg!(windows) {
        let exe = dir.join("audio_test.exe");
        let o = common::siq_in(&dir, &["build", "src/win_main.sq", "-o", exe.to_str().unwrap()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// One entry file for every desktop system (5.6h4): the library picks the backend of the build's target when the program is lowered, so the
/// examples build for Windows, macOS and Linux from any host, each output has the calls of its own system's backend and none of the other's
/// (a Linux program has no window code: `open` answers `err`).
#[test]
fn the_examples_build_for_every_desktop_target_with_their_own_backend() {
    for example in ["snake", "breakout"] {
        let dir = common::scratch(&format!("window-targets-{example}"));
        copy(&common::root().join("examples").join(example), &dir);
        for (target, windows, mac, linux) in [("windows", true, false, false), ("macos", false, true, false), ("linux", false, false, true), ("linux-arm64", false, false, true)] {
            let out = dir.join(format!("out-{target}"));
            let o = common::siq_in(&dir, &["build", "src/win_main.sq", "--target", target, "-o", out.to_str().unwrap()]);
            assert_eq!(o.status, 0, "{example} {target}: {}{}", o.stdout, o.stderr);
            let bytes = std::fs::read(&out).unwrap();
            assert_eq!(contains(&bytes, "user32") && contains(&bytes, "CreateWindowExW"), windows, "{example} {target}: the Windows backend");
            assert_eq!(contains(&bytes, "objc_msgSend") && contains(&bytes, "AppKit"), mac, "{example} {target}: the macOS backend");
            assert_eq!(contains(&bytes, "MIT-MAGIC-COOKIE-1") && contains(&bytes, "WM_DELETE_WINDOW"), linux, "{example} {target}: the X11 backend");
            assert!(windows || !contains(&bytes, "user32"), "{example} {target}: user32");
            assert!(mac || !contains(&bytes, "objc_msgSend"), "{example} {target}: objc");
            assert!(windows || !(contains(&bytes, "ole32") || contains(&bytes, "xinput1_4") || contains(&bytes, "avrt") || contains(&bytes, "kernel32")), "{example} {target}: the Windows sound and pad backends");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
