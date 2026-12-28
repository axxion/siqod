//! The portable error kinds of `std.fs` (item 9.252): `fs.Err.kind()` on the disk, on `fs.memory()` and in the system's own number tables, with the package
//! `tests/fs_kinds` (`src/main.sq`) as the program under test. The conditions that need a small volume, a second mount, a read-only mount or a low descriptor
//! limit are made on Linux by a user who may `mount` (they are skipped, and say so, for anyone else).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/fs_kinds"), &dir);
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
    std::fs::read_to_string(common::root().join("compiler/tests/fs_kinds").join(file)).unwrap().replace("\r\n", "\n")
}

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

fn build(pkg: &Path) -> PathBuf {
    let exe = pkg.join(format!("fsk{EXE}"));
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
    out
}

fn same(what: &str, got: &str, want: &str) {
    assert_eq!(got.replace("\r\n", "\n"), want, "{what}");
}

fn work(pkg: &Path, name: &str) -> PathBuf {
    let w = pkg.join(name);
    std::fs::create_dir_all(&w).unwrap();
    w
}

/// Failures every system can make have the same kind on the disk, and `fs.memory()` answers the same lines (and `NoSpace` for a file at its limit).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_same_failure_has_the_same_kind_on_the_disk_and_in_memory() {
    let pkg = package("fsk-portable");
    let exe = build(&pkg);
    let disk = run(&exe, &work(&pkg, "disk"), &["portable"]);
    let want = expected("expected_portable.txt");
    same("the disk", &disk, &format!("{want}remove_dir of a file: NotDir\n"));
    let mem = run(&exe, &work(&pkg, "mem"), &["memory"]);
    same(
        "the memory file system",
        &mem,
        &format!(
            "{want}a file at its limit: NoSpace\nthe failure says: err(Other(\"big.bin\", \"no space left on device (a file of the memory file system is limited to 256 MiB)\"))\n"
        ),
    );
    assert!(std::fs::read_dir(work(&pkg, "mem")).unwrap().next().is_none(), "the memory file system wrote to the disk");
}

/// The numbers a system gives (errno, `GetLastError`) for each kind are in the table of this system.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_number_tables_of_each_system() {
    let pkg = package("fsk-numbers");
    let exe = build(&pkg);
    let mut want = expected("expected_numbers.txt");
    if cfg!(windows) {
        // Windows has no number for these.
        for (k, kind) in [("TooManyOpen system", "TooManyOpen"), ("IsDir", "IsDir"), ("Interrupted", "Interrupted")] {
            want = want.replace(&format!("{k}: {kind}\n"), &format!("{k}: n/a\n"));
        }
    }
    same("the numbers", &run(&exe, &work(&pkg, "w"), &["numbers"]), &want);
}

/// A name of 300 bytes is `NameTooLong` everywhere; a name inside a file is `NotDir` where the system tells and `NotFound` on Windows (its
/// `ERROR_PATH_NOT_FOUND` is that of a missing directory too, and the runtime keeps it as `NotFound`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_name_in_a_file_and_a_name_too_long() {
    let pkg = package("fsk-long");
    let exe = build(&pkg);
    let (a, b) = if cfg!(windows) { ("NotFound", "NameTooLong") } else { ("NotDir", "NameTooLong") };
    same("long names", &run(&exe, &work(&pkg, "w"), &["long"]), &format!("create_dir under a file: {a}\na name of 300 bytes: {b}\n"));
}

/// The interpreter has the open files of the system (F-08a), with the kinds of its failures (`SIQ_RUN_INTERPRETER` keeps `siq run` on it).
#[test]
fn the_interpreter_opens_files_and_names_the_failures() {
    let pkg = package("fsk-interp");
    let o = common::siq_in_env(&pkg, &["run", "src/main.sq", "--", "unsupported"], "SIQ_RUN_INTERPRETER", std::ffi::OsStr::new("1"));
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    same("the interpreter", &o.stdout, "interpreter: NotFound ok\n");
}

/// A failure the system numbers reaches an interpreted program with its own number (`system error 145` or `39`): the host passes the
/// failure on as 1000 plus the number, and the number is the digits that follow `system error `, with the words after them
/// (`145 (directory not empty)`) that the whole text is not a number for. Read as the whole text, every such failure was 1000.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_system_error_of_the_interpreter_keeps_its_number() {
    const SRC: &str = "use std.env\nuse std.fs\nfn main()!env!fs{\nlet d=env.args()[0]\nlet _a=fs.create_dir(\"{d}/full\")\nlet _b=fs.write_text(\"{d}/full/f.txt\",\"x\")\nmatch fs.remove(\"{d}/full\"){\nok(_)=>print(\"removed\")\nerr(e)=>print(e.text())\n}\n}\n";
    fn number(out: &str) -> String {
        let at = out.find("system error ").unwrap_or_else(|| panic!("no system error in `{out}`"));
        out[at + "system error ".len()..].chars().take_while(|c| c.is_ascii_digit()).collect()
    }
    let dir = common::scratch("fsk-number-native");
    let exe = common::build_exe("sysnum", SRC, &[]).unwrap();
    let o = common::run_exe(&exe, &[&dir.to_string_lossy()]);
    let native = common::text(&o.stdout);
    let dir2 = common::scratch("fsk-number-interp");
    let interp = common::interp_named("sysnum.sq", SRC, &[&dir2.to_string_lossy()], &[]).unwrap();
    assert!(!number(&native).is_empty() && number(&native) != "0", "the native program: {native}");
    assert_eq!(number(&interp), number(&native), "the interpreter said `{interp}`, the program `{native}`");
}

#[cfg(target_os = "linux")]
fn sh(script: &str) -> bool {
    Command::new("sh").arg("-c").arg(script).status().map(|s| s.success()).unwrap_or(false)
}

/// What the kernel says to a full disk, a second mount, a read-only mount and too many open files (needs the right to `mount`; the volumes are
/// the temporary file systems of the test and are unmounted at the end).
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_full_disk_a_second_mount_a_read_only_mount_and_too_many_files() {
    let pkg = package("fsk-linux");
    let exe = build(&pkg);
    let base = work(&pkg, "mnt");
    let small = base.join("small");
    let other = base.join("other");
    let ro = base.join("ro");
    for d in [&small, &other, &ro] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mounted = sh(&format!("mount -t tmpfs -o size=64k tmpfs '{}' && mount -t tmpfs -o size=1m tmpfs '{}' && mount -t tmpfs -o size=1m tmpfs '{}'", small.display(), other.display(), ro.display()));
    if !mounted {
        eprintln!("skipped: this user cannot mount a temporary file system");
        let _ = sh(&format!("umount '{}' '{}' '{}' 2>/dev/null; true", small.display(), other.display(), ro.display()));
        return;
    }
    let result = std::panic::catch_unwind(|| {
        let w = work(&pkg, "w");
        let full = run(&exe, &w, &["full", &small.to_string_lossy()]);
        same(
            "the full disk",
            &full,
            "write until the disk is full: NoSpace\nthe text names the number: true\nanother file: NoSpace\n",
        );
        std::fs::write(small.join("keep.txt"), b"x").ok();
        let a = other.join("a.txt");
        std::fs::write(&a, b"x").unwrap();
        let b = small.join("b.txt");
        same("rename across mounts", &run(&exe, &w, &["cross", &a.to_string_lossy(), &b.to_string_lossy()]), "rename across mounts: CrossDevice\n");
        let f = ro.join("r.txt");
        std::fs::write(&f, b"x").unwrap();
        assert!(sh(&format!("mount -o remount,ro '{}'", ro.display())));
        same(
            "the read-only mount",
            &run(&exe, &w, &["readonly", &f.to_string_lossy()]),
            "write on a read-only mount: ReadOnly\ncreate on a read-only mount: ReadOnly\n",
        );
        let many = other.join("many");
        std::fs::create_dir_all(&many).unwrap();
        let out = Command::new("sh")
            .arg("-c")
            .arg(format!("ulimit -n 20 && exec '{}' many '{}'", exe.display(), many.display()))
            .current_dir(&w)
            .output()
            .unwrap();
        same("too many open files", &common::text(&out.stdout), "open files until the limit: TooManyOpen\n");
    });
    let _ = sh(&format!("umount '{}' '{}' '{}'", small.display(), other.display(), ro.display()));
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}
