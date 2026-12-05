//! `fs.is_link` (7.3a): whether the last name of a path is a symbolic link (a junction on Windows), not followed. Native programs
//! ask the system (`readlink` on Linux and macOS, `FindFirstFileW` and the reparse tag on Windows); the interpreter does not
//! know (system error 38) and a memory file system has no links. A kind of link the user may not make (a symbolic link on
//! Windows without the privilege or developer mode) is skipped, and the test says so; the junction (Windows) and the symbolic
//! link (elsewhere) are always made.

mod common;

use std::path::Path;

/// Makes a link at `at` to `target`; `false` when the system refuses (a symbolic link on Windows needs a privilege).
fn link(target: &Path, at: &Path, dir: bool) -> bool {
    #[cfg(unix)]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, at).is_ok()
    }
    #[cfg(windows)]
    {
        if dir {
            // A junction: no privilege is needed.
            let out = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(at.to_string_lossy().replace('/', "\\"))
                .arg(target.to_string_lossy().replace('/', "\\"))
                .output()
                .unwrap();
            out.status.success()
        } else {
            std::os::windows::fs::symlink_file(target, at).is_ok()
        }
    }
}

/// A symbolic link to a directory on Windows (needs the privilege; the junction does not).
#[cfg(windows)]
fn dir_symlink(target: &Path, at: &Path) -> bool {
    std::os::windows::fs::symlink_dir(target, at).is_ok()
}

/// Removes a link (or anything else, not following links) when the test ends, panic or not.
struct Unlink(Vec<std::path::PathBuf>);
impl Drop for Unlink {
    fn drop(&mut self) {
        for p in &self.0 {
            if std::fs::remove_file(p).is_err() {
                let _ = std::fs::remove_dir(p);
            }
        }
    }
}

const ASK: &str = "use std.env\nuse std.fs\nuse std.io\n\npub fn main() !env !fs !io {\n    for p in env.args() {\n        match fs.is_link(p) {\n            ok(true) => io.print(\"{p} link\")\n            ok(false) => io.print(\"{p} plain\")\n            err(fs.Err.NotFound(_)) => io.print(\"{p} missing\")\n            err(e) => io.print(\"{p} error {e}\")\n        }\n    }\n}\n";

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn is_link_tells_a_link_from_what_it_points_to() {
    let dir = common::scratch("fs-links");
    let top = dir.join("top");
    std::fs::create_dir_all(top.join("sub")).unwrap();
    std::fs::write(top.join("plain.txt"), "x").unwrap();
    std::fs::write(top.join("sub/inner.txt"), "y").unwrap();
    let mut made: Vec<std::path::PathBuf> = vec![];
    let mut expect: Vec<(String, &str)> = vec![];
    let p = |name: &str| top.join(name).to_string_lossy().replace('\\', "/");
    // The always-possible links: a symbolic link to a directory and to a file (elsewhere), a junction (Windows).
    #[cfg(unix)]
    {
        for (name, target, dir) in [("lf", "plain.txt", false), ("ld", "sub", true), ("dangling", "nowhere", false)] {
            let at = top.join(name);
            assert!(link(&top.join(target), &at, dir), "{name}");
            made.push(at);
            expect.push((p(name), "link"));
        }
        // Relative targets as git writes them.
        let rel = top.join("rel");
        std::os::unix::fs::symlink("sub/inner.txt", &rel).unwrap();
        made.push(rel);
        expect.push((p("rel"), "link"));
    }
    #[cfg(windows)]
    {
        let at = top.join("ld");
        assert!(link(&top.join("sub"), &at, true), "junction");
        made.push(at);
        expect.push((p("ld"), "link"));
        let at = top.join("jdangling");
        std::fs::create_dir(top.join("gone")).unwrap();
        assert!(link(&top.join("gone"), &at, true), "junction");
        std::fs::remove_dir(top.join("gone")).unwrap();
        made.push(at);
        expect.push((p("jdangling"), "link"));
        let at = top.join("lf");
        if link(&top.join("plain.txt"), &at, false) {
            made.push(at);
            expect.push((p("lf"), "link"));
        } else {
            eprintln!("skipped: a symbolic link to a file needs a privilege on Windows");
        }
        let at = top.join("lsd");
        if dir_symlink(&top.join("sub"), &at) {
            made.push(at);
            expect.push((p("lsd"), "link"));
        } else {
            eprintln!("skipped: a symbolic link to a directory needs a privilege on Windows");
        }
    }
    let _unlink = Unlink(made.clone());
    // What is not a link, also through one: only the last name counts.
    for name in ["plain.txt", "sub", "sub/inner.txt", "ld/inner.txt"] {
        expect.push((p(name), "plain"));
    }
    expect.push((p("absent"), "missing"));
    expect.push((p("ld/absent"), "missing"));
    let args: Vec<String> = expect.iter().map(|e| e.0.clone()).collect();
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let exe = common::build_exe("ask", ASK, &[]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &args);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let stdout = common::text(&out.stdout);
    let want: String = expect.iter().map(|(path, what)| format!("{path} {what}
")).collect();
    assert_eq!(stdout, want, "{}", common::text(&out.stderr));
}

#[test]
fn the_interpreter_does_not_tell_and_a_memory_file_system_has_no_links() {
    let src = ASK.replace("env.args()", "[\"a.txt\", \"b.txt\"]");
    let out = common::interp(&src).unwrap();
    assert!(out.contains("a.txt error Other(") && out.contains("system error 38"), "{out}");
    let mem = "use std.fs\nuse std.io\n\npub fn main() !fs !io {\n    with fs = fs.memory().file(\"a.txt\", \"x\") {\n        for p in [\"a.txt\", \"b.txt\"] {\n            match fs.is_link(p) {\n                ok(l) => io.print(\"{p} {l}\")\n                err(fs.Err.NotFound(_)) => io.print(\"{p} missing\")\n                err(_) => io.print(\"{p} error\")\n            }\n        }\n    }\n}\n";
    assert_eq!(common::interp(mem).unwrap(), "a.txt false\nb.txt missing\n");
}
