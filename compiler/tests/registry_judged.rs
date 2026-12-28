//! What a registry says is judged against what its archives hold, a command that is refused leaves nothing behind, and a name that is not ASCII is a refusal like any other.
//! The registries are written by hand here, so that an index line and its archive can differ.

mod common;

use common::lockpkg::{run, Out};
use std::path::{Path, PathBuf};

fn siq(dir: &Path, args: &[&str]) -> Out {
    run(dir, args, false)
}

fn write(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn read(p: PathBuf) -> String {
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).replace("\r\n", "\n")
}

/// Every file and directory below `dir` with the bytes of the files, sorted: what a refused command must leave as it was.
fn only_the_lock(target: &Path) -> bool {
    std::fs::read_dir(target).unwrap().all(|e| e.unwrap().file_name() == "siq-pkg.lock")
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            // The lock `siq add` and `siq pkg fetch` take in `target/` is no part of what the package is.
            if rel.is_empty() && e.file_name() == "target" && only_the_lock(&e.path()) {
                continue;
            }
            let at = format!("{rel}/{}", e.file_name().to_string_lossy());
            if e.file_type().unwrap().is_dir() {
                out.push((at.clone(), Vec::new()));
                walk(&e.path(), &at, out);
            } else {
                out.push((at, std::fs::read(e.path()).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out.sort();
    out
}

const PURE: &str = "pub fn one() -> Int {\n    1\n}\n";
const WITH_FS: &str = "pub fn one() -> Int {\n    1\n}\n\npub fn there() -> Bool !fs {\n    fs.exists(\"x\")\n}\n";

fn toml(name: &str, version: &str, allow: &str, deps: &str) -> String {
    let caps = if allow.is_empty() { String::new() } else { format!("\n[caps]\nallow = [{allow}]\n") };
    let deps = if deps.is_empty() { String::new() } else { format!("\n[deps]\n{deps}\n") };
    format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2027\"\n{caps}{deps}")
}

/// One release as its archive holds it, and the fields of its index line, which a test may change.
struct Release {
    name: String,
    version: String,
    stream: Vec<u8>,
    caps: String,
    uses: String,
    deps: String,
    extra: String,
}

fn list(quoted: &str) -> String {
    let s = quoted.replace(['"', ' '], "");
    if s.is_empty() { "-".to_string() } else { s }
}

/// `allow` and `deps` are written into the manifest as they are; `uses` is what `src` declares.
fn release(name: &str, version: &str, allow: &str, deps: &str, src: &str, uses: &str) -> Release {
    let manifest = toml(name, version, allow, deps);
    let mut stream = Vec::new();
    for (file, body) in [("siq.toml", manifest.as_str()), ("src/lib.sq", src)] {
        stream.extend_from_slice(format!("{file}\0{}\0{body}", body.len()).as_bytes());
    }
    let mut asked: Vec<String> = deps.lines().map(|l| l.replace(" = ", "@").replace('"', "")).collect();
    asked.sort();
    Release { name: name.into(), version: version.into(), stream, caps: list(allow), uses: list(uses), deps: if asked.is_empty() { "-".into() } else { asked.join(",") }, extra: String::new() }
}

impl Release {
    fn hash(&self) -> String {
        common::sha256::hex(&common::sha256::sha256(&self.stream))
    }

    fn archive(&self) -> Vec<u8> {
        let mut v = b"SIQPKG\x01\x00".to_vec();
        v.extend_from_slice(&self.stream);
        v
    }
}

/// A registry with these releases, in this order.
fn registry(dir: &Path, releases: &[&Release]) -> String {
    let _ = std::fs::remove_dir_all(dir);
    for d in ["index", "blobs", "sbom"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    write(dir, "registry.toml", "format = 1\nkind = \"directory\"\n");
    for r in releases {
        let file = dir.join("index").join(if r.name.len() > 1 { &r.name[..2] } else { &r.name }).join(&r.name);
        let had = std::fs::read_to_string(&file).unwrap_or(format!("format 1\npackage {}\n", r.name));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("{had}release {} {} size={} edition=2027 caps={} uses={} deps={}{}\n", r.version, r.hash(), r.stream.len(), r.caps, r.uses, r.deps, r.extra)).unwrap();
        write(dir, &format!("blobs/{}.siqpkg", r.hash()), r.archive());
    }
    dir.to_str().unwrap().replace('\\', "/")
}

fn app(root: &Path, allow: &str, deps: &str) -> PathBuf {
    write(root, "app/siq.toml", toml("app", "0.1.0", allow, deps));
    write(root, "app/src/main.sq", "fn main() {\n}\n");
    root.join("app")
}

fn ok(o: &Out) {
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
}

/// Refused with an error (not a trap, whose status is 101) that has these words.
fn refused(o: &Out, words: &str) {
    assert!(o.status == 1 || o.status == 2, "status {}: {}{}", o.status, o.out, o.err);
    assert!(o.err.contains(words) || o.out.contains(words), "wanted `{words}` in {}{}", o.out, o.err);
}

/// A link to a directory: on Windows a junction, which needs no privilege.
fn link_dir(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    {
        let back = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let o = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &back(at), &back(target)]).output().unwrap();
        assert!(o.status.success(), "mklink failed");
    }
}

fn unlink_dir(at: &Path) {
    let _ = std::fs::remove_file(at).or_else(|_| std::fs::remove_dir(at));
}

#[test]
fn a_held_release_that_cannot_be_read_is_not_taken_for_what_it_was_granted() {
    let root = common::scratch("judged-held");
    let old = release("tidy", "0.1.0", "", "", PURE, "");
    let new = release("tidy", "0.1.1", "\"net\"", "", PURE, "");
    let reg = registry(&root.join("reg"), &[&old]);
    let user = app(&root, "\"net\"", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--grant", "net"]));
    // A fresh checkout (no `.siq`), and a registry that has only the next release: the lock says what was granted, not what 0.1.0 declared.
    std::fs::remove_dir_all(user.join(".siq")).unwrap();
    registry(&root.join("reg"), &[&new]);
    let before = tree(&user);
    let o = siq(&user, &["add", "tidy", "--registry", &reg]);
    refused(&o, "`tidy` 0.1.0 -> 0.1.1 gains net");
    assert!(o.err.contains("cannot be read") && o.err.contains("--accept-cap tidy:net"), "{}", o.err);
    assert_eq!(tree(&user), before);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-cap", "tidy:net"]));
    // An archive in the cache is enough to read it by.
    let user = app(&root, "\"net\"", "");
    std::fs::remove_dir_all(user.join(".siq")).unwrap();
    std::fs::remove_file(user.join("siq.lock")).unwrap();
    registry(&root.join("reg"), &[&release("tidy", "0.1.0", "\"net\"", "", PURE, "")]);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--grant", "net"]));
    std::fs::remove_dir_all(user.join(".siq/pkg")).unwrap();
    registry(&root.join("reg"), &[&new]);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
}

#[test]
fn an_index_line_that_is_not_what_its_archive_says_is_refused() {
    let root = common::scratch("judged-line");
    let old = release("tidy", "0.1.0", "", "", PURE, "");
    let other = release("other", "0.1.0", "", "", PURE, "");
    let user = app(&root, "\"fs\"", "");
    let reg = registry(&root.join("reg"), &[&old]);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--grant", "fs"]));
    let before = tree(&user);
    let truth = || release("tidy", "0.1.1", "\"fs\"", "other = \"0.1.0\"", WITH_FS, "fs");
    type Change = fn(&mut Release);
    let lies: [(&str, Change); 3] = [
        ("caps=- in the index, caps=fs in the archive", |r| r.caps = "-".into()),
        ("deps=- in the index, deps=other@0.1.0 in the archive", |r| r.deps = "-".into()),
        ("size=7 in the index", |r| r.extra = " size=7".into()),
    ];
    for (words, lie) in lies {
        let mut r = truth();
        lie(&mut r);
        registry(&root.join("reg"), &[&old, &r, &other]);
        refused(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-caps"]), words);
        assert_eq!(tree(&user), before, "{words}");
        // The audit reads the archive of a release that is not taken, not only its line.
        refused(&siq(&user, &["pkg", "audit", "--registry", &reg]), words);
    }
    // A line that leaves out what the code uses does not hide the gain, which is read from the archive.
    let mut r = release("tidy", "0.1.1", "", "", WITH_FS, "");
    registry(&root.join("reg"), &[&old, &r]);
    refused(&siq(&user, &["add", "tidy", "--registry", &reg]), "`tidy` 0.1.0 -> 0.1.1 gains fs");
    let o = siq(&user, &["pkg", "audit", "--registry", &reg]);
    refused(&o, "FLAGGED: 0.1.1 (not taken) gains fs");
    assert!(o.out.contains("the index line of 0.1.1 leaves out fs"), "{}", o.out);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-caps"]));
    refused(&siq(&user, &["pkg", "verify", "--registry", &reg]), "leaves out fs");
    r.uses = "fs".into();
    registry(&root.join("reg"), &[&old, &r]);
    ok(&siq(&user, &["pkg", "verify", "--registry", &reg]));
    // One that lists an effect the code does not use says something else than the archive too.
    r.uses = "fs,net".into();
    registry(&root.join("reg"), &[&old, &r]);
    for command in ["verify", "audit"] {
        let o = siq(&user, &["pkg", command, "--registry", &reg]);
        refused(&o, "lists net, which the code of the release does not declare");
        assert!(!o.out.contains("leaves out"), "{}", o.out);
    }
    // `verify` compares the line of the release that is held with its archive.
    r.caps = "net".into();
    registry(&root.join("reg"), &[&old, &r]);
    refused(&siq(&user, &["pkg", "verify", "--registry", &reg]), "caps=net in the index, caps=- in the archive");
}

#[test]
fn a_release_names_its_dependencies_by_version_only() {
    let root = common::scratch("judged-path");
    write(&root, "beside/siq.toml", toml("beside", "0.1.0", "", ""));
    write(&root, "beside/src/lib.sq", PURE);
    let r = Release { deps: "-".into(), ..release("tidy", "0.1.0", "", "beside = { path = \"../../../../beside\" }", PURE, "") };
    let reg = registry(&root.join("reg"), &[&r]);
    let user = app(&root, "", "");
    let before = tree(&user);
    refused(&siq(&user, &["add", "tidy", "--registry", &reg]), "`beside` of `tidy` is a path dependency");
    assert_eq!(tree(&user), before);
    refused(&siq(&user, &["pkg", "unpack", &format!("{reg}/blobs/none.siqpkg")]), "cannot read");
    // A copy that is there, with a lock that pins it, is judged the same when it is loaded or fetched.
    let user = app(&root, "", &format!("tidy = {{ version = \"0.1.0\", registry = \"{reg}\" }}"));
    write(&user, "siq.lock", format!("format 2\ndep tidy 0.1.0 {}\ncaps tidy\nuses tidy\n", r.hash()));
    refused(&siq(&user, &["pkg", "fetch"]), "is a path dependency");
    write(&user, ".siq/pkg/tidy/siq.toml", toml("tidy", "0.1.0", "", "beside = { path = \"../../../../beside\" }"));
    write(&user, ".siq/pkg/tidy/src/lib.sq", PURE);
    for args in [&["check"][..], &["lock"], &["pkg", "audit"], &["pkg", "verify"]] {
        refused(&siq(&user, args), "`beside` of `tidy` is a path dependency");
    }
    // Your own package still has path dependencies.
    let user = app(&root, "", "beside = { path = \"../beside\" }");
    std::fs::remove_file(user.join("siq.lock")).unwrap();
    ok(&siq(&user, &["check"]));
}

#[test]
fn a_copy_that_a_release_brings_along_is_not_its_dependency() {
    let root = common::scratch("judged-nested");
    // `tidy` embeds the files of a package `other` in a `.siq/pkg` of its own; the build takes the `other` of the registry.
    let other = release("other", "0.1.0", "", "", PURE, "");
    let mut tidy = release("tidy", "0.1.0", "", "other = \"0.1.0\"", "", "");
    let manifest = toml("tidy", "0.1.0", "", "other = \"0.1.0\"");
    let src = "const A: Bytes = comptime embed(\"../.siq/pkg/other/siq.toml\")\nconst B: Bytes = comptime embed(\"../.siq/pkg/other/src/lib.sq\")\n";
    let (inner, code) = (toml("other", "0.1.0", "", ""), "pub fn one() -> Int {\n    2\n}\n");
    tidy.stream.clear();
    for (file, body) in [("siq.toml", manifest.as_str()), ("src/lib.sq", src), ("embed .siq/pkg/other/siq.toml", inner.as_str()), ("embed .siq/pkg/other/src/lib.sq", code)] {
        tidy.stream.extend_from_slice(format!("{file}\0{}\0{body}", body.len()).as_bytes());
    }
    let reg = registry(&root.join("reg"), &[&other, &tidy]);
    let user = app(&root, "", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    assert!(read(user.join("siq.lock")).contains(&format!("dep other 0.1.0 {}", other.hash())), "{}", read(user.join("siq.lock")));
}

#[test]
fn unpack_does_not_write_through_a_link_on_the_way_to_its_target() {
    let root = common::scratch("judged-into");
    write(&root, "a.siqpkg", release("tidy", "0.1.0", "", "", PURE, "").archive());
    write(&root, "outside/keep.txt", "keep\n");
    std::fs::create_dir_all(root.join("tree")).unwrap();
    let at = root.join("tree/way");
    link_dir(&root.join("outside"), &at);
    let before = tree(&root.join("outside"));
    let absolute = root.join("tree/way/new").to_string_lossy().to_string();
    for into in ["tree/way", "tree/way/", "tree/way/new", "tree/way/new/.", "tree/way/new/deeper", "./tree/way/new", "tree/way/../new", &absolute] {
        refused(&siq(&root, &["pkg", "unpack", "a.siqpkg", "--into", into]), "refused (link)");
        assert_eq!(tree(&root.join("outside")), before, "{into}");
    }
    // Where the user keeps the directory is the user's choice: an absolute path to elsewhere may lead through a link.
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    ok(&siq(&elsewhere, &["pkg", "unpack", "../a.siqpkg", "--into", &absolute]));
    unlink_dir(&at);
    ok(&siq(&root, &["pkg", "unpack", "a.siqpkg", "--into", "tree/new/deeper"]));
}

#[test]
fn another_archive_of_the_held_version_is_asked_about_as_another_release() {
    let root = common::scratch("judged-same");
    let held = release("tidy", "0.1.0", "", "", PURE, "");
    let reg = registry(&root.join("reg"), &[&held]);
    let user = app(&root, "\"net\"", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--grant", "net"]));
    registry(&root.join("reg"), &[&release("tidy", "0.1.0", "\"net\"", "", PURE, "")]);
    let before = tree(&user);
    let o = siq(&user, &["pkg", "audit", "--registry", &reg]);
    refused(&o, "holds another archive of 0.1.0");
    assert!(o.out.contains("gains net over the one held"), "{}", o.out);
    refused(&siq(&user, &["add", "tidy", "--registry", &reg]), "--accept-registry");
    let o = siq(&user, &["add", "tidy", "--registry", &reg, "--accept-registry"]);
    refused(&o, "another archive of `tidy` 0.1.0");
    assert!(o.err.contains("gains net") && o.err.contains("--accept-cap tidy:net"), "{}", o.err);
    refused(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-cap", "tidy:net"]), "--accept-registry");
    assert_eq!(tree(&user), before);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-registry", "--accept-cap", "tidy:net"]));
    ok(&siq(&user, &["pkg", "audit", "--registry", &reg]));
}

#[test]
fn adding_one_package_does_not_take_the_growth_of_another() {
    let root = common::scratch("judged-ceiling");
    write(&root, "beside/siq.toml", toml("beside", "0.1.0", "", ""));
    write(&root, "beside/src/lib.sq", PURE);
    let reg = registry(&root.join("reg"), &[&release("tidy", "0.1.0", "", "", PURE, "")]);
    let user = app(&root, "\"net\"", "beside = { path = \"../beside\" }");
    ok(&siq(&user, &["lock"]));
    app(&root, "\"net\"", "beside = { path = \"../beside\", caps = [\"net\"] }");
    let before = tree(&user);
    refused(&siq(&user, &["add", "tidy", "--registry", &reg]), "`--accept-cap beside:net` takes it");
    refused(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-cap", "beside:net", "--accept-cap", "tidy:fs"]), "`--accept-cap tidy:fs`: no dependency gains");
    assert_eq!(tree(&user), before);
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--accept-cap", "beside:net"]));
    // What `--grant` gives the package that is added needs no second yes.
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--grant", "net"]));
    assert!(read(user.join("siq.lock")).contains("caps tidy net"), "{}", read(user.join("siq.lock")));
}

#[test]
fn audit_and_the_bill_read_the_copy_that_a_build_compiles() {
    let root = common::scratch("judged-audit");
    let reg = registry(&root.join("reg"), &[&release("tidy", "0.1.0", "", "", PURE, "")]);
    let user = app(&root, "", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    ok(&siq(&user, &["pkg", "audit"]));
    ok(&siq(&user, &["pkg", "sbom"]));
    write(&user, ".siq/pkg/tidy/src/lib.sq", WITH_FS);
    for args in [&["pkg", "audit"][..], &["pkg", "audit", "--registry", &reg]] {
        let o = siq(&user, args);
        refused(&o, "uses fs");
        assert!(o.out.contains("FLAGGED: the copy in") && o.out.contains("does not declare it"), "{}", o.out);
        assert!(!o.out.contains("another archive"), "the registry has what the lock pins: {}", o.out);
    }
    refused(&siq(&user, &["pkg", "sbom"]), "`siq pkg verify` says what changed");
    // A path dependency is yours to edit: the audit says that it changed, and says what is there.
    write(&root, "beside/siq.toml", toml("beside", "0.1.0", "", ""));
    write(&root, "beside/src/lib.sq", PURE);
    let user = app(&root, "", "beside = { path = \"../beside\" }");
    std::fs::remove_file(user.join("siq.lock")).unwrap();
    ok(&siq(&user, &["lock"]));
    write(&root, "beside/src/lib.sq", WITH_FS);
    let o = siq(&user, &["pkg", "audit"]);
    ok(&o);
    assert!(o.out.contains("uses fs") && o.out.contains("warning: changed since siq.lock"), "{}", o.out);
}

#[test]
fn pack_refuses_a_directory_named_like_a_secret() {
    let root = common::scratch("judged-secret");
    for (name, packs) in [("src/.env", false), ("secrets", false), ("src/credentials", false), ("deploy.key", false), ("src/token", true), ("src/tokens", true), ("src/environment", true)] {
        let p = root.join("tidy");
        let _ = std::fs::remove_dir_all(&p);
        write(&p, "siq.toml", toml("tidy", "0.1.0", "", ""));
        write(&p, "src/lib.sq", PURE);
        write(&p, &format!("{name}/part.sq"), PURE);
        let o = siq(&p, &["pkg", "pack"]);
        if packs {
            ok(&o);
        } else {
            refused(&o, &format!("`{name}` looks like a directory of secrets"));
        }
    }
}

#[test]
fn a_name_that_is_not_ascii_is_refused_and_not_a_trap() {
    let root = common::scratch("judged-names");
    let mut r = release("tidy", "0.1.0", "", "", PURE, "");
    r.extra = " \u{e9}=x \u{e9}\u{e9}".into();
    let reg = registry(&root.join("reg"), &[&r]);
    let user = app(&root, "", "");
    for name in ["\u{e9}@1.0", "\u{e9}", "a\u{e9}b@1", "@", "\u{1f600}@\u{e9}"] {
        refused(&siq(&user, &["add", name, "--registry", &reg]), "is not a package name");
        if !name.contains('@') {
            refused(&siq(&user, &["pkg", "name", name]), "is not a package name");
            refused(&siq(&user, &["pkg", "name", name, "--registry", &reg]), "is not a package name");
        }
    }
    refused(&siq(&user, &["add", "tidy@\u{e9}", "--registry", &reg]), "must look like");
    // A field of an index line that is not known is ignored, whatever letters it has; the name of a dependency is judged.
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    for deps in ["\u{e9}@1.0", "@1.0", "Upper@1.0", "\u{e9}"] {
        r.deps = deps.into();
        registry(&root.join("reg"), &[&r]);
        refused(&siq(&user, &["add", "tidy", "--registry", &reg]), "not a package name");
    }
}

#[test]
fn a_file_name_with_other_letters_is_packed_and_unpacked() {
    let root = common::scratch("judged-files");
    let p = root.join("tidy");
    write(&p, "siq.toml", toml("tidy", "0.1.0", "", ""));
    write(&p, "src/lib.sq", "pub fn one() -> Int {\n    (comptime embed(\"\u{e9}\u{e9}.txt\")).len()\n}\n");
    write(&p, "src/\u{e9}.sq", PURE);
    write(&p, "src/\u{e9}\u{e9}.txt", "x");
    ok(&siq(&p, &["pkg", "pack", "-o", "../a.siqpkg"]));
    ok(&siq(&root, &["pkg", "unpack", "a.siqpkg", "--into", "out"]));
    assert_eq!(read(root.join("out/src/\u{e9}.sq")), PURE);
    assert_eq!(read(root.join("out/src/\u{e9}\u{e9}.txt")), "x");
    // The names of devices with a digit that is a superscript are still refused.
    let mut r = release("tidy", "0.1.0", "", "", PURE, "");
    r.stream.extend_from_slice("src/COM\u{b2}.txt\x000\0".as_bytes());
    write(&root, "b.siqpkg", r.archive());
    refused(&siq(&root, &["pkg", "unpack", "b.siqpkg"]), "a Windows device");
    // The tools that take a path apart at `/src/` do so at the byte, in a directory with such a name too.
    let q = root.join("d\u{e9}\u{e9}p");
    write(&q, "siq.toml", toml("deep", "0.1.0", "", ""));
    write(&q, "src/part.sq", PURE);
    write(&q, "src/main.sq", "fn main() {\n    print(part.one())\n}\n");
    let file = q.join("src/main.sq").to_string_lossy().to_string();
    let o = siq(&root, &["check", &file]);
    refused(&o, "E0200");
    assert!(format!("{}{}", o.out, o.err).contains("use pkg.part"), "{}{}", o.out, o.err);
}

#[test]
fn a_file_missing_from_the_copy_is_found_when_it_was_empty() {
    let root = common::scratch("judged-empty");
    let src = "pub fn size() -> Int {\n    (comptime embed(\"data/empty\")).len() + (comptime embed(\"data/full\")).len()\n}\n";
    write(&root, "tidy/siq.toml", toml("tidy", "0.1.0", "", ""));
    write(&root, "tidy/src/lib.sq", src);
    write(&root, "tidy/src/data/empty", "");
    write(&root, "tidy/src/data/full", "a\r\nb");
    let reg = root.join("reg").to_str().unwrap().to_string();
    ok(&siq(&root.join("tidy"), &["pkg", "publish", "--registry", &reg]));
    let user = app(&root, "", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    ok(&siq(&user, &["pkg", "verify", "--registry", &reg]));
    let copy = user.join(".siq/pkg/tidy/src/data");
    std::fs::remove_file(copy.join("empty")).unwrap();
    let o = siq(&user, &["pkg", "verify"]);
    refused(&o, "`src/data/empty` of the archive is missing in the copy");
    assert!(o.out.contains("the copy was changed"), "the hash of a package that lost a file is not the hash of the whole one: {}", o.out);
    refused(&siq(&user, &["check"]), "hashes to");
    ok(&siq(&user, &["pkg", "fetch"]));
    ok(&siq(&user, &["pkg", "verify"]));
    // An embedded file is compared as bytes, line ends too.
    std::fs::write(copy.join("full"), "a\nb").unwrap();
    refused(&siq(&user, &["pkg", "verify"]), "`src/data/full` differs from the archive");
    // And a package that lacks a file it embeds is not packed.
    std::fs::remove_file(root.join("tidy/src/data/empty")).unwrap();
    refused(&siq(&root.join("tidy"), &["pkg", "pack"]), "cannot read `src/data/empty`");
}

#[test]
fn a_release_that_a_higher_one_replaced_brings_nothing_into_the_build() {
    let root = common::scratch("judged-solve");
    let r = |name: &str, version: &str, deps: &str| release(name, version, "", deps, PURE, "");
    let locked = |user: &Path| -> Vec<String> { read(user.join("siq.lock")).lines().filter(|l| l.starts_with("dep ")).map(|l| l.split(' ').skip(1).take(2).collect::<Vec<_>>().join(" ")).collect() };
    let mut round = 0;
    let mut solve = |releases: &[Release], first: &str, then: &str| -> (Out, PathBuf) {
        round += 1;
        let at = root.join(format!("r{round}"));
        let reg = registry(&at.join("reg"), &releases.iter().collect::<Vec<_>>());
        let user = app(&at, "", &format!("{first} = \"0.1.0\""));
        (siq(&user, &["add", then, "--registry", &reg]), user)
    };
    // `x` 0.1.0 asks for y 1 and x 0.1.1, which the build holds, for y 2. The same from either side, and with the names the other way round.
    for (a, z) in [("a", "z"), ("z", "a")] {
        for (first, then) in [("a", "z"), ("z", "a")] {
            let set = [r(a, "0.1.0", "x = \"0.1.0\""), r(z, "0.1.0", "x = \"0.1.1\""), r("x", "0.1.0", "y = \"1.0.0\""), r("x", "0.1.1", "y = \"2.0.0\""), r("y", "1.0.0", ""), r("y", "2.0.0", "")];
            let (o, user) = solve(&set, first, then);
            ok(&o);
            assert_eq!(locked(&user), ["a 0.1.0", "x 0.1.1", "y 2.0.0", "z 0.1.0"]);
        }
    }
    // What a replaced release asked for need not exist.
    let (o, user) = solve(&[r("a", "0.1.0", "x = \"0.1.0\""), r("z", "0.1.0", "x = \"0.1.1\""), r("x", "0.1.0", "ghost = \"0.1.0\""), r("x", "0.1.1", "")], "a", "z");
    ok(&o);
    assert_eq!(locked(&user), ["a 0.1.0", "x 0.1.1", "z 0.1.0"]);
    // The raise that a replaced release asked for stands (without it the selection would go round for ever): x 0.1.0 -> w 0.1.1 -> x 0.1.1 -> w. What is selected there is a
    // ring of packages, which is said, and nothing is written.
    let (o, user) = solve(&[r("a", "0.1.0", "x = \"0.1.0\""), r("b", "0.1.0", ""), r("x", "0.1.0", "w = \"0.1.1\""), r("w", "0.1.0", ""), r("w", "0.1.1", "x = \"0.1.1\""), r("x", "0.1.1", "w = \"0.1.0\"")], "a", "b");
    refused(&o, "packages depend on each other: app -> a -> x -> w -> x");
    assert!(!user.join(".siq").exists() && !user.join("siq.lock").exists());
    // And when the higher release does not ask for `w` at all, `w` has raised it and is not in the build.
    let (o, user) = solve(&[r("a", "0.1.0", "x = \"0.1.0\""), r("b", "0.1.0", ""), r("x", "0.1.0", "w = \"0.1.0\""), r("w", "0.1.0", "x = \"0.1.1\""), r("x", "0.1.1", "")], "a", "b");
    ok(&o);
    assert_eq!(locked(&user), ["a 0.1.0", "b 0.1.0", "x 0.1.1"]);
    // Two lines that the build does hold are still an error with both paths, and so is a name the build needs and the registry lacks.
    let (o, _) = solve(&[r("a", "0.1.0", "y = \"1.0.0\""), r("z", "0.1.0", "y = \"2.0.0\""), r("y", "1.0.0", ""), r("y", "2.0.0", "")], "a", "z");
    refused(&o, "two breaking lines of `y`");
    assert!(o.err.contains("app -> a 0.1.0") && o.err.contains("app -> z 0.1.0"), "{}", o.err);
    let (o, _) = solve(&[r("a", "0.1.0", "ghost = \"0.1.0\""), r("z", "0.1.0", "")], "a", "z");
    refused(&o, "the registry has no package `ghost`");
}

#[test]
fn a_refused_lock_release_leaves_the_lock_as_it_was() {
    let root = common::scratch("judged-release");
    write(&root, "beside/siq.toml", toml("beside", "0.1.0", "", ""));
    write(&root, "beside/src/lib.sq", PURE);
    write(&root, "outside/x.sq", PURE);
    let user = app(&root, "", "beside = { path = \"../beside\" }");
    ok(&siq(&user, &["lock"]));
    // The dependency changed since, so the lock would be written again.
    write(&root, "beside/src/lib.sq", WITH_FS.replace("!fs", "").replace("fs.exists(\"x\")", "true"));
    let before = read(user.join("siq.lock"));
    let at = user.join("src/linked");
    link_dir(&root.join("outside"), &at);
    refused(&siq(&user, &["lock", "--release"]), "refused (link)");
    assert_eq!(read(user.join("siq.lock")), before);
    unlink_dir(&at);
    ok(&siq(&user, &["lock", "--release"]));
    assert_ne!(read(user.join("siq.lock")), before);
}

#[test]
fn publishing_a_release_again_looks_at_what_the_registry_holds() {
    let root = common::scratch("judged-again");
    write(&root, "tidy/siq.toml", toml("tidy", "0.1.0", "", ""));
    write(&root, "tidy/src/lib.sq", PURE);
    let reg = root.join("reg");
    let publish = || siq(&root, &["pkg", "publish", "tidy", "--registry", "reg"]);
    ok(&publish());
    let o = publish();
    ok(&o);
    assert!(o.out.contains("already published"), "{}", o.out);
    let blob = std::fs::read_dir(reg.join("blobs")).unwrap().next().unwrap().unwrap().path();
    let good = std::fs::read(&blob).unwrap();
    std::fs::write(&blob, "tampered").unwrap();
    refused(&publish(), "is damaged or replaced");
    let mut other = good.clone();
    let end = other.len() - 3;
    other[end] ^= 1;
    std::fs::write(&blob, &other).unwrap();
    refused(&publish(), "is damaged or replaced");
    std::fs::remove_file(&blob).unwrap();
    refused(&publish(), "the registry has no archive");
    assert!(!blob.exists(), "nothing was written");
    std::fs::write(&blob, &good).unwrap();
    let index = reg.join("index/ti/tidy");
    let line = read(index.clone());
    std::fs::write(&index, line.replace("caps=-", "caps=fs")).unwrap();
    refused(&publish(), "is not what its archive says");
    std::fs::write(&index, &line).unwrap();
    ok(&publish());
}

#[test]
fn registry_toml_is_read_and_not_searched() {
    let root = common::scratch("judged-toml");
    write(&root, "tidy/siq.toml", toml("tidy", "0.1.0", "", ""));
    write(&root, "tidy/src/lib.sq", PURE);
    write(&root, "reg/keep.txt", "keep\n");
    for d in ["index", "blobs", "sbom"] {
        std::fs::create_dir_all(root.join("reg").join(d)).unwrap();
    }
    let publish = || siq(&root, &["pkg", "publish", "tidy", "--registry", "reg"]);
    for text in ["# format = 1\nnot = \"a registry\"\n", "", "format = 2\n", "format = \"1\"\n", "[old]\nformat = 1\n", "format = 1\nkind = \"http\"\n", "format = 1\nformat = 1\n", "xformat = 1\n", "format = 1\n\u{e9}\n"] {
        write(&root, "reg/registry.toml", text);
        let before = tree(&root.join("reg"));
        refused(&publish(), "registry.toml");
        assert_eq!(tree(&root.join("reg")), before, "{text}");
    }
    for text in ["format = 1", "# a comment\r\nformat=1 # the first\r\nkind = \"directory\"\r\n"] {
        write(&root, "reg/registry.toml", text);
        ok(&publish());
    }
    // A package that cannot be published makes no registry.
    write(&root, "tidy/deploy.pem", "x");
    refused(&siq(&root, &["pkg", "publish", "tidy", "--registry", "new"]), "looks like a secret");
    assert!(!root.join("new").exists());
}

#[test]
fn an_add_that_fails_changes_nothing() {
    let root = common::scratch("judged-undo");
    let r = |name: &str, version: &str, deps: &str| release(name, version, "", deps, PURE, "");
    let set = [r("alpha", "0.1.0", ""), r("alpha", "0.1.1", ""), r("top", "0.1.0", "alpha = \"0.1.1\"\nzeta = \"0.1.0\""), r("zeta", "0.1.0", "")];
    let reg = registry(&root.join("reg"), &set.iter().collect::<Vec<_>>());
    let blob = root.join(format!("reg/blobs/{}.siqpkg", set[3].hash()));
    std::fs::write(&blob, "broken").unwrap();
    // The last archive is damaged: with nothing there before, and with a copy that would have been replaced.
    let user = app(&root, "", "");
    for first in [true, false] {
        let before = tree(&user);
        refused(&siq(&user, &["add", "top", "--registry", &reg]), "too short to be a package archive");
        assert_eq!(tree(&user), before);
        if first {
            ok(&siq(&user, &["add", "alpha@0.1.0", "--registry", &reg]));
        } else {
            refused(&siq(&user, &["add", "alpha", "--registry", &reg, "--grant", "net"]), "does not hold itself");
            assert_eq!(tree(&user), before);
        }
        if first {
            ok(&siq(&user, &["pkg", "verify"]));
        }
    }
    // A step after the copies fails: an archive with a file that nothing of the package names, which only the hash of the unpacked copy shows.
    let mut extra = r("zeta", "0.1.0", "");
    extra.stream.extend_from_slice(b"notes.txt\x001\0x");
    registry(&root.join("reg"), &[&set[0], &set[1], &set[2], &extra]);
    let before = tree(&user);
    refused(&siq(&user, &["add", "top", "--registry", &reg]), "does not cover");
    assert_eq!(tree(&user), before, "the copy of alpha 0.1.0 is back, and nothing else is there");
    // So does the resolving of the dependencies: `beside` needs a release nobody fetched.
    write(&root, "beside/siq.toml", toml("beside", "0.1.0", "", "absent = \"0.1.0\""));
    write(&root, "beside/src/lib.sq", PURE);
    let had = read(user.join("siq.toml"));
    write(&user, "siq.toml", format!("{had}beside = {{ path = \"../beside\" }}\n"));
    registry(&root.join("reg"), &set.iter().collect::<Vec<_>>());
    let before = tree(&user);
    refused(&siq(&user, &["add", "top", "--registry", &reg]), "`absent` of `beside`");
    assert_eq!(tree(&user), before);
    // And the same command goes through once nothing is in the way, with nothing left over.
    write(&user, "siq.toml", had);
    ok(&siq(&user, &["add", "top", "--registry", &reg]));
    ok(&siq(&user, &["pkg", "verify", "--registry", &reg]));
    let mut left: Vec<_> = std::fs::read_dir(user.join(".siq")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["cache", "pkg"]);
}

#[test]
fn a_part_of_a_version_past_a_number_is_refused() {
    let root = common::scratch("judged-digits");
    let long = "99999999999999999999.0.0";
    let reg = registry(&root.join("reg"), &[&release("tidy", "0.1.0", "", "", PURE, ""), &release("tidy", long, "", "", PURE, "")]);
    let user = app(&root, "", "");
    refused(&siq(&user, &["add", "tidy", "--registry", &reg]), "expected `release VERSION HASH");
    write(&user, "siq.toml", toml("app", long, "", ""));
    refused(&siq(&user, &["check"]), "must look like `1.2.3`");
    // Eighteen digits are a number: a release dated to the minute can be asked for.
    let dated = "2026.12.202612271530";
    registry(&root.join("reg"), &[&release("tidy", dated, "", "", PURE, "")]);
    let user = app(&root, "", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    ok(&siq(&user, &["check"]));
}

/// A package is judged by its own calls of `dbg`, wherever its directory is, and not by those of a release it depends on.
#[test]
fn publish_tells_the_dbg_of_the_package_from_that_of_a_dependency() {
    const TRACED: &str = "pub fn one() -> Int {\n    dbg(1)\n}\n";
    let root = common::scratch("judged-dbg");
    let out = root.join("out").to_str().unwrap().replace('\\', "/");
    write(&root, ".siq/pkg/mine/siq.toml", toml("mine", "0.1.0", "", ""));
    write(&root, ".siq/pkg/mine/src/lib.sq", TRACED);
    let absolute = root.join(".siq/pkg/mine").to_str().unwrap().replace('\\', "/");
    for at in [".siq/pkg/mine", "./.siq/pkg/mine", &absolute] {
        let o = siq(&root, &["pkg", "publish", at, "--registry", &out]);
        refused(&o, "the package calls `dbg`");
        assert!(!root.join("out").exists(), "{at}: something was published");
    }
    // The dependency has one (published by a tool that let it pass): not this package's to mend.
    let reg = registry(&root.join("reg"), &[&release("tidy", "0.1.0", "", "", TRACED, "")]);
    write(&root, "user/siq.toml", toml("user", "0.1.0", "", ""));
    write(&root, "user/src/lib.sq", "use tidy\n\npub fn two() -> Int {\n    tidy.one() + 1\n}\n");
    let user = root.join("user");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    write(&user, "siq.toml", toml("user", "0.1.0", "", "tidy = \"0.1.0\""));
    ok(&siq(&user, &["pkg", "publish", "--registry", &out]));
}

/// What a declared capability covers is still left out of the line.
#[test]
fn the_used_effects_of_an_index_line_are_compared_name_by_name() {
    let root = common::scratch("judged-uses");
    let mut r = release("tidy", "0.1.0", "\"fs\"", "", WITH_FS, "fs");
    let reg = registry(&root.join("reg"), &[&r]);
    let user = app(&root, "\"fs\"", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg, "--grant", "fs"]));
    for (line, words) in [("-", "leaves out fs"), ("io", "leaves out fs, which the code of the release declares and lists io"), ("net", "lists net")] {
        r.uses = line.into();
        registry(&root.join("reg"), &[&r]);
        refused(&siq(&user, &["pkg", "verify", "--registry", &reg]), words);
        refused(&siq(&user, &["pkg", "audit", "--registry", &reg]), words);
    }
}

/// An audit that was to compare with a registry and could not is not clean, and every warning it prints is in its count.
#[test]
fn an_audit_says_when_it_did_not_compare_with_a_registry() {
    let root = common::scratch("judged-unread");
    let old = release("tidy", "0.1.0", "", "", PURE, "");
    let reg = registry(&root.join("reg"), &[&old]);
    let user = app(&root, "", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    let clean = siq(&user, &["pkg", "audit", "--registry", &reg]);
    ok(&clean);
    assert!(clean.out.contains("ok: 1 dependencies, 0 warnings"), "{}", clean.out);
    // One that is not there, one of another format.
    write(&root, "odd/registry.toml", "format = 2\n");
    for named in ["no-such-registry", "../odd"] {
        let o = siq(&user, &["pkg", "audit", "--registry", named]);
        assert_eq!(o.status, 1, "{named}: {}{}", o.out, o.err);
        assert!(o.out.contains("FLAGGED: not compared with a registry") && !o.out.contains("ok:"), "{named}: {}", o.out);
    }
    // A registry that does not list the release that is held: a warning, counted.
    registry(&root.join("reg"), &[&release("tidy", "0.1.1", "", "", PURE, "")]);
    let o = siq(&user, &["pkg", "audit", "--registry", &reg]);
    ok(&o);
    assert!(o.out.contains("does not list tidy 0.1.0") && o.out.contains(", 1 warnings"), "{}", o.out);
    // The one `siq.toml` records may be on another machine: the audit of the copy holds, with a warning.
    std::fs::remove_dir_all(root.join("reg")).unwrap();
    let o = siq(&user, &["pkg", "audit"]);
    ok(&o);
    assert!(o.out.contains("warning: not compared with a registry") && o.out.contains(", 1 warnings"), "{}", o.out);
}

/// The copy is compared file by file with the archive of the registry when the cache has none.
#[test]
fn verify_compares_the_copy_without_a_cache() {
    let root = common::scratch("judged-nocache");
    let old = release("tidy", "0.1.0", "", "", PURE, "");
    let reg = registry(&root.join("reg"), &[&old]);
    let user = app(&root, "", "");
    ok(&siq(&user, &["add", "tidy", "--registry", &reg]));
    let cached = user.join(".siq/cache").join(format!("{}.siqpkg", old.hash()));
    let extra = user.join(".siq/pkg/tidy/extra.txt");
    let verify = || siq(&user, &["pkg", "verify", "--registry", &reg]);
    std::fs::write(&extra, "x").unwrap();
    refused(&verify(), "`extra.txt` is in the copy but not in the archive");
    // A damaged archive in the cache is a finding, and does not hide the others.
    std::fs::write(&cached, "junk").unwrap();
    let o = verify();
    refused(&o, "`extra.txt` is in the copy but not in the archive");
    assert!(o.out.contains("the archive in the cache cannot be read"), "{}", o.out);
    std::fs::remove_file(&cached).unwrap();
    refused(&verify(), "`extra.txt` is in the copy but not in the archive");
    std::fs::remove_file(&extra).unwrap();
    ok(&verify());
    // Neither has it.
    std::fs::remove_file(root.join("reg/blobs").join(format!("{}.siqpkg", old.hash()))).unwrap();
    refused(&verify(), "the copy cannot be compared with its archive");
}
