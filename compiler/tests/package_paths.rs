//! The package and source tools stay inside the package: what a lock names is judged before it becomes a path, and no
//! command writes, removes or rewrites through a link (a symbolic link, or on Windows a junction) that a package holds.
//! Every directory is made in a scratch directory of the test; what lies "outside the package" lies there too.

mod common;

use common::lockpkg::{run, Out};
use std::path::{Path, PathBuf};

fn siq(dir: &Path, args: &[&str]) -> Out {
    run(dir, args, false)
}

/// A scratch directory, removed when the test ends; the links made in it are removed first, by themselves.
struct Scratch {
    dir: PathBuf,
    links: Vec<PathBuf>,
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = common::tmp_base().join(format!("siqod-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch { dir, links: Vec::new() }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")).replace("\r\n", "\n")
    }

    /// A link at `at` to the directory `target`: a junction on Windows (no privilege needed), a symbolic link elsewhere.
    fn link_dir(&mut self, target: &str, at: &str) {
        let (target, at) = (self.path(target), self.path(at));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &at).unwrap();
        #[cfg(windows)]
        {
            let back = |p: &Path| p.to_string_lossy().replace('/', "\\");
            let o = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &back(&at), &back(&target)]).output().unwrap();
            assert!(o.status.success(), "mklink failed");
        }
        self.links.push(at);
    }

    /// A symbolic link to a file; `false` when the system does not let the user make one (Windows without the privilege).
    fn link_file(&mut self, target: &str, at: &str) -> bool {
        let (target, at) = (self.path(target), self.path(at));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &at).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, &at).is_ok();
        if made {
            self.links.push(at);
        } else {
            eprintln!("skipped: this user may not make a symbolic link to a file");
        }
        made
    }

    fn unlink(&mut self) {
        for p in self.links.drain(..) {
            if std::fs::remove_file(&p).is_err() {
                let _ = std::fs::remove_dir(&p);
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.unlink();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn manifest(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{rest}")
}

/// `tidy` published into `reg`, and `app`, which has added it (so it has a lock, a vendored copy and a cached archive).
fn with_dependency(s: &Scratch) -> String {
    s.write("tidy/siq.toml", &manifest("tidy", ""));
    s.write("tidy/src/lib.sq", "pub fn one() -> Int {\n    1\n}\n");
    s.write("app/siq.toml", &manifest("app", ""));
    s.write("app/src/main.sq", "use tidy\nfn main() {\n    print(\"{tidy.one()}\")\n}\n");
    let reg = s.path("reg").to_string_lossy().replace('\\', "/");
    let o = siq(&s.path("tidy"), &["pkg", "publish", "--registry", &reg]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    let o = siq(&s.path("app"), &["add", "tidy", "--registry", &reg]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    let lock = s.read("app/siq.lock");
    lock.lines().find(|l| l.starts_with("dep tidy ")).unwrap().rsplit(' ').next().unwrap().to_string()
}

fn refused(o: &Out, what: &str) {
    assert_ne!(o.status, 0, "{what}: {}{}", o.out, o.err);
    assert!(o.err.contains("refused (link)"), "{what}: {}{}", o.out, o.err);
}

/// What lies outside: a file that must be there, byte for byte, after the command, and nothing beside it.
fn untouched(s: &Scratch, dir: &str, what: &str) {
    assert_eq!(s.read(&format!("{dir}/keep.txt")), "keep\n", "{what}");
    let names: Vec<_> = std::fs::read_dir(s.path(dir)).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 1, "{what}: {names:?}");
}

#[test]
fn a_lock_record_that_is_not_a_package_is_refused_before_it_is_a_path() {
    let s = Scratch::new("lock");
    let hash = with_dependency(&s);
    s.write("victim/keep.txt", "keep\n");
    // Nothing but the lock names the dependency and no registry is named: what is in the lock and the cache is all there is.
    s.write("app/siq.toml", &manifest("app", ""));
    s.write("app/src/main.sq", "fn main() {\n}\n");
    // The names are written so that, taken as a path, they would lead to `victim`, beside the package.
    let records = [
        format!("../../../victim 0.1.0 {hash}"),
        format!("..\\..\\..\\victim 0.1.0 {hash}"),
        format!("Tidy 0.1.0 {hash}"),
        format!("tidy ../../../victim {hash}"),
        "tidy 0.1.0 ../../../victim".to_string(),
        format!("tidy 0.1.0 {}", &hash[..63]),
    ];
    for record in &records {
        s.write("app/siq.lock", &format!("format 1\ndep {record}\n"));
        for args in [&["pkg", "fetch"][..], &["pkg", "fetch", "--force"], &["pkg", "verify"], &["pkg", "audit"], &["build"]] {
            let o = siq(&s.path("app"), args);
            assert_ne!(o.status, 0, "{record} {args:?}: {}{}", o.out, o.err);
            untouched(&s, "victim", record);
        }
    }
    // A name that is a device of Windows is a package name by its letters and never a directory.
    s.write("app/siq.lock", &format!("format 1\ndep nul 0.1.0 {hash}\n"));
    let o = siq(&s.path("app"), &["pkg", "fetch"]);
    assert_ne!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.err.contains("cannot be the name of a directory"), "{}", o.err);
}

#[test]
fn fetch_and_add_do_not_go_through_a_linked_directory() {
    for below in ["app/.siq", "app/.siq/pkg", "app/.siq/pkg/tidy", "app/.siq/cache"] {
        let mut s = Scratch::new(&format!("vendor-{}", below.replace(['/', '.'], "_")));
        with_dependency(&s);
        // What the link leads to looks like what the command would write there, with a file of its own.
        let inside = match below {
            "app/.siq" => "out/pkg/tidy/keep.txt",
            "app/.siq/pkg" => "out/tidy/keep.txt",
            _ => "out/keep.txt",
        };
        s.write(inside, "keep\n");
        std::fs::remove_dir_all(s.path(below)).unwrap();
        s.link_dir("out", below);
        let reg = s.path("reg").to_string_lossy().replace('\\', "/");
        let o = siq(&s.path("app"), &["pkg", "fetch", "--force", "--registry", &reg]);
        refused(&o, below);
        assert_eq!(s.read(inside), "keep\n", "{below}");
        let o = siq(&s.path("app"), &["add", "tidy", "--registry", &reg]);
        refused(&o, below);
        assert_eq!(s.read(inside), "keep\n", "{below}");
    }
}

#[test]
fn unpack_does_not_write_into_a_link() {
    let mut s = Scratch::new("unpack");
    s.write("tidy/siq.toml", &manifest("tidy", ""));
    s.write("tidy/src/lib.sq", "pub fn one() -> Int {\n    1\n}\n");
    let archive = s.path("tidy.siqpkg");
    let archive = archive.to_string_lossy();
    assert_eq!(siq(&s.path("tidy"), &["pkg", "pack", "-o", &archive]).status, 0);
    std::fs::create_dir_all(s.path("empty")).unwrap();
    s.link_dir("empty", "link");
    for into in ["link", "link/", "link/.", "./link//"] {
        let o = siq(&s.dir, &["pkg", "unpack", &archive, "--into", into]);
        refused(&o, into);
        assert_eq!(std::fs::read_dir(s.path("empty")).unwrap().count(), 0, "{into}");
    }
    // A link to nothing is a link too.
    std::fs::create_dir_all(s.path("gone")).unwrap();
    s.link_dir("gone", "dangling");
    std::fs::remove_dir(s.path("gone")).unwrap();
    let o = siq(&s.dir, &["pkg", "unpack", &archive, "--into", "dangling"]);
    refused(&o, "dangling");
    assert!(!s.path("gone").exists());
    // A directory that is really there and empty is written as before.
    std::fs::create_dir_all(s.path("plain")).unwrap();
    let o = siq(&s.dir, &["pkg", "unpack", &archive, "--into", "plain/"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(s.path("plain/src/lib.sq").is_file());
}

const UGLY: &str = "fn  x( )->Int{\n  let y=1\n    2\n}\n";

#[test]
fn fmt_fix_and_migrate_do_not_follow_links_under_src() {
    // `src` with a linked directory, then `src` itself a link.
    for (name, at) in [("dir", "tool/src/more"), ("src", "tool/src")] {
        let mut s = Scratch::new(&format!("fmt-{name}"));
        s.write("tool/siq.toml", &manifest("tool", ""));
        s.write("outside/x.sq", UGLY);
        if name == "dir" {
            s.write("tool/src/main.sq", "fn main( ) {\n}\n");
        } else {
            s.write("outside/main.sq", "fn main( ) {\n}\n");
        }
        s.link_dir("outside", at);
        let before = s.read("tool/src/main.sq");
        for args in [&["fmt"][..], &["fmt", "--check"], &["fix"], &["fix", "--all"], &["migrate", "--to", "2028"]] {
            let o = siq(&s.path("tool"), args);
            refused(&o, &format!("{name} {args:?}"));
            assert_eq!(o.status, 2, "{args:?}: {}{}", o.out, o.err);
            assert_eq!(s.read("outside/x.sq"), UGLY, "{name} {args:?}");
            assert_eq!(s.read("tool/src/main.sq"), before, "{name} {args:?}: nothing is written");
            assert!(s.read("tool/siq.toml").contains("2027"), "{args:?}");
        }
    }
}

#[test]
fn fmt_and_fix_do_not_write_through_a_linked_file() {
    let mut s = Scratch::new("fmt-file");
    s.write("tool/siq.toml", &manifest("tool", ""));
    s.write("tool/src/main.sq", "fn main() {\n}\n");
    s.write("outside/x.sq", UGLY);
    if !s.link_file("outside/x.sq", "tool/src/x.sq") {
        return;
    }
    for args in [&["fmt"][..], &["fix", "--all"]] {
        let o = siq(&s.path("tool"), args);
        refused(&o, &format!("{args:?}"));
        assert_eq!(s.read("outside/x.sq"), UGLY, "{args:?}");
    }
}

#[test]
fn pack_lock_and_audit_do_not_read_through_a_link() {
    // A path dependency whose sources are behind a link: what would be pinned is not what would be built.
    let mut s = Scratch::new("read");
    s.write("dep/siq.toml", &manifest("dep", ""));
    s.write("dep/src/lib.sq", "pub fn one() -> Int {\n    1\n}\n");
    s.write("outside/more.sq", "pub fn two() -> Int {\n    2\n}\n");
    s.link_dir("outside", "dep/src/more");
    s.write("app/siq.toml", &manifest("app", "\n[deps]\ndep = { path = \"../dep\" }\n"));
    s.write("app/src/main.sq", "use dep\nfn main() {\n    print(\"{dep.one()}\")\n}\n");
    for args in [&["lock"][..], &["check"], &["build"]] {
        let o = siq(&s.path("app"), args);
        refused(&o, &format!("{args:?}"));
    }
    assert!(!s.path("app/siq.lock").exists(), "nothing was pinned");
    // The package's own sources, for the commands that read them all.
    for args in [&["lock", "--release"][..], &["audit"], &["pkg", "pack"]] {
        s.write("dep/siq.lock", "format 2\n");
        let o = siq(&s.path("dep"), args);
        assert_ne!(o.status, 0, "{args:?}: {}{}", o.out, o.err);
        assert!(o.err.contains("is a link"), "{args:?}: {}{}", o.out, o.err);
    }
}

#[test]
fn a_linked_target_directory_is_not_written_by_the_tools_that_choose_the_name() {
    let mut s = Scratch::new("target");
    s.write("tool/siq.toml", &manifest("tool", ""));
    s.write("tool/src/main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    s.write("out/keep.txt", "keep\n");
    s.link_dir("out", "tool/target");
    for args in [&["build"][..], &["pkg", "pack"]] {
        let o = siq(&s.path("tool"), args);
        refused(&o, &format!("{args:?}"));
        untouched(&s, "out", &format!("{args:?}"));
    }
    // A name the user gives is the user's.
    let o = siq(&s.path("tool"), &["build", "-o", "target/named.bin"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(s.path("out/named.bin").is_file());
}

#[test]
fn a_linked_lock_is_not_written_through() {
    let mut s = Scratch::new("lockfile");
    with_dependency(&s);
    // A lock that reads well, with a line of its own that a rewrite would drop.
    let outside = format!("{}# outside\n", s.read("app/siq.lock"));
    s.write("outside.txt", &outside);
    std::fs::remove_file(s.path("app/siq.lock")).unwrap();
    if !s.link_file("outside.txt", "app/siq.lock") {
        return;
    }
    let o = siq(&s.path("app"), &["lock"]);
    refused(&o, "lock");
    assert_eq!(s.read("outside.txt"), outside);
}

#[test]
fn saved_inputs_and_snapshots_are_not_written_through_a_link() {
    let mut s = Scratch::new("testdata");
    s.write("tool/siq.toml", &manifest("tool", ""));
    s.write("tool/src/main.sq", "fn main() {\n}\n\n@snapshot\ntest \"shown\" {\n    print(\"hi\")\n}\n");
    s.write("out/keep.txt", "keep\n");
    s.link_dir("out", "tool/src/testdata/snap");
    let o = siq(&s.path("tool"), &["test", "--accept"]);
    assert_ne!(o.status, 0, "{}{}", o.out, o.err);
    untouched(&s, "out", "snapshot");
}

/// The names in a test's memory file system are the test's own: what `--keep-fs` writes of it stays in the directory asked for.
#[test]
fn kept_files_of_a_simulation_stay_in_their_directory() {
    let s = Scratch::new("keepfs");
    s.write("t.sq", "test \"kept\" {\n    with fs = fs.memory() {\n        let _w = fs.write_text(\"..\\\\..\\\\escaped.txt\", \"x\")\n        let _v = fs.write_text(\"inner.txt\", \"y\")\n        assert(1 == 2)\n    }\n}\n");
    let o = siq(&s.dir, &["test", "t.sq", "--sim", "--seed", "1", "--keep-fs", "deep/er"]);
    assert_ne!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(s.read("deep/er/seed-1/inner.txt"), "y", "{}{}", o.out, o.err);
    assert!(!s.path("deep/escaped.txt").exists(), "{}{}", o.out, o.err);
    assert!(o.err.contains("is not written"), "{}{}", o.out, o.err);
}

/// The root package is held to what a dependency is: `check`, `run`, `build` and `test` do not read a source through a link,
/// whether `src` itself or a module directory below it is one.
#[test]
fn a_linked_source_of_the_root_package_is_refused() {
    let mut s = Scratch::new("root-src");
    let manifest = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n");
    s.write("outside/main.sq", "fn main() {\n    print(\"OUTSIDE\")\n}\n");
    s.write("outside/more/x.sq", "pub fn v() -> Int {\n    7\n}\n");
    s.write("tool/siq.toml", &manifest("tool"));
    s.link_dir("outside", "tool/src");
    s.write("tool2/siq.toml", &manifest("tool2"));
    s.write("tool2/src/main.sq", "use pkg.more.x\nfn main() {\n    print(x.v())\n}\n");
    s.link_dir("outside/more", "tool2/src/more");
    for pkg in ["tool", "tool2"] {
        let dir = s.path(pkg);
        for args in [&["check"][..], &["check", "src/main.sq"], &["run"], &["build"], &["test"]] {
            let o = siq(&dir, args);
            let said = format!("{}{}", o.out, o.err);
            assert!(o.status != 0 && said.contains("refused (link)") && !said.contains("OUTSIDE\n"), "{pkg} {args:?}: {said}");
        }
        let built: Vec<_> = std::fs::read_dir(dir.join("target")).into_iter().flatten().flatten().filter(|e| e.path().is_file()).collect();
        assert!(built.is_empty(), "{pkg}: something was built: {built:?}");
    }
    // A linked source file is refused as a linked directory is.
    s.write("tool3/siq.toml", &manifest("tool3"));
    s.write("tool3/src/keep.sq", "pub fn k() -> Int {\n    1\n}\n");
    if s.link_file("outside/main.sq", "tool3/src/main.sq") {
        let o = siq(&s.path("tool3"), &["run"]);
        assert!(o.status != 0 && o.err.contains("refused (link)") && !o.out.contains("OUTSIDE"), "{}{}", o.out, o.err);
    }
    // Where the user keeps the package is the user's choice: a root that is itself reached through a link works.
    s.write("real/siq.toml", &manifest("real"));
    s.write("real/src/main.sq", "fn main() {\n    print(\"inside\")\n}\n");
    s.link_dir("real", "through");
    for args in [&["check"][..], &["run"]] {
        let o = siq(&s.path("through"), args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.out, o.err);
    }
    s.unlink();
}
