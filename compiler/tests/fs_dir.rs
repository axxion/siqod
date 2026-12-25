//! `fs.Dir` and the grant `fs:given`: a directory that is handed over as a value. A dependency with `fs:given` alone reaches files through a `Dir` it is given
//! and in no other way (`E0214`); on the disk a `Dir` resolves a name from an open handle and follows no link. The memory half is in `fs_dir/memory.sq`.

mod common;

use std::path::Path;
use std::process::{Command, Output};

fn siq(dir: &Path, args: &[&str]) -> Output {
    Command::new(common::siq()).current_dir(dir).args(args).output().unwrap()
}

fn all_text(o: &Output) -> String {
    format!("{}{}", common::text(&o.stdout), common::text(&o.stderr)).replace("\r\n", "\n")
}

/// `siq check` of a program with one dependency `dep` (its `src/lib.sq` is `lib`) that is granted `caps`.
fn check(name: &str, caps: &str, lib: &str, main: &str) -> (bool, String) {
    let dir = common::scratch(&format!("fs-dir-{name}"));
    let package = |at: &Path, name: &str, tail: &str, file: &str, source: &str| {
        std::fs::create_dir_all(at.join("src")).unwrap();
        std::fs::write(at.join("siq.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{tail}")).unwrap();
        std::fs::write(at.join("src").join(file), source).unwrap();
    };
    let tail = format!("\n[caps]\nallow = [\"io\"]\n\n[deps]\ndep = {{ path = \"../dep\", caps = [{caps}] }}\n");
    package(&dir.join("app"), "app", &tail, "main.sq", main);
    package(&dir.join("dep"), "dep", "", "lib.sq", lib);
    let o = siq(&dir.join("app"), &["check"]);
    let _ = std::fs::remove_dir_all(&dir);
    (o.status.success(), all_text(&o))
}

const MAIN: &str = "use dep\n\nfn main() {\n}\n";

fn go(statements: &str) -> String {
    format!("use std.fs\n\npub fn go(d: fs.Dir) -> Str !fs {{\n{statements}\n    \"\"\n}}\n")
}

const USES: &str = "    let s = d.dir(\"s\").unwrap()\n    let _ = s.create_dir(\"t\")\n    let _ = s.write_text(\"a\", \"x\")\n    let _ = s.rename(\"a\", \"b\")\n    let _ = s.append_text(\"b\", \"y\")\n    let _ = s.read_text(\"b\")\n    let _ = s.read_bytes(\"b\")\n    let _ = s.list_dir(\".\")\n    let _ = s.exists(\"b\")\n    let _ = s.remove(\"b\")\n    s.close()\n    with t = d.dir(\"s\").unwrap() {\n        let _ = t.exists(\"x\")\n    }";

#[test]
fn a_package_granted_fs_given_uses_the_directory_it_is_handed() {
    for (name, caps) in [("given", "\"fs:given\""), ("whole", "\"fs\""), ("halves", "\"fs:read\", \"fs:write\"")] {
        let (ok, t) = check(name, caps, &go(USES), MAIN);
        assert!(ok, "{caps}: {t}");
    }
}

#[test]
fn a_package_granted_fs_given_has_no_other_way_to_the_files() {
    let ways = [
        ("read", "    let _ = fs.read_text(\"x\")"),
        ("write", "    let _ = fs.write_text(\"x\", \"y\")"),
        ("own", "    let _ = fs.dir(\".\")"),
        ("open", "    let _ = fs.open(\"x\")"),
        ("bytes", "    let _ = fs.open_bytes(\"x\".to_bytes())"),
        ("value", "    let f = fs.read_text\n    let _ = f(\"x\")"),
        ("fake", "    with fs = fs.memory() {\n        let _ = d.exists(\"x\")\n    }"),
        ("made", "    let e = fs.Dir{at: \".\", mem: true}\n    let _ = e.exists(\"x\")"),
        ("base", "    let _ = d.at"),
    ];
    for (name, way) in ways {
        let (ok, t) = check(name, "\"fs:given\"", &go(way), MAIN);
        let want = if name == "made" || name == "base" { "E0216" } else { "E0214" };
        assert!(!ok && t.contains(want), "{name}: expected {want}:\n{t}");
    }
    // A decoder would make a directory out of text.
    let json = "use std.fs\nuse std.json\n\npub fn go(t: Str) -> Bool {\n    json.decode[fs.Dir](t).is_ok()\n}\n";
    let (ok, t) = check("json", "\"fs:given\"", json, MAIN);
    assert!(!ok, "{t}");
}

#[test]
fn a_refusal_names_the_smallest_grant_and_the_way_out() {
    let (ok, t) = check("none", "", &go("    let _ = d.exists(\"x\")"), MAIN);
    assert!(!ok && t.contains("not granted the capability `fs:given`") && t.contains("caps = [\"fs:given\"]"), "{t}");
    let (ok, t) = check("ambient", "\"fs:given\"", &go("    let _ = fs.write_text(\"x\", \"y\")"), MAIN);
    assert!(!ok && t.contains("capability `fs:write`") && t.contains("take a parameter `d: fs.Dir`"), "{t}");
    let (ok, t) = check("half", "\"fs:read\"", &go("    let _ = d.remove(\"x\")"), MAIN);
    assert!(!ok && t.contains("capability `fs:given`"), "{t}");
}

const PROGRAM: &str = r#"use std.fs

fn told(r: Res[Str, fs.Err]) -> Str {
    match r {
        ok(t) => "ok {t}"
        err(e) => "err {e.text()}"
    }
}

fn did(r: Res[(), fs.Err]) -> Str {
    told(r.map(|_| ""))
}

fn main() {
    let d = fs.dir("jail").unwrap()
    for name in ["link/secret", "link", "s/link/secret", "../secret", "link/", "gone", "none", "a/..namedfork/rsrc"] {
        print("read {name}: {told(d.read_text(name))}")
        print("write {name}: {did(d.write_text(name, "PWNED"))}")
        print("append {name}: {did(d.append_text(name, "PWNED"))}")
        print("remove {name}: {did(d.remove(name))}")
        print("rename {name}: {did(d.rename(name, "taken"))}")
        print("over {name}: {did(d.rename("a", "{name}/a"))}")
    }
    print("list link: {told(d.list_dir("link").map(|n| n.join(" ")))}")
    print("mkdir link/x: {did(d.create_dir("link/x"))}")
    print("dir link: {told(d.dir("link").map(|_| ""))}")
    print("exists link/secret: {d.exists("link/secret")}")
    // A directory narrowed to `t/s`, and then a tree with a link of the name `s` put in the place of `t`. A `Dir` is the directory that was handed over and
    // not its name: it goes with the directory (on Windows a directory that is open below cannot be moved).
    let s = d.dir("t/s").unwrap()
    print("before: {told(s.read_text("secret"))}")
    print("moved: {did(d.rename("t", "old"))}")
    let _ = d.rename("p", "t")
    print("after: {told(s.read_text("secret"))}")
    print("after write: {did(s.write_text("secret", "inside still"))}")
    print("again: {told(s.read_text("secret"))}")
    s.close()
    s.close()
    print("closed: {told(s.read_text("secret"))} {s.exists("secret")}")
    // Copies are one open directory; one narrowed from it stays open.
    let copy = d
    let n = with e = d.dir("n").unwrap() {
        e.dir("s").unwrap()
    }
    print("narrowed: {told(n.read_text("f"))}")
    n.close()
    // The ordinary work.
    d.create_dir("new/deep").unwrap()
    d.write_text("new/deep/f", "one").unwrap()
    d.append_text("new/deep/f", " two").unwrap()
    d.rename("new/deep/f", "new/g").unwrap()
    print("g: {told(d.read_text("new/g"))} {d.list_dir("new").unwrap()} {d.exists("new/deep/f")}")
    d.remove("new/deep").unwrap()
    d.write_text("new/g", "").unwrap()
    print("empty: {d.read_bytes("new/g").unwrap().len()} {d.list_dir("new").unwrap()}")
    // Another directory in the place of the one that was handed over.
    fs.rename("jail", "moved").unwrap()
    fs.create_dir("jail").unwrap()
    print("replaced: {did(d.write_text("late", "x"))} {fs.exists("jail/late")} {fs.exists("moved/late")}")
    d.close()
    print("copy: {told(copy.read_text("a"))}")
}
"#;

#[cfg(unix)]
fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

/// A junction: no privilege is needed.
#[cfg(windows)]
fn link(target: &Path, at: &Path) {
    let path = |p: &Path| p.to_string_lossy().replace('/', "\\");
    let out = Command::new("cmd").args(["/C", "mklink", "/J"]).arg(path(at)).arg(path(target)).output().unwrap();
    assert!(out.status.success(), "{}", common::text(&out.stderr));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "linux", target_os = "macos"))))]
#[test]
fn a_directory_on_the_disk_follows_no_link_and_no_replacement() {
    let dir = common::scratch("fs-dir-disk");
    let jail = dir.join("jail");
    let out = dir.join("outside");
    for d in [&jail.join("s"), &jail.join("t/s"), &jail.join("p"), &out] {
        std::fs::create_dir_all(d).unwrap();
    }
    for name in ["n", "m"] {
        std::fs::create_dir_all(jail.join(name).join("s")).unwrap();
        std::fs::write(jail.join(name).join("s/f"), name).unwrap();
    }
    for f in [&dir.join("secret"), &out.join("secret")] {
        std::fs::write(f, "CANARY").unwrap();
    }
    std::fs::write(jail.join("a"), "a").unwrap();
    std::fs::write(jail.join("t/s/secret"), "inside").unwrap();
    for at in ["link", "s/link", "p/s"] {
        link(&out, &jail.join(at));
    }
    link(&dir.join("nowhere"), &jail.join("gone"));
    let exe = common::build_exe("fsdir", PROGRAM, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = Command::new(&exe).current_dir(&dir).output().unwrap();
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let t = all_text(&o);
    // The links first, so that removing the tree cannot go through one.
    for at in ["link", "s/link", "t/s", "gone"] {
        let at = dir.join("moved").join(at);
        if std::fs::remove_file(&at).is_err() {
            let _ = std::fs::remove_dir(&at);
        }
    }
    assert!(o.status.success(), "{t}");
    assert!(!t.contains("CANARY"), "{t}");
    for f in [&dir.join("secret"), &out.join("secret")] {
        assert_eq!(std::fs::read_to_string(f).unwrap(), "CANARY");
    }
    assert!(!dir.join("nowhere").exists(), "a dangling link was written through:\n{t}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1, "something was made outside:\n{t}");
    let line = |start: &str| t.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no `{start}`:\n{t}")).to_string();
    for op in ["read", "write", "append", "remove", "rename", "over"] {
        for name in ["link/secret", "link", "s/link/secret", "gone"] {
            let l = line(&format!("{op} {name}: "));
            // To open a junction itself as a file is "is a directory" on Windows.
            let as_a_file = cfg!(windows) && (name == "link" || name == "gone") && matches!(op, "read" | "write" | "append") && l.ends_with("is a directory");
            assert!(l.contains("refused: a part of the name is a link") || as_a_file, "{l}");
        }
        assert!(line(&format!("{op} ../secret: ")).contains("refused: a `..` segment"), "{t}");
        assert!(line(&format!("{op} link/: ")).contains("refused: an empty segment"), "{t}");
        assert!(line(&format!("{op} a/..namedfork/rsrc: ")).contains("refused: the way to a hidden part of a file"), "{t}");
    }
    for start in ["list link: ", "mkdir link/x: ", "dir link: "] {
        assert!(line(start).contains("refused: a part of the name is a link"), "{t}");
    }
    assert_eq!(line("exists link/secret"), "exists link/secret: false");
    assert_eq!(line("before"), "before: ok inside");
    assert_eq!(line("g: "), "g: ok one two [\"deep\", \"g\"] false");
    assert_eq!(line("empty: "), "empty: 0 [\"g\"]");
    // Windows does not move a directory while one below it is open.
    let moved = line("moved: ");
    assert!(if cfg!(windows) { moved.contains("(permission denied)") || moved.contains("denied") } else { moved == "moved: ok " }, "{t}");
    assert_eq!(line("after: "), "after: ok inside");
    assert_eq!(line("again: "), "again: ok inside still");
    assert!(line("closed: ").contains("the directory is closed") && line("closed: ").ends_with(" false"), "{t}");
    assert_eq!(line("narrowed: "), "narrowed: ok n");
    assert_eq!(line("replaced: "), "replaced: ok  false true");
    assert!(line("copy: ").contains("the directory is closed"), "{t}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file is read in one call up to 1 MiB and in pieces above.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "linux", target_os = "macos"))))]
#[test]
fn files_of_every_size_are_read_whole() {
    let dir = common::scratch("fs-dir-sizes");
    let src = "use std.fs\nfn main() {\n    with d = fs.dir(\".\").unwrap() {\n        for n in [0, 1, 1048575, 1048576, 1048577, 3145735] {\n            d.write_text(\"f\", \"abcdefg\".repeat(n / 7 + 1).byte_slice(0, n)).unwrap()\n            let got = d.read_text(\"f\").unwrap()\n            print(\"{n} {got.byte_len()} {got == fs.read_text(\"f\").unwrap()}\")\n        }\n    }\n}\n";
    let exe = common::build_exe("fsdirsizes", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = Command::new(&exe).current_dir(&dir).output().unwrap();
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    let want: String = [0, 1, 1048575, 1048576, 1048577, 3145735].iter().map(|n| format!("{n} {n} true\n")).collect();
    assert_eq!(all_text(&o), want);
}

#[test]
fn where_the_system_has_no_such_call_a_directory_of_the_disk_is_refused() {
    // `siq test` interprets; `siq run` builds a program that asks for a `Dir`.
    let dir = common::scratch("fs-dir-interp");
    std::fs::write(dir.join("t.sq"), "use std.fs\n\ntest \"a directory of the disk\" {\n    assert fs.dir(\".\").map(|_| 0).unwrap_err().text().contains(\"not supported here\")\n}\n").unwrap();
    let o = siq(&dir, &["test", "t.sq"]);
    assert!(o.status.success(), "{}", all_text(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_directory_in_memory_is_the_memory_file_system() {
    let o = siq(&common::root().join("compiler/tests/fs_dir"), &["test", "memory.sq"]);
    let t = all_text(&o);
    assert!(o.status.success() && t.contains("3 passed, 0 failed"), "{t}");
}
