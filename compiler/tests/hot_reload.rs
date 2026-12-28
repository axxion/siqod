//! Hot reload of a running game (5.12w, C14, `siq topic hotreload`):
//!
//! - `asset_fs.Live` and `asset_fs.Reload` (the unit tests are in `compiler/std/asset_fs.sq`);
//! - `siq run --watch`: a program that rewrites its own source ends with the status 75, the tool builds again, and the new program goes on from the state the old one kept;
//!   a build that fails is printed and the tool waits; the same program on the interpreter (no tool) runs as it is;
//! - the live files of `examples/hotreload` on the disk, and its window (hidden, where a display is there).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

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

fn exe_in(dir: &Path, name: &str) -> PathBuf {
    dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() })
}

fn demo(name: &str) -> PathBuf {
    let dir = common::scratch(name);
    copy(&common::root().join("examples/hotreload"), &dir);
    dir
}

/// The program on the interpreter with no tool: the reload is inactive, the program runs as written and says so.
#[test]
fn without_the_tool_the_program_runs_as_it_is() {
    let dir = demo("hotreload-plain");
    let o = common::siq_in(&dir, &["run", "--", "--frames", "8", "--edit-self"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    // the source was rewritten (the program does it itself), nothing took notice: it ends at its own frame 8 with its old code
    assert_eq!(
        o.stdout,
        "start v1 frame 0 x 0 score 0 colour 40 80 160\nedited the source at frame 5\nend v1 frame 8 x 24 score 8\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The live files: a file rewritten while the program runs is read again under its name (version 2), a file saved with the same bytes is not, and a bad one is refused.
#[test]
fn live_files_are_read_again_without_a_restart() {
    let dir = demo("hotreload-live");
    let o = common::siq_in(&dir, &["run", "--", "--frames", "8", "--edit-color"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(
        o.stdout,
        "start v1 frame 0 x 0 score 0 colour 40 80 160\nreloaded color (version 2) at frame 3; colour 200 100 50\nend v1 frame 8 x 24 score 8\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq run --watch`: the program changes its own source at frame 5, notices at frame 6, keeps its state and ends with 75; the tool builds the new source and the program starts again at frame 6.
#[test]
fn run_watch_builds_again_and_the_state_goes_on() {
    let dir = demo("hotreload-code");
    let o = common::siq_in(&dir, &["run", "--watch", "--interval", "50", "--max-runs", "5", "--", "--frames", "40", "--edit-self", "--edit-color"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(
        o.stdout,
        "start v1 frame 0 x 0 score 0 colour 40 80 160\n\
         reloaded color (version 2) at frame 3; colour 200 100 50\n\
         edited the source at frame 5\n\
         the code changed at frame 6: keeping the state\n\
         watch: run 1: status 75\n\
         watch: the code changed; building again\n\
         start v2 frame 6 x 18 score 6 colour 200 100 50\n\
         end v2 frame 40 x 120 score 40\n\
         watch: run 2: status 0\n"
    );
    let app = std::fs::read_to_string(dir.join("src/app.sq")).unwrap();
    assert!(app.contains("\"v2\""), "{app}");
    // nothing is left behind: no executable, no marker, no state
    assert!(!exe_in(&dir.join("target"), "siq-run-watch").exists());
    assert!(!dir.join("target/siq-reload/watch").exists());
    assert!(!dir.join("target/siq-reload/state.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A change that does not build: the tool prints the errors and waits for the next save instead of ending or running the old program again.
#[test]
fn run_watch_waits_after_a_build_that_fails() {
    let dir = demo("hotreload-broken");
    let o = common::siq_in(&dir, &["run", "--watch", "--interval", "50", "--for", "3", "--", "--frames", "40", "--break-self"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("watch: run 1: status 75\n"), "{}", o.stdout);
    assert!(o.stdout.contains("watch: run 2: the build failed; fix the source and save it\n"), "{}", o.stdout);
    assert!(o.stdout.contains("watch: stopped after 3 seconds\n"), "{}", o.stdout);
    assert!(!o.stdout.contains("start v1 frame 6"), "the old program ran again: {}", o.stdout);
    assert!(o.stderr.contains("error"), "the build errors are printed: {}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The options of the tool are checked, and `--watch` after `--` is the program's.
#[test]
fn run_watch_checks_its_options() {
    let dir = demo("hotreload-opts");
    let o = common::siq_in(&dir, &["run", "--watch", "--interval", "5"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("`--interval` is a number of milliseconds (10 or more), not `5`"), "{}", o.stderr);
    let o = common::siq_in(&dir, &["run", "--watch", "--bogus"]);
    assert_eq!(o.status, 2);
    assert!(o.stderr.contains("unknown option `--bogus`"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window demo reloads its files: the hidden window rewrites `color.txt` at frame 3 and says which file it read again (where a display is there).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_window_demo_reloads_its_files() {
    // Windows, and the Mac when asked for (`SIQ_WINDOW_TESTS=1`: the window is hidden, but it belongs to the logged-in session; with none the program says `no window`).
    if !cfg!(windows) && !(cfg!(target_os = "macos") && std::env::var("SIQ_WINDOW_TESTS").is_ok_and(|v| v == "1")) {
        eprintln!("skipped: the demo with a window is run on Windows, and on macOS with SIQ_WINDOW_TESTS=1");
        return;
    }
    let dir = demo("hotreload-window");
    let win = exe_in(&dir, "hotreload");
    let o = common::siq_in(&dir, &["build", "src/win_main.sq", "-o", &win.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let ran = common::output_within(Command::new(&win).current_dir(&dir).args(["--hidden", "--frames", "20", "--edit-color"])).unwrap();
    let text = common::text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&ran.stderr));
    assert!(text.starts_with("no window") || text == "frame 20 colour 200 100 50 sprite yes; reloaded color v2\n", "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
