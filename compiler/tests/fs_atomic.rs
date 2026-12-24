//! `write_atomic`, the permission bits and the temporary files of `std.fs` (item 9.255), with the package `tests/fs_atomic` (`src/main.sq`) as the program under
//! test: eight tasks that write one path at once never leave a mix, a private file is mode 0600, `write_atomic` keeps the mode of the file it replaces and writes
//! through a symbolic link, the temporary files are gone when their scope ends, all of it also on `fs.memory()`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/fs_atomic"), &dir);
    dir
}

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

fn expected(file: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/fs_atomic").join(file)).unwrap().replace("\r\n", "\n")
}

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

fn build(pkg: &Path) -> PathBuf {
    let exe = pkg.join(format!("fsa{EXE}"));
    let o = common::siq_in(pkg, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    exe
}

fn run(exe: &Path, cwd: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new(exe);
    cmd.current_dir(cwd).args(args);
    let o = common::output_within(&mut cmd).unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success(), "{args:?}: status {:?}\n{out}{}", o.status.code(), common::text(&o.stderr));
    assert_eq!(common::text(&o.stderr), "", "{args:?} wrote to the error stream");
    out.replace("\r\n", "\n")
}

fn work(pkg: &Path, name: &str) -> PathBuf {
    let w = pkg.join(name);
    std::fs::create_dir_all(&w).unwrap();
    w
}

/// The permission bits (Linux and macOS; Windows has none and says `none`), the new files and the temporary files, on the disk.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn modes_and_temporary_files_on_the_disk() {
    let pkg = package("fsa-modes");
    let exe = build(&pkg);
    let bits = if cfg!(windows) { "none" } else { "bits" };
    assert_eq!(run(&exe, &work(&pkg, "w"), &["modes", ".", bits]), expected("expected_modes.txt"));
    // the temporary files are gone, and the program left nothing else beside its own files
    let mut names: Vec<String> = std::fs::read_dir(work(&pkg, "w")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["fresh.txt", "plain.txt", "secret.txt"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |n: &str| std::fs::metadata(work(&pkg, "w").join(n)).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode("secret.txt"), mode("fresh.txt")), (0o600, 0o644), "the bits the system itself reports");
        assert_eq!(mode("plain.txt") & 0o640, 0o640 & mode("plain.txt"));
    }
}

/// The same lines on `fs.memory()`, the race included.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_memory_file_system_has_the_same_modes_and_race() {
    let pkg = package("fsa-memory");
    let exe = build(&pkg);
    assert_eq!(run(&exe, &work(&pkg, "m"), &["memory"]), expected("expected_memory.txt"));
    assert!(std::fs::read_dir(work(&pkg, "m")).unwrap().next().is_none(), "the memory file system wrote to the disk");
}

/// Eight tasks call `write_atomic` of different patterns of 64 KiB on one path (200 times each on Linux and macOS; Windows flushes a file in some 60 ms, so 20 times
/// each there) and read it after each call: every read is exactly one pattern, the file after is one, and no temporary file is left behind.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn eight_tasks_writing_one_path_never_leave_a_mix() {
    let pkg = package("fsa-race");
    let exe = build(&pkg);
    let rounds = if cfg!(windows) { "20" } else { "200" };
    let w = work(&pkg, "r");
    let out = run(&exe, &w, &["race", "data.bin", rounds]);
    assert_eq!(out, "reads that were not one pattern: 0\nthe file after: pattern true\ncalls that failed: 0\n");
    let names: Vec<String> = std::fs::read_dir(&w).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["data.bin"], "a temporary file was left behind");
}

/// A path that is a symbolic link: the target changes and the link stays (a rename would have replaced the link).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn write_atomic_over_a_symbolic_link_writes_the_target() {
    let pkg = package("fsa-link");
    let exe = build(&pkg);
    let w = work(&pkg, "l");
    std::fs::write(w.join("target"), b"before").unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(w.join("target"), w.join("link")).is_ok();
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(w.join("target"), w.join("link")).is_ok();
    if !made {
        eprintln!("skipped: this user cannot make a symbolic link here");
        return;
    }
    let out = run(&exe, &w, &["link", "."]);
    assert_eq!(
        out,
        "link before: true\nwrite_atomic over the link: true\nthe link stays a link: true\nthe target changed: through\n"
    );
    assert!(std::fs::symlink_metadata(w.join("link")).unwrap().file_type().is_symlink());
}

/// The scheme `write_atomic` had before (one temporary name beside the target for every writer) goes wrong under the same load: a mixed read, or a call that
/// fails because another writer renamed the shared temporary file away. This is the failure the unique names answer.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_old_scheme_with_one_temporary_name_goes_wrong() {
    let pkg = package("fsa-old");
    let exe = build(&pkg);
    let rounds = if cfg!(windows) { "20" } else { "200" };
    let out = run(&exe, &work(&pkg, "o"), &["oldrace", "data.bin", rounds]);
    assert_eq!(out, "the old scheme went wrong (a mixed read or a failed call): true\n");
}

/// Windows refuses a rename over a file that someone holds open. `write_atomic` waits for the holder, also one that does not let go for a second (a reader
/// on a loaded machine), and does not wait for a target that can never be replaced.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn write_atomic_waits_for_a_held_target_and_not_for_a_hopeless_one() {
    use std::os::windows::fs::OpenOptionsExt;
    let pkg = package("fsa-held");
    let exe = build(&pkg);
    let w = work(&pkg, "h");
    let target = w.join("data.bin");
    // share modes: read and write (3), and with delete too (7); Windows refuses the rename in both
    for share in [3u32, 7] {
        std::fs::write(&target, b"old").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(share).open(&target).unwrap();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            drop(held);
        });
        assert_eq!(run(&exe, &w, &["once", "data.bin"]), "ok\n", "held with share mode {share}");
        holder.join().unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
    }
    let mut read_only = std::fs::metadata(&target).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&target, read_only.clone()).unwrap();
    std::fs::create_dir(w.join("dir")).unwrap();
    let start = std::time::Instant::now();
    assert_eq!(run(&exe, &w, &["once", "data.bin"]), "Denied\n");
    assert_eq!(run(&exe, &w, &["once", "dir"]), "Denied\n");
    assert!(start.elapsed() < std::time::Duration::from_secs(8), "waited for a target that cannot be replaced: {:?}", start.elapsed());
    #[allow(clippy::permissions_set_readonly_false)]
    read_only.set_readonly(false);
    std::fs::set_permissions(&target, read_only).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(&w).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["data.bin", "dir"], "a temporary file was left behind");
}
