//! Paths longer than Win32 takes as they stand (`MAX_PATH`), with the package `tests/fs_longpath` as the program under test: the disk answers what `fs.memory()`
//! answers, natively and in the interpreter.

mod common;

use std::path::Path;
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

/// The line `one` prints for a whole path of `total` characters.
fn line(total: usize) -> String {
    format!(
        "{total}: mkdir=ok write=ok exists=true read=hello size=5 list=1 append=ok atomic=ok then=new mapped=3 copy=ok rename=ok sync_dir=ok dots=new remove=ok gone=true left=1 tree=okfalse\n"
    )
}

fn expected() -> String {
    let mut all: String = [200, 247, 248, 259, 260, 262, 420].into_iter().map(line).collect();
    all.push_str("long name: write=NameTooLong read=NameTooLong inside=NameTooLong\n");
    // Windows and macOS (APFS) count a name in UTF-16 units, Linux in bytes.
    let fits = if cfg!(any(windows, target_os = "macos")) { "ok/ok" } else { "NameTooLong/NameTooLong" };
    all.push_str(&format!("wide names: {fits} NameTooLong/NameTooLong {fits} NameTooLong/NameTooLong\n"));
    all
}

fn check(tag: &str, mut cmd: Command, cwd: &Path) {
    let o = common::output_within(cmd.current_dir(cwd)).unwrap();
    let out = common::text(&o.stdout).replace("\r\n", "\n");
    assert!(o.status.success(), "{tag}: status {:?}\n{out}{}", o.status.code(), common::text(&o.stderr));
    assert_eq!(out, expected(), "{tag}");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn long_paths_answer_the_same_on_the_disk_and_in_memory() {
    let pkg = common::scratch("fsl");
    copy(&common::root().join("compiler/tests/fs_longpath"), &pkg);
    let exe = pkg.join(if cfg!(windows) { "fsl.exe" } else { "fsl" });
    let o = common::siq_in(&pkg, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for what in ["disk", "memory"] {
        let w = pkg.join(what);
        std::fs::create_dir_all(&w).unwrap();
        let cwd = w.to_string_lossy().encode_utf16().count() + 1;
        let mut cmd = Command::new(&exe);
        cmd.args([what, &cwd.to_string()]);
        check(what, cmd, &w);
    }
    // the interpreter, which opens files through calls of its own
    let w = pkg.join("run");
    std::fs::create_dir_all(&w).unwrap();
    let cwd = w.to_string_lossy().encode_utf16().count() + 1;
    let mut cmd = Command::new(common::siq());
    cmd.env("SIQ_RUN_INTERPRETER", "1").arg("run").arg(pkg.join("src/main.sq")).args(["--", "disk", &cwd.to_string()]);
    check("interpreter", cmd, &w);
}
