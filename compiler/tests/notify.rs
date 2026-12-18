//! Notices of the system in place of polling (5.12w4): a `Watcher` with a `Notifier` (`ReadDirectoryChangesW`, `inotify`, `kqueue`, through `std.ffi`) sees a write, a file made below
//! a watched directory, a rename over a file, a removal and a file made again, each within a few milliseconds and with nothing reported while nothing changes; the same writes polled
//! every 250 ms take up to that long; and an idle look costs one call, not a `fs.metadata` a file. The numbers go to `docs/performance.md`.
#![cfg(any(windows, target_os = "linux", target_os = "macos"))]

mod common;

fn number(lines: &[&str], prefix: &str, word: &str) -> i64 {
    let line = lines.iter().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("no `{prefix}` line in {lines:?}"));
    let f: Vec<&str> = line.split_whitespace().collect();
    let at = f.iter().position(|w| w == &word).unwrap_or_else(|| panic!("no `{word}` in `{line}`"));
    f[at + 1].parse().unwrap_or_else(|_| panic!("`{}` in `{line}`", f[at + 1]))
}

#[test]
fn the_system_tells_a_watcher_what_changed_and_when() {
    let dir = common::scratch("notify");
    let exe = dir.join(if cfg!(windows) { "measure.exe" } else { "measure" });
    let o = common::siq_in(&dir, &["build", &common::root().join("compiler/tests/notify/measure.sq").to_string_lossy(), "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let ran = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(0), "{out}{}", String::from_utf8_lossy(&ran.stderr));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "active true", "{out}");
    assert_eq!(lines[1], "quiet true", "nothing is reported while nothing changes: {out}");
    assert_eq!(&lines[2..8], ["in place [\"tree\"]", "write [\"a\"]", "create [\"tree\"]", "rename [\"a\"]", "remove [\"a\"]", "again [\"a\"]"], "{out}");
    let (mean, worst) = (number(&lines, "notified", "mean"), number(&lines, "notified", "worst"));
    let (pmean, pworst) = (number(&lines, "polled", "mean"), number(&lines, "polled", "worst"));
    // a notice is seen at once (the host's frame is the limit), a poll waits for its interval
    assert!(worst < 200 && mean < 100, "notified: mean {mean} ms, worst {worst} ms\n{out}");
    assert!(pworst < 600, "polled: worst {pworst} ms\n{out}");
    assert!(mean <= pmean + 5, "a notice was not faster than polling: {mean} against {pmean}\n{out}");
    // kqueue holds a descriptor for each file (a notifier is not active over 256 paths: 250 files and their directory are the most it takes)
    for n in [1, 100, 250] {
        let line = lines.iter().find(|l| l.starts_with(&format!("idle {n} files"))).unwrap_or_else(|| panic!("{out}"));
        assert!(line.ends_with("active true"), "{line}");
    }
    let scan = number(&lines, "idle 100 files", "scan");
    let look = number(&lines, "idle 100 files", "notifier");
    assert!(look * 10 < scan.max(100), "an idle look of the notifier ({look} us) is not much cheaper than a scan of 100 files ({scan} us)\n{out}");
    println!("{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
