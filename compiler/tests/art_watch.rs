//! Hot reload for art (5.11k1, `siq topic arttools`):
//!
//! - `asset_fs.Watcher` on real files: size and modification time first, then a hash, so that the same bytes saved again are no change; the same lines natively
//!   and on the interpreter (which has no times and hashes every look). The fake clock and the memory file system are in the tests of `std/asset_fs.sq`.
//! - `siq art shot --watch` builds and runs `examples/art/shot_scene`, runs it again when a data file or the program's source changes, and ends after `--max-runs`.
//! - the window demo `examples/art/village_win` bakes only the building whose colour changed in `palette.txt` (a native program with no window checks the
//!   pictures; the hidden window itself is run where a display is there).

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

fn std_dir() -> String {
    common::root().join("compiler/std").to_string_lossy().to_string()
}

fn exe_in(dir: &Path, name: &str) -> PathBuf {
    dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() })
}

const WATCH_PROGRAM: &str = r#"
use std.io
use std.fs
use std.time
use std.asset_fs

fn pause() !time {
    time.sleep(time.Duration.from_millis(60))
}
pub fn main() !io !fs !time {
    let _a = fs.create_dir("art")
    fs.write_text("art/a.txt", "one").unwrap()
    fs.write_text("art/b.sq", "b").unwrap()
    var w = asset_fs.Watcher.new(0).watch("a", "art/a.txt").watch_dir("scripts", "art", ".sq")
    w.prime()
    io.print("idle: {w.poll(0)}")
    pause()
    fs.write_text("art/a.txt", "one").unwrap()
    io.print("same bytes: {w.poll(1)}")
    pause()
    fs.write_text("art/a.txt", "two").unwrap()
    io.print("same size, other bytes: {w.poll(2)} {w.changed_files()}")
    fs.write_text("art/a.txt", "three").unwrap()
    io.print("other size: {w.poll(3)}")
    fs.write_text("art/b.sq", "bb").unwrap()
    fs.write_text("art/c.sq", "c").unwrap()
    io.print("directory: {w.poll(4)} {w.changed_files()}")
    fs.remove("art/c.sq").unwrap()
    io.print("removed: {w.poll(5)} {w.changed_files()}")
    io.print("idle again: {w.poll(6)}")
    var s = asset_fs.Watcher.new(1000).watch("a", "art/a.txt")
    s.prime()
    pause()
    fs.write_text("art/a.txt", "four!").unwrap()
    io.print("first look is at once: {s.poll(10)}")
    fs.write_text("art/a.txt", "five!!").unwrap()
    io.print("before the interval: {s.poll(500)}")
    io.print("at the interval: {s.poll(1010)}")
}
"#;

const WATCH_WANT: &str = "idle: []\n\
same bytes: []\n\
same size, other bytes: [\"a\"] [\"art/a.txt\"]\n\
other size: [\"a\"]\n\
directory: [\"scripts\"] [\"art/b.sq\", \"art/c.sq\"]\n\
removed: [\"scripts\"] [\"art/c.sq\"]\n\
idle again: []\n\
first look is at once: [\"a\"]\n\
before the interval: []\n\
at the interval: [\"a\"]\n";

/// `asset_fs.Watcher` on real files: the same lines on the interpreter (no modification time there: every look hashes) and natively (size and time first).
#[test]
fn the_watcher_follows_files_on_the_disk() {
    let dir = common::scratch("art-watcher");
    std::fs::write(dir.join("w.sq"), WATCH_PROGRAM).unwrap();
    let i = common::siq_in(&dir, &["run", "w.sq", "--std", &std_dir()]);
    assert_eq!((i.status, i.stderr.as_str()), (0, ""), "{}", i.stdout);
    assert_eq!(i.stdout, WATCH_WANT, "interpreter");
    let _ = std::fs::remove_dir_all(dir.join("art"));
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = exe_in(&dir, "w");
        let o = common::siq_in(&dir, &["build", "w.sq", "-o", &exe.to_string_lossy(), "--std", &std_dir()]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let ran = common::output_within(Command::new(&exe).current_dir(&dir)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
        assert_eq!(common::text(&ran.stdout), WATCH_WANT, "native");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

struct KillOnDrop(std::process::Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Waits until the log of the watch holds `needle` (the test fails when the watch has ended without it, and after 900 s; the watch is killed then).
fn wait_for(child: &mut KillOnDrop, log: &Path, needle: &str) -> String {
    let start = std::time::Instant::now();
    loop {
        let text = common::text(&std::fs::read(log).unwrap_or_default());
        if text.contains(needle) {
            return text;
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            panic!("the watch ended ({status}) before `{needle}`:\n{text}");
        }
        assert!(start.elapsed().as_secs() < 900, "no `{needle}` after 900 s:\n{text}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// `siq art shot --watch`: a first run builds and runs; a change of a data file runs again (no build; the object is baked again because the digest of the file is in its key);
/// a file saved with the same bytes is no change; a change of the program's source builds and runs again; `--max-runs 3` ends it with the status of the last run.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn art_shot_watch_runs_again_when_a_file_changes() {
    let dir = common::scratch("art-watch");
    copy(&common::root().join("examples/art/shot_scene"), &dir);
    std::fs::write(dir.join("mats.txt"), "# the anvil\n3 0.9 0.2 0.2\n").unwrap();
    let log = dir.join("watch.log");
    let child = Command::new(common::siq())
        .current_dir(&dir)
        .args(["art", "shot", "src/shot_scene.sq", "--object", "anvil", "--out", "a.png", "--watch", "--interval", "100", "--max-runs", "3", "--watch-file", "mats.txt", "--", "--materials", "mats.txt"])
        .stdout(std::fs::File::create(&log).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut child = KillOnDrop(child);
    let t = wait_for(&mut child, &log, "watch: run 1: status 0");
    assert!(t.starts_with("shot anvil dir 0 level 0 pixel ") && t.contains("(baked) -> a.png"), "{t}");
    let first = std::fs::read(dir.join("a.png")).unwrap();
    // other colours in the data file: the program runs again with no build, the object is baked again (its key has the digest of the file), the picture changes
    std::fs::write(dir.join("mats.txt"), "# the anvil\n3 0.2 0.9 0.2\n").unwrap();
    let t = wait_for(&mut child, &log, "watch: run 2: status 0");
    assert!(t.contains("watch: changed mats.txt\n"), "{t}");
    assert!(t.matches("(baked)").count() == 2 && t.matches("(cache hit)").count() == 0, "{t}");
    let second = std::fs::read(dir.join("a.png")).unwrap();
    assert!(first != second, "the colours did not change the picture");
    // the same bytes saved again are no change: no third run in a while
    std::fs::write(dir.join("mats.txt"), "# the anvil\n3 0.2 0.9 0.2\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!common::text(&std::fs::read(&log).unwrap()).contains("run 3"), "a file saved with the same bytes ran the program");
    // the source of the program: built and run again
    let forge = dir.join("src/forge.sq");
    let mut src = std::fs::read(&forge).unwrap();
    src.extend(b"// a change of the source\n");
    std::fs::write(&forge, &src).unwrap();
    let t = wait_for(&mut child, &log, "watch: run 3: status 0");
    assert!(t.contains("src/forge.sq\n"), "{t}");
    let status = child.0.wait().unwrap();
    assert_eq!(status.code(), Some(0), "{t}");
    assert_eq!(t.matches("watch: run ").count(), 3, "{t}");
    assert!(std::fs::read(dir.join("a.png")).unwrap() == second, "a comment in the source changed the picture");
    assert!(!exe_in(&dir.join("target"), "siq-art-shot").exists(), "the executable is left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq art bench --watch` (5.11k2): the stage program is built and timed, timed again (no build) when a `--watch-file` file changes, built and timed again when its source changes,
/// and a file saved with the same bytes runs nothing; `--max-runs 3` ends it with status 0 and no executable left. The wait itself (its clock and its look) is tested with a fake
/// clock and a memory file system in `selfhost/src/arttool.sq` (`siq test` in `selfhost`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn art_bench_watch_times_again_when_a_file_changes() {
    let dir = common::scratch("art-bench-watch");
    std::fs::create_dir_all(dir.join("bench/art")).unwrap();
    std::fs::copy(common::root().join("bench/art/stages.sq"), dir.join("bench/art/stages.sq")).unwrap();
    std::fs::write(dir.join("note.txt"), "one").unwrap();
    let log = dir.join("watch.log");
    let child = Command::new(common::siq())
        .current_dir(&dir)
        .args(["art", "bench", "bench/art/stages.sq", "--filter", "field", "--millis", "20", "--watch", "--interval", "100", "--max-runs", "3", "--watch-file", "note.txt"])
        .stdout(std::fs::File::create(&log).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut child = KillOnDrop(child);
    let t = wait_for(&mut child, &log, "watch: run 1: status 0");
    assert!(t.starts_with("field: 4096 distances: ") && t.contains(" ns/op (min "), "{t}");
    // a data file: timed again with no build
    std::fs::write(dir.join("note.txt"), "two").unwrap();
    let t = wait_for(&mut child, &log, "watch: run 2: status 0");
    assert!(t.contains("watch: changed note.txt\n"), "{t}");
    assert_eq!(t.matches("field: 4096 distances: ").count(), 2, "{t}");
    // the same bytes again are no change
    std::fs::write(dir.join("note.txt"), "two").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!common::text(&std::fs::read(&log).unwrap()).contains("run 3"), "a file saved with the same bytes ran the program");
    // the source: built and timed again
    let src = dir.join("bench/art/stages.sq");
    let mut text = std::fs::read(&src).unwrap();
    text.extend(b"// a change of the source\n");
    std::fs::write(&src, &text).unwrap();
    let t = wait_for(&mut child, &log, "watch: run 3: status 0");
    assert!(t.contains("watch: changed bench/art/stages.sq\n"), "{t}");
    let status = child.0.wait().unwrap();
    assert_eq!(status.code(), Some(0), "{t}");
    assert_eq!(t.matches("field: 4096 distances: ").count(), 3, "{t}");
    assert!(!exe_in(&dir.join("target"), "siq-art-bench").exists(), "the executable is left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn art_shot_watch_refuses_what_it_cannot_do() {
    let dir = common::scratch("art-watch-bad");
    copy(&common::root().join("examples/art/shot_scene"), &dir);
    let a = common::siq_in(&dir, &["art", "shot", "src/shot_scene.sq", "--max-runs", "2"]);
    assert_eq!(a.status, 2, "{}{}", a.stdout, a.stderr);
    assert!(a.stderr.contains("`--watch-file`, `--max-runs` and `--for` are for `--watch`"), "{}", a.stderr);
    let b = common::siq_in(&dir, &["art", "shot", "src/shot_scene.sq", "--watch", "--interval", "5"]);
    assert_eq!(b.status, 2);
    assert!(b.stderr.contains("`--interval` is a number of milliseconds (10 or more), not `5`"), "{}", b.stderr);
    let c = common::siq_in(&dir, &["art", "shot", "src/shot_scene.sq", "--watch", "--max-runs", "many"]);
    assert_eq!(c.status, 2);
    assert!(c.stderr.contains("`--max-runs` is a number of runs, not `many`"), "{}", c.stderr);
    let d = common::siq_in(&dir, &["art", "shot", "src/shot_scene.sq", "--materials", "m.txt"]);
    assert_eq!(d.status, 2);
    assert!(!dir.join("target").exists(), "nothing is built for a bad command");
    // the refusals of bench are made after its `target` directory is (nothing is built)
    let f = common::siq_in(&dir, &["art", "bench", "src/shot_scene.sq", "--for", "3"]);
    assert_eq!(f.status, 2, "{}{}", f.stdout, f.stderr);
    assert!(f.stderr.contains("`--watch-file`, `--max-runs` and `--for` are for `--watch`"), "{}", f.stderr);
    let g = common::siq_in(&dir, &["art", "bench", "src/shot_scene.sq", "--watch", "--interval", "5"]);
    assert_eq!(g.status, 2);
    assert!(g.stderr.contains("`--interval` is a number of milliseconds (10 or more), not `5`"), "{}", g.stderr);
    // a bad materials file is named by the program
    std::fs::write(dir.join("bad.txt"), "3 0.2\n").unwrap();
    let e = common::siq_in(&dir, &["art", "shot", "src/shot_scene.sq", "--", "--materials", "bad.txt"]);
    assert_eq!(e.status, 2, "{}{}", e.stdout, e.stderr);
    assert!(e.stderr.contains("`bad.txt`: line 1: `ID RED GREEN BLUE` with an id from 1 to 9 expected, not `3 0.2`"), "{}", e.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window demo reloads its palette: the palette lines and the pictures a rebake makes (a native program with no window: the same colours bake the same
/// picture, other colours change that building alone and equal a village built with them from the start), and, where a display is there, the hidden window
/// that rewrites `palette.txt` at frame 10 says which building the watcher found and baked again.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_window_demo_bakes_only_the_building_whose_colour_changed() {
    let dir = common::scratch("art-reload");
    copy(&common::root().join("examples/art/village_win"), &dir);
    let t = common::siq_in(&dir, &["test", "src/palette.sq", "--std", &std_dir()]);
    assert_eq!((t.status, t.stderr.as_str()), (0, ""), "{}", t.stdout);
    assert!(t.stdout.contains("3 passed, 0 failed"), "{}", t.stdout);
    let exe = exe_in(&dir, "reload");
    let o = common::siq_in(&dir, &["build", "src/reload_main.sq", "-o", &exe.to_string_lossy(), "--std", &std_dir()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
        assert_eq!(
            common::text(&ran.stdout),
            "same colours: background unchanged\nbuildings that differ: [1]\nother colours: background changed, yurt unchanged\nbuilt with them from the start: the same picture\n",
            "threads {threads}"
        );
    }
    if cfg!(windows) {
        let win = exe_in(&dir, "village");
        let o = common::siq_in(&dir, &["build", "src/win_main.sq", "-o", &win.to_string_lossy(), "--std", &std_dir()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let ran = common::output_within(Command::new(&win).current_dir(&dir).args(["--hidden", "--auto", "--frames", "40", "--edit-palette"])).unwrap();
        let text = common::text(&ran.stdout);
        assert_eq!(ran.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&ran.stderr));
        assert!(text.starts_with("no window") || text.lines().next().unwrap_or("").ends_with("; palette reloaded 1 building(s): anvil"), "{text}");
        if !text.starts_with("no window") {
            let saved = std::fs::read_to_string(dir.join("palette.txt")).unwrap();
            assert!(saved.contains("18 0.8 0.2 0.2\n"), "{saved}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
