//! `fs.is_link` (7.3a): whether the last name of a path is a symbolic link (a junction on Windows), not followed. Native programs
//! ask the system (`readlink` on Linux and macOS, `FindFirstFileW` and the reparse tag on Windows), the interpreter answers
//! as they do and a memory file system has no links. Also here: what goes by the same names (`fs.copy` onto the same file
//! under another spelling, a temporary name that is taken). A kind of link the user may not make (a symbolic link on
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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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
    // A `/` at the end: a link stays a link, a directory stays one, and what is neither is what `metadata` says of it.
    expect.push((format!("{}/", p("ld")), "link"));
    expect.push((format!("{}/", p("sub")), "plain"));
    expect.push((format!("{}//", p("sub")), "plain"));
    expect.push((format!("{}/", p("absent")), "missing"));
    #[cfg(windows)]
    {
        expect.push((format!("{}\\", p("sub")), "plain"));
        expect.push((top.to_string_lossy()[..3].to_string(), "plain"));
    }
    #[cfg(unix)]
    expect.push(("/".to_string(), "plain"));
    let args: Vec<String> = expect.iter().map(|e| e.0.clone()).collect();
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let exe = common::build_exe("ask", ASK, &[]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &args);
    let stdout = common::text(&out.stdout);
    let want: String = expect.iter().map(|(path, what)| format!("{path} {what}
")).collect();
    assert_eq!(stdout, want, "{}", common::text(&out.stderr));
    // The interpreter says the same.
    let listed: Vec<String> = args.iter().map(|a| format!("\"{}\"", a.replace('\\', "\\\\"))).collect();
    let interpreted = common::interp(&ASK.replace("env.args()", &format!("[{}]", listed.join(", ")))).unwrap();
    assert_eq!(interpreted, want);
    // A name that is no name is not taken for a pattern: an error, as `metadata` gives.
    let pattern = format!("{}/*", p("sub"));
    if cfg!(windows) {
        let out = common::run_exe(&exe, &[&pattern]);
        assert!(common::text(&out.stdout).starts_with(&format!("{pattern} error ")), "{}", common::text(&out.stdout));
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// `siq topic files`: in a memory file system a leading `/` stays, as on a disk: `/a` and `a` are two names, and `//a` is `/a`.
#[test]
fn a_memory_name_keeps_its_leading_slash() {
    let sheet = std::fs::read_to_string(common::root().join("spec/topics/files.md")).unwrap();
    assert!(sheet.contains("a leading `/` stays: `/a` is not `a`"));
    let src = "use std.fs\n\npub fn main() !fs !stdio {\n    with fs = fs.memory().file(\"a.txt\", \"rel\").file(\"/b.txt\", \"top\") {\n        for p in [\"a.txt\", \"/a.txt\", \"//a.txt\", \"b.txt\", \"/b.txt\", \"//b.txt\", \"./a.txt\", \".//a.txt\"] {\n            print(\"{p} {fs.read_text(p).unwrap_or(\"-\")}\")\n        }\n    }\n}\n";
    let want = "a.txt rel\n/a.txt -\n//a.txt -\nb.txt -\n/b.txt top\n//b.txt top\n./a.txt rel\n.//a.txt rel\n";
    assert_eq!(common::interp(src).unwrap(), want);
}

#[test]
fn a_memory_file_system_has_no_links() {
    let mem = "use std.fs\nuse std.io\n\npub fn main() !fs !io {\n    with fs = fs.memory().file(\"a.txt\", \"x\") {\n        for p in [\"a.txt\", \"b.txt\"] {\n            match fs.is_link(p) {\n                ok(l) => io.print(\"{p} {l}\")\n                err(fs.Err.NotFound(_)) => io.print(\"{p} missing\")\n                err(_) => io.print(\"{p} error\")\n            }\n        }\n    }\n}\n";
    assert_eq!(common::interp(mem).unwrap(), "a.txt false\nb.txt missing\n");
}

const WITHIN: &str = "use std.env\nuse std.fs\nuse std.io\n\npub fn main() !env !fs !io {\n    let args = env.args()\n    for rel in args.drop(1) {\n        match fs.join_within_real(args[0], rel) {\n            ok(p) => io.print(\"{rel} ok {p}\")\n            err(e) => io.print(\"{rel} refused {e.text()}\")\n        }\n    }\n}\n";

/// 9.297: `fs.join_within_real` refuses a name that has a link below the root (a symbolic link, a junction on Windows), whatever it points
/// to, and a link that dangles, and lets what is not there pass; names the text refuses are refused before the disk is asked.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn join_within_real_refuses_a_link_below_the_root() {
    let dir = common::scratch("fs-within");
    let top = dir.join("top");
    std::fs::create_dir_all(top.join("sub")).unwrap();
    std::fs::create_dir_all(dir.join("outside")).unwrap();
    std::fs::write(top.join("plain.txt"), "x").unwrap();
    std::fs::write(top.join("sub/inner.txt"), "y").unwrap();
    std::fs::write(dir.join("outside/secret.txt"), "z").unwrap();
    // a link to a directory that is inside the tree, and one that leads out of it
    let ld = top.join("ld");
    let lout = top.join("lout");
    let _unlink = Unlink(vec![ld.clone(), lout.clone()]);
    assert!(link(&top.join("sub"), &ld, true), "link to a directory in the tree");
    assert!(link(&dir.join("outside"), &lout, true), "link to a directory outside the tree");
    let root = top.to_string_lossy().replace('\\', "/");
    let exe = common::build_exe("within", WITHIN, &[]).unwrap_or_else(|e| panic!("{e}"));
    let rels = ["plain.txt", "sub/inner.txt", "ld", "ld/inner.txt", "lout/secret.txt", "absent/x.txt", "sub/absent", "../outside/secret.txt", "a\\b", "NUL", "PROGRA~1"];
    let mut args = vec![root.as_str()];
    args.extend(rels);
    let out = common::run_exe(&exe, &args);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let stdout = common::text(&out.stdout).replace("\r\n", "\n");
    let line = |rel: &str| stdout.lines().find(|l| l.starts_with(&format!("{rel} "))).unwrap_or_else(|| panic!("no line for {rel}: {stdout}{}", common::text(&out.stderr))).to_string();
    for ok in ["plain.txt", "sub/inner.txt", "absent/x.txt", "sub/absent"] {
        assert!(line(ok).starts_with(&format!("{ok} ok {root}/")), "{}", line(ok));
    }
    assert!(line("ld").contains("ld refused ld: refused: `ld` is a link"), "{}", line("ld"));
    assert!(line("ld/inner.txt").contains("`ld` is a link"), "{}", line("ld/inner.txt"));
    assert!(line("lout/secret.txt").contains("`lout` is a link"), "{}", line("lout/secret.txt"));
    assert!(line("../outside/secret.txt").contains("a `..` segment"), "{}", line("../outside/secret.txt"));
    assert!(line("a\\b").contains("a backslash"), "{}", line("a\\b"));
    assert!(line("NUL").contains("a Windows device name"), "{}", line("NUL"));
    // the short form of a name is refused on every system
    assert!(line("PROGRA~1").contains("a short form of a name"), "{}", line("PROGRA~1"));
    let _ = std::fs::remove_dir_all(&dir);
}

const COPY: &str = "use std.fs\nuse std.io\n\nfn copied(from: Str, to: Str) !fs !io {\n    let r = match fs.copy(from, to) {\n        ok(_) => \"ok\"\n        err(e) => e.text()\n    }\n    io.print(\"{to} {r} [{fs.read_text(from).unwrap_or(\"<gone>\")}]\")\n}\n\npub fn main() !fs !io {\n    copied(\"d/A.txt\", \"d/hard\")\n    copied(\"d/A.txt\", \"./d/A.txt\")\n    copied(\"d/A.txt\", \"ld/A.txt\")\n    if fs.exists(\"d/a.txt\") {\n        copied(\"d/A.txt\", \"d/a.txt\")\n    }\n    fs.write_text(\"long\", \"0123456789012345\").unwrap()\n    copied(\"d/A.txt\", \"long\")\n    io.print(\"[{fs.read_text(\"long\").unwrap()}]\")\n}\n";

/// A file copied onto itself, whatever the spelling (a hard link, a link to its directory, the case of the letters), keeps its bytes;
/// a shorter file copied over a longer one leaves nothing of the longer one.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_copy_onto_the_same_file_keeps_it() {
    let exe = common::build_exe("copy-same", COPY, &[]).unwrap_or_else(|e| panic!("{e}"));
    for interpreted in [false, true] {
        let dir = common::scratch("fs-copy-same");
        std::fs::create_dir_all(dir.join("d")).unwrap();
        std::fs::write(dir.join("d/A.txt"), "content").unwrap();
        std::fs::hard_link(dir.join("d/A.txt"), dir.join("d/hard")).unwrap();
        let _unlink = Unlink(vec![dir.join("ld")]);
        assert!(link(&dir.join("d"), &dir.join("ld"), true));
        let mut cmd = if interpreted {
            std::fs::write(dir.join("copy.sq"), COPY).unwrap();
            let mut c = std::process::Command::new(common::siq());
            c.args(["run", "copy.sq"]).env("SIQ_RUN_INTERPRETER", "1");
            c
        } else {
            std::process::Command::new(&exe)
        };
        cmd.current_dir(&dir);
        let out = common::run_limited(cmd, 120);
        let mut want = vec!["d/hard ok [content]", "./d/A.txt ok [content]", "ld/A.txt ok [content]"];
        if dir.join("d/a.txt").exists() {
            want.push("d/a.txt ok [content]");
        }
        want.extend(["long ok [content]", "[content]"]);
        assert_eq!(out.stdout.replace("\r\n", "\n"), want.join("\n") + "\n", "interpreted {interpreted}: {}", out.stderr);
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

const TAKEN: &str = "use std.env\nuse std.fs\n\ntest \"a temporary name that is a directory is passed over\" {\n    match fs.temp_file() {\n        ok(f) => assert(f.path().ends_with(\"/siq-010.tmp\"))\n        err(e) => assert(e.text() == \"\")\n    }\n    let dir = env.get(\"SIQ_SCRATCH\").unwrap_or(\"\")\n    match fs.write_text_atomic(\"{dir}/a\", \"NEW\") {\n        ok(_) => {}\n        err(e) => assert(e.text() == \"\")\n    }\n    assert(fs.read_text(\"{dir}/a\").unwrap_or(\"\") == \"NEW\")\n}\n\n@sim(clean)\ntest \"the memory file system passes over a name that is taken and keeps what has it\" {\n    with fs = fs.memory() {\n        fs.create_dir(\"d\").unwrap()\n        for i in 1..20 {\n            if i % 2 == 0 {\n                fs.create_dir(\"d/.a.{i}.tmp\").unwrap()\n            } else {\n                fs.write_text(\"d/.a.{i}.tmp\", \"KEEP\").unwrap()\n            }\n        }\n        fs.write_text_atomic(\"d/a\", \"NEW\").unwrap()\n        assert(fs.read_text(\"d/a\").unwrap() == \"NEW\")\n        for i in 1..20 {\n            if i % 2 == 1 {\n                assert(fs.read_text(\"d/.a.{i}.tmp\").unwrap_or(\"<gone>\") == \"KEEP\")\n            }\n        }\n        for i in 1..200 {\n            fs.create_dir(\"d/.b.{i}.tmp\").unwrap()\n        }\n        assert(fs.write_text_atomic(\"d/b\", \"NEW\").is_err())\n        assert(not fs.exists(\"d/b\"))\n    }\n}\n";

/// `temp_file` and `write_atomic` take the next name when the one they try is taken, by a directory too. Under `--sim` the clock
/// stands at 0, so the first names are known.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_taken_temporary_name_is_passed_over() {
    let dir = common::scratch("fs-taken");
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(tmp.join("siq-000.tmp")).unwrap();
    std::fs::create_dir_all(dir.join("w/.a.00.tmp")).unwrap();
    std::fs::write(dir.join("taken.sq"), TAKEN).unwrap();
    let tmp_s = tmp.to_string_lossy().replace('\\', "/");
    let w = dir.join("w").to_string_lossy().replace('\\', "/");
    let out = common::siq_in_envs(&dir, &["test", "--sim", "--seed", "1", "--sim-runs", "1", "--sim-allow", "env,fs", "taken.sq"], &[("TEMP", &tmp_s), ("TMPDIR", &tmp_s), ("SIQ_SCRATCH", &w)]);
    assert!(out.status == 0 && out.stdout.contains("2 passed, 0 failed"), "{}{}", out.stdout, out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Windows: an empty `TEMP` names no directory, so `TMP` is asked, and the directory of the system when that is empty too.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn an_empty_temp_variable_is_passed_over() {
    let src = "use std.env\nuse std.fs\nuse std.io\n\nfn main() !env !fs !io {\n    match fs.temp_file() {\n        ok(f) => with t = f {\n            io.print(t.path())\n        }\n        err(e) => io.print(e.text())\n    }\n}\n";
    let exe = common::build_exe("temp-root", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let dir = common::scratch("fs-temp-root");
    let said = |tmp: &str| common::text(&common::run_exe_env(&exe, &[], &[("TEMP", "".as_ref()), ("TMP", tmp.as_ref())]).stdout);
    let tmp = dir.to_string_lossy().replace('\\', "/");
    let out = said(&tmp);
    assert!(out.starts_with(&format!("{tmp}/siq-")), "{out}");
    // (the directory of the system may be closed to this user: the message names it then)
    let out = said("");
    assert!(out.contains("C:/Windows/Temp"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
