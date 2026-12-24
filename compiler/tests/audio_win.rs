//! `std.audio_win` (5.9a1): the mixer of `std.audio` played through WASAPI on Windows, under the effect `!audio`. The test program
//! (`audio_win/stream.sq`) plays a scripted mix through the real stream and checks what the stream says about itself (the engine asks
//! for blocks, the frames handed over follow the clock, a playing mix has a peak in the buffer, a silent one does not, the latency
//! is under 40 ms, `play` from this thread while the audio thread pulls, close and open again); hearing it is the user's check. A machine
//! with no audio output (a CI runner, a session without an endpoint) makes the program print `skipped: ...` and the test passes with a note.
//! Everywhere: the module checks, and its calls count as `!audio` to a program (not `!ffi !unsafe`).

mod common;

use std::path::Path;

/// A package around `main` with the capabilities the program needs.
fn package(tag: &str, main: &str) -> std::path::PathBuf {
    let dir = common::scratch(tag);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"audio\", \"io\", \"time\"]\n", tag.replace('-', "_"))).unwrap();
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    dir
}

fn stream_program() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/audio_win/stream.sq")).unwrap().replace("\r\n", "\n")
}

fn build(dir: &Path, exe: &Path) {
    let built = common::siq_in(dir, &["build", "src/main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(built.status, 0, "{}", built.stderr);
}

#[cfg(windows)]
#[test]
fn a_scripted_mix_plays_through_wasapi() {
    let dir = package("wasapi-stream", &stream_program());
    let exe = dir.join("stream.exe");
    build(&dir, &exe);
    let ran = common::output_within(&mut std::process::Command::new(&exe).current_dir(&dir)).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    if out.starts_with("skipped") {
        eprintln!("{}", out.trim());
        return;
    }
    let want = [
        "live",
        "latency under 40 ms: true",
        "engine asks: true",
        "frames follow the clock: true",
        "silent mix has no peak: true",
        "the mix reaches the buffer: true",
        "voices are playing: true",
        "frames kept growing: true",
        "the device took them: true",
        "padding inside the buffer: true",
        "voices ended: true",
        "no voices left after a burst: true",
        "closed: true",
        "closed stream is still: true",
        "opens again: true",
        "and plays: true",
        "done",
    ];
    assert_eq!(out.lines().collect::<Vec<_>>(), want, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(not(windows))]
#[test]
fn a_scripted_mix_plays_through_wasapi() {
    eprintln!("skipped: std.audio_win is the Windows backend (5.9a1); macOS, Linux, Android and iOS follow in 5.9a2 to 5.9a5");
}

/// On every system: a program that uses the module checks under `!audio` alone (the foreign calls inside are the module's), and the package
/// needs `audio` in its capabilities.
#[test]
fn the_module_checks_under_the_audio_effect_alone() {
    let dir = package("wasapi-check", &stream_program());
    let o = common::siq_in(&dir, &["check", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // The effect is `audio`, nothing else: a `main` that does not list it is refused for that effect (not for `ffi` or `unsafe`).
    let without = "use std.audio_win\n\npub fn beep() !io {\n    let a = audio_win.start()\n    let _v = a.tone(440.0, 0.1)\n}\n";
    std::fs::write(dir.join("src/main.sq"), without).unwrap();
    let o = common::siq_in(&dir, &["check", "src/main.sq"]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("E0440") && o.stderr.contains("audio") && !o.stderr.contains("ffi"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dependency cannot make sound unless its entry grants `audio`.
#[test]
fn a_dependency_needs_the_audio_capability() {
    let root = common::scratch("audio-win-caps");
    std::fs::create_dir_all(root.join("app/src")).unwrap();
    std::fs::create_dir_all(root.join("lib/src")).unwrap();
    std::fs::write(root.join("lib/siq.toml"), "[package]\nname = \"lib\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(root.join("lib/src/lib.sq"), "use std.audio_win\n\npub fn beep() !audio {\n    let a = audio_win.start()\n    let _v = a.tone(440.0, 0.1)\n}\n").unwrap();
    std::fs::write(root.join("app/src/main.sq"), "use lib\n\nfn main() !audio {\n    lib.beep()\n}\n").unwrap();
    let manifest = |caps: &str| format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"audio\", \"io\"]\n\n[deps]\nlib = {{ path = \"../lib\", caps = [{caps}] }}\n");
    let app = root.join("app");
    std::fs::write(app.join("siq.toml"), manifest("")).unwrap();
    let denied = common::siq_in(&app, &["check"]);
    assert_ne!(denied.status, 0, "{}{}", denied.stdout, denied.stderr);
    assert!(denied.stderr.contains("E0214") || denied.stdout.contains("E0214"), "{}{}", denied.stdout, denied.stderr);
    std::fs::write(app.join("siq.toml"), manifest("\"audio\"")).unwrap();
    let locked = common::siq_in(&app, &["lock", "--accept-caps"]);
    assert_eq!(locked.status, 0, "{}{}", locked.stdout, locked.stderr);
    let granted = common::siq_in(&app, &["check"]);
    assert_eq!(granted.status, 0, "{}{}", granted.stdout, granted.stderr);
    let _ = std::fs::remove_dir_all(&root);
}
