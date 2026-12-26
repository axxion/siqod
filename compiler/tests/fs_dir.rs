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
    for name in ["link/secret", "link", "s/link", "s/link/secret", "gone", "s/none", "a/none", "a", "s", "t/s", "t/s/secret", "."] {
        print("exists {name}: {d.exists(name)}")
    }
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
    follows_no_link(false);
}

/// The way of a kernel without `openat2`: one part of the name at a time.
#[cfg(target_os = "linux")]
#[test]
fn a_directory_on_the_disk_follows_no_link_without_openat2() {
    follows_no_link(true);
}

/// The program from now on gets "no such system call" for `openat2` (a seccomp filter), as on a kernel before 5.6.
#[cfg(target_os = "linux")]
fn without_openat2(c: &mut Command) {
    use std::os::unix::process::CommandExt;
    #[repr(C)]
    struct Step(u16, u8, u8, u32);
    #[repr(C)]
    struct Filter(u16, *const Step);
    unsafe extern "C" {
        fn prctl(option: i32, a: usize, b: usize, c: usize, d: usize) -> i32;
        fn syscall(nr: i64, a: usize, b: usize, c: usize, d: usize) -> i64;
    }
    // The number of the call; is it 437; ENOSYS; allowed.
    static STEPS: [Step; 4] = [Step(0x20, 0, 0, 0), Step(0x15, 0, 1, 437), Step(6, 0, 0, 0x0005_0026), Step(6, 0, 0, 0x7fff_0000)];
    let set = || {
        let f = Filter(4, STEPS.as_ptr());
        // PR_SET_NO_NEW_PRIVS, PR_SET_SECCOMP with SECCOMP_MODE_FILTER; and a look that it works.
        let ok = unsafe { prctl(38, 1, 0, 0, 0) == 0 && prctl(22, 2, &raw const f as usize, 0, 0) == 0 && syscall(437, 0, 0, 0, 0) == -1 };
        if ok && std::io::Error::last_os_error().raw_os_error() == Some(38) { Ok(()) } else { Err(std::io::Error::other("no seccomp filter")) }
    };
    unsafe { c.pre_exec(set) };
}

#[cfg(not(target_os = "linux"))]
fn without_openat2(_: &mut Command) {
    unreachable!()
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "linux", target_os = "macos"))))]
fn follows_no_link(walk: bool) {
    let dir = common::scratch(if walk { "fs-dir-walk" } else { "fs-dir-disk" });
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
    let exe = common::build_exe(if walk { "fsdirwalk" } else { "fsdir" }, PROGRAM, &[]).unwrap_or_else(|e| panic!("{e}"));
    let mut c = Command::new(&exe);
    if walk {
        without_openat2(&mut c);
    }
    let o = c.current_dir(&dir).output().unwrap();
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
    for (name, there) in [("link/secret", false), ("link", false), ("s/link", false), ("s/link/secret", false), ("gone", false), ("s/none", false), ("a/none", false), ("a", true), ("s", true), ("t/s", true), ("t/s/secret", true), (".", true)] {
        assert_eq!(line(&format!("exists {name}: ")), format!("exists {name}: {there}"));
    }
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

const RACE: &str = r#"use std.fs

struct Seen {
    good: Int
    refused: Int
    escaped: Int
}

fn main() {
    var s = Seen{good: 0, refused: 0, escaped: 0}
    let d = fs.dir("jail").unwrap()
    for i in 0..ROUNDS {
        // `here/s` is now a directory of the tree and now a link that leads out of it. `only` is outside alone.
        match d.read_text("here/s/secret") {
            ok(t) => if t == "inside" { s.good += 1 } else { s.escaped += 1 }
            err(_) => s.refused += 1
        }
        match d.read_text("here/s/deep/secret") {
            ok(t) => if t == "inside" { s.good += 1 } else { s.escaped += 1 }
            err(_) => s.refused += 1
        }
        for name in ["here/s/only", "here/s/deep/only"] {
            if d.exists(name) { s.escaped += 1 }
            if d.read_bytes(name).is_ok() { s.escaped += 1 }
            if d.remove(name).is_ok() { s.escaped += 1 }
            if d.rename(name, "taken").is_ok() { s.escaped += 1 }
        }
        if d.list_dir("here/s").unwrap_or([]).contains("only") { s.escaped += 1 }
        match d.dir("here/s") {
            ok(e) => {
                if e.exists("only") { s.escaped += 1 }
                e.close()
            }
            err(_) => {}
        }
        // What these make must be in the tree: the test looks outside when the program has ended.
        let _ = d.write_text("here/s/w{i % 4}", "x")
        let _ = d.append_text("here/s/deep/w", "")
        let _ = d.create_dir("here/s/made/two")
        let _ = d.write_text("file", "y")
        let _ = d.rename("file", "here/s/moved")
    }
    print("{s.good} {s.refused} {s.escaped}")
}
"#;

/// A part of the name is a directory of the tree and a link out of it in turns, as fast as another thread can rename them, while the program works through it.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "linux", target_os = "macos"))))]
fn race(walk: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = common::scratch(if walk { "fs-dir-race-walk" } else { "fs-dir-race" });
    let here = dir.join("jail/here");
    let out = dir.join("outside");
    for (d, text) in [(here.join("s"), "inside"), (out.clone(), "CANARY")] {
        std::fs::create_dir_all(d.join("deep")).unwrap();
        for f in ["secret", "deep/secret"] {
            std::fs::write(d.join(f), text).unwrap();
        }
    }
    for f in ["only", "deep/only"] {
        std::fs::write(out.join(f), "CANARY").unwrap();
    }
    link(&out, &here.join("link"));
    let src = RACE.replace("ROUNDS", if cfg!(windows) { "2000" } else { "20000" });
    let exe = common::build_exe(if walk { "fsdirracewalk" } else { "fsdirrace" }, &src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let stop = AtomicBool::new(false);
    let (o, turns) = std::thread::scope(|scope| {
        let swap = scope.spawn(|| {
            // (Windows refuses to move a directory while a file below it is open: again until it goes.)
            // `create_dir` makes the parents that are missing, so between two renames it may make an `s` of its own: that goes.
            let again = |a: &str, b: &str| {
                while std::fs::rename(here.join(a), here.join(b)).is_err() {
                    if b == "s" {
                        let _ = std::fs::remove_dir_all(here.join(b));
                    }
                }
            };
            let mut turns = 0;
            while !stop.load(Ordering::Relaxed) {
                again("s", "real");
                again("link", "s");
                std::thread::yield_now();
                again("s", "link");
                again("real", "s");
                std::thread::yield_now();
                turns += 1;
            }
            turns
        });
        let mut c = Command::new(&exe);
        if walk {
            without_openat2(&mut c);
        }
        let o = c.current_dir(&dir).output();
        stop.store(true, Ordering::Relaxed);
        (o.unwrap(), swap.join().unwrap())
    });
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let _ = std::fs::remove_file(here.join("link")).or_else(|_| std::fs::remove_dir(here.join("link")));
    let t = all_text(&o);
    assert!(o.status.success(), "{t}");
    let seen: Vec<u64> = t.split_whitespace().map(|w| w.parse().unwrap()).collect();
    println!("{turns} turns; good, refused, escaped: {seen:?}");
    assert_eq!(seen[2], 0, "a name led out of the directory: {t}");
    assert!(seen[0] > 0 && seen[1] > 0 && turns > 10, "nothing raced: {turns} turns, {t}");
    let mut names: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["deep", "only", "secret"], "something was made or removed outside");
    assert_eq!(std::fs::read_dir(out.join("deep")).unwrap().count(), 2, "something was made or removed outside");
    for f in ["secret", "only", "deep/secret", "deep/only"] {
        assert_eq!(std::fs::read_to_string(out.join(f)).unwrap(), "CANARY");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "linux", target_os = "macos"))))]
#[test]
fn a_name_that_becomes_a_link_while_it_is_used_leads_nowhere() {
    race(false);
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_becomes_a_link_while_it_is_used_leads_nowhere_without_openat2() {
    race(true);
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
    assert!(o.status.success() && t.contains("4 passed, 0 failed"), "{t}");
}
