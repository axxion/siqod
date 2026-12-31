//! The package registry, first slice (9.721): `siq pkg pack|publish|unpack|fetch|verify|audit|sbom|name` and `siq add` against a registry that is a directory.
//! Offline: every test builds its own registry in a scratch directory.

mod common;

use common::lockpkg::{run, Out};
use std::path::{Path, PathBuf};

fn siq(dir: &Path, args: &[&str]) -> Out {
    run(dir, args, false)
}

fn scratch(name: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("siqod-registry-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A library package: `allow` is the list written inside `[caps] allow = [...]` (empty: no table), `deps` the lines of `[deps]`.
fn lib(dir: &Path, name: &str, version: &str, allow: &str, deps: &str, src: &str) -> PathBuf {
    let d = dir.join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("src")).unwrap();
    let mut m = format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2027\"\n");
    if !allow.is_empty() {
        m.push_str(&format!("\n[caps]\nallow = [{allow}]\n"));
    }
    if !deps.is_empty() {
        m.push_str(&format!("\n[deps]\n{deps}\n"));
    }
    std::fs::write(d.join("siq.toml"), m).unwrap();
    std::fs::write(d.join("src/lib.sq"), src).unwrap();
    d
}

const PURE: &str = "pub fn one() -> Int {\n    1\n}\n";
const WITH_FS: &str = "pub fn one() -> Int {\n    1\n}\n\npub fn there() -> Bool !fs {\n    fs.exists(\"x\")\n}\n";

fn publish(pkg: &Path, reg: &Path) -> Out {
    // `publish` runs `siq check`, which needs the dependencies fetched; the manifest that is published stays as written.
    let manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap();
    for line in manifest.split("[deps]").nth(1).unwrap_or("").lines() {
        if let Some((name, req)) = line.split_once(" = \"") {
            let wanted = format!("{name}@{}", req.trim_end_matches('"'));
            siq(pkg, &["add", &wanted, "--registry", reg.to_str().unwrap(), "--accept-caps"]);
            std::fs::write(pkg.join("siq.toml"), &manifest).unwrap();
        }
    }
    siq(pkg, &["pkg", "publish", "--registry", reg.to_str().unwrap()])
}

fn app(dir: &Path, main: &str) -> PathBuf {
    let d = dir.join("app");
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n").unwrap();
    std::fs::write(d.join("src/main.sq"), main).unwrap();
    d
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")
}

fn hash_in(text: &str) -> String {
    text.split_whitespace().find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or("").to_string()
}

fn done(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn packing_twice_gives_the_same_bytes_wherever_the_package_lies() {
    let dir = scratch("pack");
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    let a = dir.join("a.siqpkg");
    let b = dir.join("b.siqpkg");
    let o = siq(&p, &["pkg", "pack", "-o", a.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    // From the parent, by path, and with the source written with CRLF line ends: the same archive.
    std::fs::write(p.join("src/lib.sq"), PURE.replace('\n', "\r\n")).unwrap();
    let o2 = siq(&dir, &["pkg", "pack", "tidy", "-o", b.to_str().unwrap()]);
    assert_eq!(o2.status, 0, "{}{}", o2.out, o2.err);
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap(), "pack twice is byte for byte the same");
    assert_eq!(hash_in(&o.out), hash_in(&o2.out));
    let bytes = std::fs::read(&a).unwrap();
    assert_eq!(&bytes[..8], b"SIQPKG\x01\x00", "header: magic, format 1, method 0 (stored)");
    // The hash is the one the lock gives a path dependency (one definition of a package's identity).
    let user = app(&dir, "use tidy\nprint(tidy.one())\n");
    let m = read(&user.join("siq.toml"));
    std::fs::write(user.join("siq.toml"), format!("{m}\n[deps]\ntidy = {{ path = \"../tidy\" }}\n")).unwrap();
    assert_eq!(siq(&user, &["lock"]).status, 0);
    assert!(read(&user.join("siq.lock")).contains(&hash_in(&o.out)), "the lock of a path dependency holds the archive's identity");
    done(&dir);
}

#[test]
fn pack_refuses_secrets_by_name_and_oversized_files() {
    let dir = scratch("refuse");
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    for name in [".env", "deploy.pem", "id_rsa", "credentials.json", "api.key"] {
        let f = p.join(name);
        std::fs::write(&f, "x").unwrap();
        let o = siq(&p, &["pkg", "pack"]);
        assert_ne!(o.status, 0, "{name}");
        assert!(o.err.contains(name) && o.err.contains("looks like a secret"), "{name}: {}", o.err);
        let o = publish(&p, &dir.join("reg"));
        assert_ne!(o.status, 0, "{name}");
        std::fs::remove_file(&f).unwrap();
    }
    assert!(!dir.join("reg/index").read_dir().map(|mut d| d.next().is_some()).unwrap_or(false), "nothing was published");
    // A file over the limit (a source of 5 MiB).
    std::fs::write(p.join("src/big.sq"), format!("// {}\n", "x".repeat(5 * 1024 * 1024))).unwrap();
    let o = siq(&p, &["pkg", "pack"]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("declares") && o.err.contains("4194304"), "{}", o.err);
    std::fs::remove_file(p.join("src/big.sq")).unwrap();
    assert_eq!(siq(&p, &["pkg", "pack"]).status, 0, "and the clean package packs");
    done(&dir);
}

#[test]
fn pack_refuses_a_link() {
    let dir = scratch("link");
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    // A link to a directory: on Windows a junction, which needs no privilege.
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("leak.sq"), "pub fn leak() -> Int {\n    1\n}\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, p.join("src/leak")).unwrap();
    #[cfg(windows)]
    {
        let back = |p: &std::path::Path| p.to_string_lossy().replace('/', "\\");
        let o = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &back(&p.join("src/leak")), &back(&outside)]).output().unwrap();
        assert!(o.status.success(), "mklink failed");
    }
    let o = siq(&p, &["pkg", "pack"]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("is a link"), "{}", o.err);
    done(&dir);
}

#[test]
fn publish_add_verify_round_trip_and_the_build_runs() {
    let dir = scratch("round");
    let reg = dir.join("reg");
    let base = lib(&dir, "tinybase", "0.1.0", "", "", PURE);
    assert_eq!(publish(&base, &reg).status, 0);
    let mid = lib(&dir, "tinymid", "0.1.0", "", "tinybase = \"0.1\"", "use tinybase\n\npub fn two() -> Int {\n    tinybase.one() + 1\n}\n");
    assert_eq!(publish(&mid, &reg).status, 0);
    let user = app(&dir, "use tinymid\nprint(tinymid.two())\n");
    let o = siq(&user, &["add", "tinymid", "--registry", reg.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.out.contains("added tinymid 0.1.0") && o.out.contains("tinybase 0.1.0"), "{}", o.out);
    let m = read(&user.join("siq.toml"));
    assert!(m.contains("tinymid = { version = \"0.1.0\", registry = "), "{m}");
    let lock = read(&user.join("siq.lock"));
    for name in ["tinybase", "tinymid"] {
        assert!(lock.contains(&format!("dep {name} 0.1.0 ")), "{lock}");
    }
    // The lock holds the identity the index lists.
    let index = read(&reg.join("index/ti/tinybase"));
    assert!(lock.contains(&hash_in(&index)), "lock {lock} index {index}");
    let o = siq(&user, &["run", "--locked"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(o.out, "2\n");
    let o = siq(&user, &["pkg", "verify"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.out.contains("ok: 2 registry packages"), "{}", o.out);
    let o = siq(&user, &["pkg", "verify", "--registry", reg.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    // Remove the unpacked copies: `fetch` restores them from the cache, offline, and the build is the same.
    std::fs::remove_dir_all(user.join(".siq/pkg")).unwrap();
    assert_ne!(siq(&user, &["check", "--locked"]).status, 0, "no copy, no build");
    let o = siq(&user, &["pkg", "fetch"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(siq(&user, &["run", "--locked"]).out, "2\n");
    // The bill of materials: deterministic, both packages with their hashes.
    let s1 = siq(&user, &["pkg", "sbom"]);
    let s2 = siq(&user, &["pkg", "sbom"]);
    assert_eq!(s1.status, 0, "{}", s1.err);
    assert_eq!(s1.out, s2.out);
    assert!(s1.out.contains("\"bomFormat\":\"CycloneDX\"") && s1.out.contains("pkg:siqod/tinybase@0.1.0") && s1.out.contains(&hash_in(&index)), "{}", s1.out);
    assert!(read(&reg.join("sbom/tinymid/0.1.0.json")).contains("pkg:siqod/tinybase@0.1"), "the release's own bill is in the registry");
    done(&dir);
}

#[test]
fn a_version_is_never_reused_and_the_index_only_grows() {
    let dir = scratch("append");
    let reg = dir.join("reg");
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    assert_eq!(publish(&p, &reg).status, 0);
    let first = read(&reg.join("index/ti/tidy"));
    let blobs: Vec<_> = std::fs::read_dir(reg.join("blobs")).unwrap().map(|e| e.unwrap().file_name()).collect();
    // The same bytes again: nothing changes.
    let o = publish(&p, &reg);
    assert_eq!(o.status, 0);
    assert!(o.out.contains("already published"), "{}", o.out);
    assert_eq!(read(&reg.join("index/ti/tidy")), first);
    // Other bytes under the same version: refused, nothing written.
    std::fs::write(p.join("src/lib.sq"), "pub fn one() -> Int {\n    2\n}\n").unwrap();
    let o = publish(&p, &reg);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("tidy 0.1.0 is published with hash") && o.err.contains("never reused"), "{}", o.err);
    assert_eq!(read(&reg.join("index/ti/tidy")), first);
    assert_eq!(std::fs::read_dir(reg.join("blobs")).unwrap().count(), blobs.len());
    // A new version appends one line and keeps the first byte for byte.
    let m = read(&p.join("siq.toml")).replace("0.1.0", "0.1.1");
    std::fs::write(p.join("siq.toml"), m).unwrap();
    assert_eq!(publish(&p, &reg).status, 0);
    let second = read(&reg.join("index/ti/tidy"));
    assert!(second.starts_with(&first) && second.lines().count() == first.lines().count() + 1, "{second}");
    // A registry is made only in a new or empty directory.
    let other = dir.join("notreg");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("keep.txt"), "x").unwrap();
    let o = publish(&p, &other);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("is not empty"), "{}", o.err);
    assert_eq!(read(&other.join("keep.txt")), "x");
    done(&dir);
}

#[test]
fn a_tampered_archive_is_refused_with_a_precise_message() {
    let dir = scratch("tamper");
    let reg = dir.join("reg");
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    assert_eq!(publish(&p, &reg).status, 0);
    let user = app(&dir, "use tidy\nprint(tidy.one())\n");
    let regs = reg.to_str().unwrap().to_string();
    // 1. The blob in the registry was replaced: `add` refuses before it writes anything.
    let blob = std::fs::read_dir(reg.join("blobs")).unwrap().next().unwrap().unwrap().path();
    let good = std::fs::read(&blob).unwrap();
    let mut bad = good.clone();
    let at = bad.len() - 3;
    bad[at] ^= 1;
    std::fs::write(&blob, &bad).unwrap();
    let o = siq(&user, &["add", "tidy", "--registry", &regs]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("damaged or replaced") || o.err.contains("declares") || o.err.contains("hashes to"), "{}", o.err);
    assert!(!user.join(".siq/pkg").exists() && !user.join("siq.lock").exists(), "nothing was written");
    assert!(!read(&user.join("siq.toml")).contains("tidy"), "the manifest is as it was");
    std::fs::write(&blob, &good).unwrap();
    assert_eq!(siq(&user, &["add", "tidy", "--registry", &regs]).status, 0);
    // 2. The cached archive was replaced: `verify` says which and why.
    let cached = std::fs::read_dir(user.join(".siq/cache")).unwrap().next().unwrap().unwrap().path();
    std::fs::write(&cached, &bad).unwrap();
    let o = siq(&user, &["pkg", "verify"]);
    assert_eq!(o.status, 1, "{}{}", o.out, o.err);
    assert!(o.out.contains("`tidy` 0.1.0: the archive in the cache") && o.out.contains("was replaced"), "{}", o.out);
    std::fs::write(&cached, &good).unwrap();
    assert_eq!(siq(&user, &["pkg", "verify"]).status, 0);
    // 3. The unpacked copy was edited: every build refuses, `verify` names the file, `fetch --force` restores it.
    std::fs::write(user.join(".siq/pkg/tidy/src/lib.sq"), "pub fn one() -> Int {\n    99\n}\n").unwrap();
    for args in [vec!["check"], vec!["run"], vec!["check", "--locked"], vec!["lock"]] {
        let o = siq(&user, &args);
        assert_ne!(o.status, 0, "{args:?}");
        assert!(o.err.contains("comes from a registry") && o.err.contains("hashes to"), "{args:?}: {}", o.err);
    }
    let o = siq(&user, &["pkg", "verify"]);
    assert_eq!(o.status, 1);
    assert!(o.out.contains("the copy in") && o.out.contains("`src/lib.sq` differs from the archive"), "{}", o.out);
    assert_eq!(siq(&user, &["pkg", "fetch", "--force"]).status, 0);
    assert_eq!(siq(&user, &["run", "--locked"]).out, "1\n");
    // 4. The registry's index lists another hash for the version than the lock pins.
    let index = read(&reg.join("index/ti/tidy"));
    let h = hash_in(&index);
    std::fs::write(reg.join("index/ti/tidy"), index.replace(&h, &"0".repeat(64))).unwrap();
    let o = siq(&user, &["pkg", "verify", "--registry", &regs]);
    assert_eq!(o.status, 1);
    assert!(o.out.contains("the registry lists hash 000000000000 for this version"), "{}", o.out);
    // 5. A frozen build refuses a lock that was edited.
    let lock = read(&user.join("siq.lock"));
    std::fs::write(user.join("siq.lock"), lock.replace(&h[..8], "deadbeef")).unwrap();
    let o = siq(&user, &["check", "--locked"]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("pins deadbeef"), "{}", o.err);
    done(&dir);
}

#[test]
fn a_dependency_that_gained_a_capability_is_flagged_and_not_taken_quietly() {
    let dir = scratch("caps");
    let reg = dir.join("reg");
    let regs = reg.to_str().unwrap().to_string();
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    assert_eq!(publish(&p, &reg).status, 0);
    let user = app(&dir, "use tidy\nprint(tidy.one())\n");
    assert_eq!(siq(&user, &["add", "tidy@0.1.0", "--registry", &regs]).status, 0);
    // 0.1.1 asks for `fs`.
    lib(&dir, "tidy", "0.1.1", "\"fs\"", "", WITH_FS);
    assert_eq!(publish(&dir.join("tidy"), &reg).status, 0);
    // The audit shows the release that is not taken and what it gains.
    let o = siq(&user, &["pkg", "audit", "--registry", &regs]);
    assert_eq!(o.status, 1, "{}{}", o.out, o.err);
    assert!(o.out.contains("FLAGGED: 0.1.1 (not taken) gains fs"), "{}", o.out);
    // Asking for the newer one is stopped until the gain is accepted.
    let o = siq(&user, &["add", "tidy@0.1", "--registry", &regs]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("`tidy` 0.1.0 -> 0.1.1 gains fs") && o.err.contains("--accept-caps"), "{}", o.err);
    assert!(read(&user.join("siq.toml")).contains("version = \"0.1.0\""), "the manifest still asks for 0.1.0");
    let o = siq(&user, &["add", "tidy@0.1", "--registry", &regs, "--accept-caps"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.out.contains("note: `tidy` uses fs, which it is not granted"), "{}", o.out);
    // Held at 0.1.1, the audit flags the version held for the step it took.
    let o = siq(&user, &["pkg", "audit", "--registry", &regs]);
    assert_eq!(o.status, 1, "{}{}", o.out, o.err);
    assert!(o.out.contains("FLAGGED: the version held, 0.1.1, gained fs over 0.1.0"), "{}", o.out);
    // The grant stays the root's: the dependency is not granted `fs` by being added.
    assert!(read(&user.join("siq.lock")).contains("caps tidy\n"), "{}", read(&user.join("siq.lock")));
    done(&dir);
}

const WITH_NET: &str = "pub fn one() -> Int {\n    1\n}\n\npub fn there() -> Bool !fs {\n    fs.exists(\"x\")\n}\n\npub fn far() -> Int !net {\n    1\n}\n";

#[test]
fn a_gain_is_judged_against_the_release_held_in_the_lock_whichever_registry_it_came_from() {
    // 9.761 (review 5, finding 4): the held release is in registry OLD only; registry NEW has the next one, which gains `net`.
    // The dependency is granted the group `io`, which covers `net`: a comparison against the grant would see no gain.
    let dir = scratch("tworeg");
    let old = dir.join("reg_old");
    let new = dir.join("reg_new");
    let (olds, news) = (old.to_str().unwrap().to_string(), new.to_str().unwrap().to_string());
    assert_eq!(publish(&lib(&dir, "tidy", "0.1.0", "\"fs\"", "", WITH_FS), &old).status, 0);
    let user = app(&dir, "use tidy\nprint(tidy.one())\n");
    let o = siq(&user, &["add", "tidy@0.1.0", "--registry", &olds, "--grant", "io"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(publish(&lib(&dir, "tidy", "0.1.1", "\"fs\", \"net\"", "", WITH_NET), &new).status, 0);
    let manifest = read(&user.join("siq.toml"));
    let lock = read(&user.join("siq.lock"));
    // The audit against the other registry compares the held release with the newest there.
    let o = siq(&user, &["pkg", "audit", "--registry", &news]);
    assert_eq!(o.status, 1, "{}{}", o.out, o.err);
    assert!(o.out.contains("FLAGGED: 0.1.1 (not taken) gains net over the 0.1.0 held"), "{}", o.out);
    assert!(o.out.contains("not the registry `siq.toml` records for `tidy`"), "{}", o.out);
    // Adding from it is stopped: the gain, and the change of registry, each by its own flag.
    let o = siq(&user, &["add", "tidy", "--registry", &news]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("`tidy` 0.1.0 -> 0.1.1 gains net") && o.err.contains("--accept-caps"), "{}", o.err);
    assert!(o.err.contains("`tidy` is held from the registry") && o.err.contains("--accept-registry"), "{}", o.err);
    let o = siq(&user, &["add", "tidy", "--registry", &news, "--accept-caps"]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("--accept-registry") && !o.err.contains("gains net"), "{}", o.err);
    let o = siq(&user, &["add", "tidy", "--registry", &news, "--accept-registry"]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("gains net") && !o.err.contains("--accept-registry"), "{}", o.err);
    assert_eq!(read(&user.join("siq.toml")), manifest, "the manifest is as it was");
    assert_eq!(read(&user.join("siq.lock")), lock, "the lock is as it was");
    let o = siq(&user, &["add", "tidy", "--registry", &news, "--accept-caps", "--accept-registry"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(read(&user.join("siq.lock")).contains("dep tidy 0.1.1 "), "{}", read(&user.join("siq.lock")));
    done(&dir);
}

#[test]
fn audit_reads_the_registry_of_a_dependency_that_a_dependency_brought() {
    // `tiny` is held for `alpha` and has no line of its own in `siq.toml`: the audit with no `--registry` still compares it with the newer releases.
    let dir = scratch("audtrans");
    let reg = dir.join("reg");
    let regs = reg.to_str().unwrap().to_string();
    assert_eq!(publish(&lib(&dir, "tiny", "1.1.0", "", "", PURE), &reg).status, 0);
    let a = lib(&dir, "alpha", "0.1.0", "", "tiny = \"1.1\"", "use tiny\n\npub fn a() -> Int {\n    tiny.one()\n}\n");
    assert_eq!(publish(&a, &reg).status, 0);
    let user = app(&dir, "use alpha\nprint(alpha.a())\n");
    assert_eq!(siq(&user, &["add", "alpha", "--registry", &regs]).status, 0);
    assert_eq!(publish(&lib(&dir, "tiny", "1.2.0", "\"fs\"", "", WITH_FS), &reg).status, 0);
    let o = siq(&user, &["pkg", "audit"]);
    assert_eq!(o.status, 1, "{}{}", o.out, o.err);
    assert!(o.out.contains("FLAGGED: 1.2.0 (not taken) gains fs over the 1.1.0 held"), "{}", o.out);
    done(&dir);
}

#[test]
fn selection_is_minimal_and_two_breaking_lines_are_an_error_naming_both_paths() {
    let dir = scratch("solve");
    let reg = dir.join("reg");
    let regs = reg.to_str().unwrap().to_string();
    for v in ["1.0.0", "1.1.0", "1.2.0", "2.0.0"] {
        let p = lib(&dir, "tiny", v, "", "", PURE);
        assert_eq!(publish(&p, &reg).status, 0, "{v}");
    }
    let a = lib(&dir, "alpha", "0.1.0", "", "tiny = \"1.1\"", "use tiny\n\npub fn a() -> Int {\n    tiny.one()\n}\n");
    assert_eq!(publish(&a, &reg).status, 0);
    let b = lib(&dir, "beta", "0.1.0", "", "tiny = \"2\"", "use tiny\n\npub fn b() -> Int {\n    tiny.one()\n}\n");
    assert_eq!(publish(&b, &reg).status, 0);
    let user = app(&dir, "use alpha\nprint(alpha.a())\n");
    // `alpha` asks for tiny 1.1: the build holds 1.1.0, not the newer 1.2.0 that is in the registry.
    let o = siq(&user, &["add", "alpha", "--registry", &regs]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(read(&user.join("siq.lock")).contains("dep tiny 1.1.0 "), "{}", read(&user.join("siq.lock")));
    assert_eq!(siq(&user, &["run", "--locked"]).out, "1\n");
    // `beta` needs the other line of tiny: an error with both paths, and nothing changes.
    let before = read(&user.join("siq.toml"));
    let o = siq(&user, &["add", "beta", "--registry", &regs]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("two breaking lines of `tiny`") && o.err.contains("app -> alpha 0.1.0") && o.err.contains("app -> beta 0.1.0"), "{}", o.err);
    assert_eq!(read(&user.join("siq.toml")), before);
    // A minimum no release reaches, and a name that is not there (with the nearest ones).
    let o = siq(&user, &["add", "tiny@1.9", "--registry", &regs]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("has no release that meets 1.9"), "{}", o.err);
    let o = siq(&user, &["add", "tinny", "--registry", &regs]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("no package `tinny`") && o.err.contains("nearest names are tiny"), "{}", o.err);
    // A frozen build refuses a dependency that was dropped from the lock.
    let lock = read(&user.join("siq.lock"));
    let cut: String = lock.lines().filter(|l| !l.contains("tiny")).map(|l| format!("{l}\n")).collect();
    std::fs::write(user.join("siq.lock"), cut).unwrap();
    let o = siq(&user, &["check", "--locked"]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("not in siq.lock"), "{}", o.err);
    done(&dir);
}

#[test]
fn lookalike_names_are_refused_and_near_names_are_noted() {
    let dir = scratch("names");
    let reg = dir.join("reg");
    let regs = reg.to_str().unwrap().to_string();
    assert_eq!(publish(&lib(&dir, "tinyjson", "0.1.0", "", "", PURE), &reg).status, 0);
    // `0` for `o`, `1` for `l`, a missing underscore, `rn` for `m`: the same skeleton as a published name.
    for (name, why) in [("tinyjs0n", "tinyjson"), ("tiny_json", "tinyjson")] {
        let o = publish(&lib(&dir, name, "0.1.0", "", "", PURE), &reg);
        assert_ne!(o.status, 0, "{name}");
        assert!(o.err.contains("lookalike") && o.err.contains(why), "{name}: {}", o.err);
    }
    // A near name that is no lookalike is published with a note.
    let o = publish(&lib(&dir, "tinyjsan", "0.1.0", "", "", PURE), &reg);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.err.contains("note:") && o.err.contains("tinyjson"), "{}", o.err);
    // The command, with and without a registry.
    let o = siq(&dir, &["pkg", "name", "tinyjs0n", "--registry", &regs]);
    assert_eq!(o.status, 1);
    assert!(o.out.contains("refused: `tinyjs0n` is a lookalike of the published `tinyjson` (both read as `tlnyjson`)"), "{}", o.out);
    assert_eq!(siq(&dir, &["pkg", "name", "fresh_name"]).status, 0);
    assert_eq!(siq(&dir, &["pkg", "name", "Bad-Name"]).status, 1);
    // The skeleton is the same for names that differ by case, underscores or the lookalike letters (the rule that `Bad` and `bad` meet is in the grammar: lower case only).
    for (a, b) in [("rn_ail", "mail"), ("vvork", "work"), ("l1b", "lib"), ("m0d", "mod")] {
        let o = siq(&dir, &["pkg", "name", a]);
        assert!(o.out.contains(&format!("skeleton `{}`", skeleton(b))), "{a}: {}", o.out);
    }
    done(&dir);
}

/// The skeleton of `pkgnames.sq`, written again here so that a change of either shows.
fn skeleton(n: &str) -> String {
    let s: String = n.chars().filter(|c| *c != '_').map(|c| match c {
        '0' => 'o',
        '1' | 'i' => 'l',
        c => c,
    }).collect();
    s.replace("rn", "m").replace("vv", "w")
}

/// An archive by hand: `SIQPKG`, format 1, a method, then the records `name NUL len NUL body`.
fn archive(method: u8, records: &[(&str, usize, &[u8])]) -> Vec<u8> {
    let mut v = b"SIQPKG\x01".to_vec();
    v.push(method);
    for (name, len, body) in records {
        v.extend_from_slice(name.as_bytes());
        v.push(0);
        v.extend_from_slice(len.to_string().as_bytes());
        v.push(0);
        v.extend_from_slice(body);
    }
    v
}

const TOML: &[u8] = b"[package]\nname = \"x\"\nversion = \"1.0.0\"\nedition = \"2027\"\n";

#[test]
fn a_malicious_archive_is_refused_at_unpack_and_writes_nothing_outside_the_target() {
    let dir = scratch("evil");
    let big = 5_000_000usize;
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("parent", archive(0, &[("siq.toml", TOML.len(), TOML), ("../evil.txt", 1, b"x")]), "a name with the segment `..`"),
        ("deep parent", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/../../evil.txt", 1, b"x")]), "a name with the segment `..`"),
        ("absolute", archive(0, &[("siq.toml", TOML.len(), TOML), ("/tmp/evil.txt", 1, b"x")]), "an absolute path"),
        ("drive", archive(0, &[("siq.toml", TOML.len(), TOML), ("C:/evil.txt", 1, b"x")]), "an absolute path"),
        ("stream", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a.sq:evil", 1, b"x")]), "a `:`"),
        ("backslash", archive(0, &[("siq.toml", TOML.len(), TOML), ("src\\..\\evil.txt", 1, b"x")]), "a `\\`"),
        ("device", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/nul.sq", 1, b"x")]), "a Windows device"),
        ("dots", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/.../x", 1, b"x")]), "segment"),
        // Review 5, finding 8: Windows drops a trailing dot or space (`a.sq.` is the file `a.sq`: three files declared, two written), reads `PROGRA~1` as a short form, and refuses `* ?`.
        ("trailing dot", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a.sq", 1, b"x"), ("src/a.sq.", 1, b"y")]), "ends in a dot or a space"),
        ("trailing space", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a.sq ", 1, b"y")]), "ends in a dot or a space"),
        ("short name", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/PROGRA~1.sq", 1, b"y")]), "short form of a name"),
        ("wildcard", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a*.sq", 1, b"y")]), "does not allow in a name"),
        ("device with dot", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/com1.txt", 1, b"y")]), "a Windows device"),
        ("device with space", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/aux .sq", 1, b"y")]), "a Windows device"),
        ("stream data", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a.sq::$DATA", 1, b"y")]), "a `:`"),
        // Review 5, finding 12: `pack` refuses a source that is not UTF-8, so a reader does too (a `Str` is valid UTF-8).
        ("source not utf8", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/lib.sq", 3, b"\xff\xfe\x00")]), "is not valid UTF-8"),
        ("manifest not utf8", archive(0, &[("siq.toml", 2, b"\xc3\x28")]), "is not valid UTF-8"),
        ("empty segment", archive(0, &[("siq.toml", TOML.len(), TOML), ("src//x", 1, b"x")]), "empty segment"),
        ("duplicate", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a.sq", 1, b"x"), ("src/a.sq", 1, b"y")]), "appears twice"),
        ("case duplicate", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a.sq", 1, b"x"), ("src/A.sq", 1, b"y")]), "appears twice"),
        // One name on some system: a letter of any script in another case or another normal form, a directory in two spellings, a file where a directory is.
        ("case beyond ascii", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/\u{c4}.sq", 1, b"x"), ("src/\u{e4}.sq", 1, b"y")]), "appears twice"),
        ("case cyrillic", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/\u{416}.sq", 1, b"x"), ("src/\u{436}.sq", 1, b"y")]), "appears twice"),
        ("normal form", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/\u{e4}.sq", 1, b"x"), ("src/a\u{308}.sq", 1, b"y")]), "appears twice"),
        ("directory in two cases", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a/x.sq", 1, b"x"), ("src/A/y.sq", 1, b"y")]), "directories that differ only by case"),
        ("file then directory", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a", 1, b"x"), ("src/A/y.sq", 1, b"y")]), "which is a file"),
        ("directory then file", archive(0, &[("siq.toml", TOML.len(), TOML), ("src/a/y.sq", 1, b"x"), ("src/A", 1, b"y")]), "is a file and a directory"),
        ("not first", archive(0, &[("src/a.sq", 1, b"x"), ("siq.toml", TOML.len(), TOML)]), "not `siq.toml`"),
        ("huge declared size", archive(0, &[("siq.toml", 999_999_999, TOML)]), "limit is 4194304"),
        ("over one file", archive(0, &[("siq.toml", big, TOML)]), "limit is 4194304"),
        ("lying length", archive(0, &[("siq.toml", TOML.len() + 100, TOML)]), "a cut or a lying length"),
        ("truncated name", {
            let mut v = archive(0, &[]);
            v.extend_from_slice(b"siq.to");
            v
        }, "no name end"),
        ("trailing bytes", {
            let mut v = archive(0, &[("siq.toml", TOML.len(), TOML)]);
            v.extend_from_slice(b"junk");
            v
        }, "no name end"),
        ("compressed (ratio bomb)", archive(1, &[("siq.toml", TOML.len(), TOML)]), "not read by this siq"),
        ("magic", b"PK\x03\x04junkjunkjunk".to_vec(), "no `SIQPKG` header"),
        ("format", {
            let mut v = archive(0, &[("siq.toml", TOML.len(), TOML)]);
            v[6] = 9;
            v
        }, "archive format 9"),
        ("short", b"SIQ".to_vec(), "too short"),
    ];
    for (label, bytes, words) in cases {
        let work = dir.join(label.replace(' ', "_"));
        std::fs::create_dir_all(work.join("target")).unwrap();
        let file = work.join("bad.siqpkg");
        std::fs::write(&file, &bytes).unwrap();
        let into = work.join("target/pkg");
        let o = siq(&work, &["pkg", "unpack", file.to_str().unwrap(), "--into", into.to_str().unwrap()]);
        assert_ne!(o.status, 0, "{label}: {}", o.out);
        assert!(o.err.contains(words), "{label}: wanted `{words}` in {}", o.err);
        assert!(!into.exists(), "{label}: nothing is written for an archive that is refused");
        assert!(!work.join("evil.txt").exists() && !work.join("target/evil.txt").exists() && !dir.join("evil.txt").exists(), "{label}");
    }
    // Too many files: 2,001 empty ones.
    let mut recs: Vec<(String, usize)> = vec![("siq.toml".to_string(), TOML.len())];
    for i in 0..2001 {
        recs.push((format!("src/f{i}.sq"), 0));
    }
    let mut v = b"SIQPKG\x01\x00".to_vec();
    for (k, (n, len)) in recs.iter().enumerate() {
        v.extend_from_slice(format!("{n}\0{len}\0").as_bytes());
        if k == 0 {
            v.extend_from_slice(TOML);
        }
    }
    let file = dir.join("many.siqpkg");
    std::fs::write(&file, v).unwrap();
    let o = siq(&dir, &["pkg", "unpack", file.to_str().unwrap()]);
    assert_ne!(o.status, 0);
    assert!(o.err.contains("more than 2000 files"), "{}", o.err);
    // An embedded file is bytes, whatever they are; and the same names are refused by `pack` on every host (the short form is a name any system can write).
    let bin = archive(0, &[("siq.toml", TOML.len(), TOML), ("src/lib.sq", 3, b"//\n"), ("embed data.bin", 3, b"\xff\xfe\x00")]);
    std::fs::write(dir.join("bin.siqpkg"), &bin).unwrap();
    let o = siq(&dir, &["pkg", "unpack", dir.join("bin.siqpkg").to_str().unwrap(), "--into", dir.join("out/bin").to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    std::fs::write(p.join("src/PROGRA~1.sq"), "pub fn two() -> Int {\n    2\n}\n").unwrap();
    let o = siq(&p, &["pkg", "pack"]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("PROGRA~1.sq") && o.err.contains("short form of a name"), "{}", o.err);
    // Names of other scripts that are two names everywhere are two files.
    let two = archive(0, &[("siq.toml", TOML.len(), TOML), ("src/\u{e4}.sq", 3, b"//\n"), ("src/\u{f6}.sq", 3, b"//\n"), ("src/a/b.sq", 3, b"//\n"), ("src/a/c.sq", 3, b"//\n")]);
    std::fs::write(dir.join("two.siqpkg"), &two).unwrap();
    let o = siq(&dir, &["pkg", "unpack", dir.join("two.siqpkg").to_str().unwrap(), "--into", dir.join("out/two").to_str().unwrap()]);
    assert!(o.status == 0 && o.out.contains("wrote 5 files"), "{}{}", o.out, o.err);
    // A good archive extracts, below the target only.
    let good = archive(0, &[("siq.toml", TOML.len(), TOML), ("src/lib.sq", 3, b"//\n")]);
    std::fs::write(dir.join("good.siqpkg"), &good).unwrap();
    let o = siq(&dir, &["pkg", "unpack", dir.join("good.siqpkg").to_str().unwrap(), "--into", dir.join("out/pkg").to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(read(&dir.join("out/pkg/src/lib.sq")), "//\n");
    let o = siq(&dir, &["pkg", "unpack", dir.join("good.siqpkg").to_str().unwrap(), "--into", dir.join("out/pkg").to_str().unwrap()]);
    assert_ne!(o.status, 0, "an existing, non-empty target is refused");
    done(&dir);
}

/// An archive file longer than any archive may be is refused by its size, before anything of it is judged; one of exactly
/// that size is read.
#[test]
fn an_archive_file_over_the_limit_is_not_read_whole() {
    let dir = scratch("toolong");
    let most = 16_777_216 + 8;
    for (len, words) in [(most, "no `SIQPKG` header"), (most + 1, "the archive file is over 16777224 bytes")] {
        let file = dir.join("big.siqpkg");
        std::fs::write(&file, vec![b'x'; len]).unwrap();
        let o = siq(&dir, &["pkg", "unpack", file.to_str().unwrap()]);
        assert_ne!(o.status, 0, "{len}: {}", o.out);
        assert!(o.err.contains(words), "{len}: wanted `{words}` in {}", o.err);
    }
    done(&dir);
}

/// "12 directories deep" counts directories, not the name of the file: `pack` and `unpack` agree on both sides of it.
#[test]
fn twelve_directories_pack_and_unpack_and_thirteen_are_refused() {
    let dir = scratch("depth");
    for (dirs, fits) in [(12, true), (13, false)] {
        let inner = format!("src{}", "/a".repeat(dirs - 1));
        let name = format!("{inner}/f.sq");
        let file = dir.join(format!("deep{dirs}.siqpkg"));
        std::fs::write(&file, archive(0, &[("siq.toml", TOML.len(), TOML), (&name, 3, b"//\n")])).unwrap();
        let p = lib(&dir, &format!("deep{dirs}"), "0.1.0", "", "", PURE);
        std::fs::create_dir_all(p.join(&inner)).unwrap();
        std::fs::write(p.join(&name), "// nothing\n").unwrap();
        let unpacked = siq(&dir, &["pkg", "unpack", file.to_str().unwrap()]);
        let packed = siq(&p, &["pkg", "pack"]);
        if fits {
            assert_eq!(unpacked.status, 0, "{dirs}: {}", unpacked.err);
            assert_eq!(packed.status, 0, "{dirs}: {}", packed.err);
        } else {
            assert!(unpacked.status != 0 && unpacked.err.contains("13 directories deep"), "{}", unpacked.err);
            assert!(packed.status != 0 && packed.err.contains("deeper than 12 directories"), "{}", packed.err);
        }
    }
    done(&dir);
}

#[test]
fn a_malicious_release_in_a_registry_places_nothing_outside_the_package_directory() {
    let dir = scratch("evilreg");
    let reg = dir.join("reg");
    let regs = reg.to_str().unwrap().to_string();
    assert_eq!(publish(&lib(&dir, "tidy", "0.1.0", "", "", PURE), &reg).status, 0);
    // A blob whose stream hashes to its name (so the registry's own checks pass) but holds a name that climbs out.
    let stream = {
        let mut v = Vec::new();
        v.extend_from_slice(format!("siq.toml\0{}\0", TOML.len()).as_bytes());
        v.extend_from_slice(TOML);
        v.extend_from_slice(b"../../escaped.txt\x001\0x");
        v
    };
    let hash = common::sha256::hex(&common::sha256::sha256(&stream));
    let mut blob = b"SIQPKG\x01\x00".to_vec();
    blob.extend_from_slice(&stream);
    std::fs::write(reg.join("blobs").join(format!("{hash}.siqpkg")), blob).unwrap();
    std::fs::create_dir_all(reg.join("index/ev")).unwrap();
    std::fs::write(reg.join("index/ev/evil"), format!("format 1\npackage evil\nrelease 1.0.0 {hash} size={} edition=2027 caps=- uses=- deps=-\n", stream.len())).unwrap();
    let user = app(&dir, "print(1)\n");
    let o = siq(&user, &["add", "evil", "--registry", &regs]);
    assert_ne!(o.status, 0, "{}", o.out);
    assert!(o.err.contains("a name with the segment `..`"), "{}", o.err);
    assert!(!user.join(".siq/pkg/evil").exists(), "the copy was not made");
    for p in [dir.join("escaped.txt"), user.join("escaped.txt"), user.join(".siq/escaped.txt"), user.join(".siq/pkg/escaped.txt")] {
        assert!(!p.exists(), "{}", p.display());
    }
    assert!(!read(&user.join("siq.toml")).contains("evil"));
    done(&dir);
}

/// An index line is not trusted: a size that is no number, or a requirement that is not a version cut short, is refused.
#[test]
fn a_bad_size_or_requirement_in_the_index_is_refused() {
    let dir = scratch("badline");
    let reg = dir.join("reg");
    let regs = reg.to_str().unwrap().to_string();
    assert_eq!(publish(&lib(&dir, "tidy", "0.1.0", "", "", PURE), &reg).status, 0);
    let index = reg.join("index/ti/tidy");
    let good = std::fs::read_to_string(&index).unwrap();
    let size = good.split_whitespace().find(|w| w.starts_with("size=")).unwrap().to_string();
    for (bad, said) in [
        (good.replace(&size, "size=12x"), "is not a number of bytes"),
        (good.replace(&size, "size=-1"), "is not a number of bytes"),
        (good.replace("deps=-", "deps=other@1.x.2"), "the version must look like"),
    ] {
        assert_ne!(bad, good);
        std::fs::write(&index, &bad).unwrap();
        let user = app(&dir, "print(1)\n");
        let o = siq(&user, &["add", "tidy", "--registry", &regs]);
        assert!(o.status != 0 && o.err.contains(said), "{bad}\n{}\n{}", o.out, o.err);
    }
    done(&dir);
}

/// Every file of a registry with its bytes: what a refused publish must leave as it was.
fn files_of(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            // The lock `siq add` and `siq pkg fetch` take in `target/` is no part of what the package is.
            if p.ends_with("target/siq-pkg.lock") {
                continue;
            }
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn publish_accepting(pkg: &Path, reg: &Path) -> Out {
    siq(pkg, &["pkg", "publish", "--registry", reg.to_str().unwrap(), "--accept-api"])
}

/// `tidy` of `version` with the sources `src` is refused with `said` in the message, and the registry stays byte for byte.
fn too_small(dir: &Path, version: &str, src: &str, said: &[&str]) {
    let reg = dir.join("reg");
    let before = files_of(&reg);
    let o = publish(&lib(dir, "tidy", version, "", "", src), &reg);
    assert_ne!(o.status, 0, "{version}: {}", o.out);
    for s in said.iter().chain(&["nothing was published", "--accept-api"]) {
        assert!(o.err.contains(s), "{version}: no `{s}` in {}", o.err);
    }
    assert_eq!(files_of(&reg), before, "{version}: a refused publish wrote");
}

fn published(dir: &Path, version: &str, src: &str) {
    let o = publish(&lib(dir, "tidy", version, "", "", src), &dir.join("reg"));
    assert_eq!(o.status, 0, "{version}: {}\n{}", o.out, o.err);
    assert!(!o.err.contains("--accept-api"), "{version}: {}", o.err);
}

const TWO: &str = "pub fn one() -> Int {\n    1\n}\n\npub fn two() -> Int {\n    2\n}\n";

/// `publish` compares the public API with that of the release before the version, and refuses a version too small for the change.
#[test]
fn publish_refuses_a_version_too_small_for_the_change() {
    let dir = scratch("bump");
    published(&dir, "1.0.0", TWO);
    for v in ["1.0.1", "1.1.0"] {
        too_small(&dir, v, PURE, &["breaks callers of 1.0.0", "needs 2.0.0 or higher", "removed: lib: pub fn two"]);
    }
    too_small(&dir, "1.0.1", &format!("{TWO}\npub fn three() -> Int {{\n    3\n}}\n"), &["adds to the public API of 1.0.0", "needs 1.1.0 or higher", "added: lib: pub fn three"]);
    // A body is no part of the API, and nor is a written `!panic`, which callers do not see.
    published(&dir, "1.0.1", &TWO.replace("    2\n", "    1 + 1\n"));
    published(&dir, "1.0.2", "pub fn one() -> Int {\n    1\n}\n\npub fn two() -> Int !panic {\n    panic(\"no\")\n}\n");
    published(&dir, "1.1.0", &format!("{TWO}\npub fn three() -> Int {{\n    3\n}}\n"));
    published(&dir, "2.0.0", PURE);
    // A fix of the older line is compared with its own line, not with the last release published.
    published(&dir, "1.1.1", &format!("{TWO}\npub fn three() -> Int {{\n    2 + 1\n}}\n"));
    too_small(&dir, "1.1.2", TWO, &["breaks callers of 1.1.1", "needs 2.0.0 or higher"]);
    // The same release again is checked, not written, and not compared.
    let o = publish(&lib(&dir, "tidy", "2.0.0", "", "", PURE), &dir.join("reg"));
    assert!(o.status == 0 && o.out.contains("already published"), "{}\n{}", o.out, o.err);
    // The override publishes and says what it let pass.
    let o = publish_accepting(&lib(&dir, "tidy", "2.0.1", "", "", "pub fn other() -> Int {\n    1\n}\n"), &dir.join("reg"));
    assert_eq!(o.status, 0, "{}", o.err);
    assert!(o.err.contains("published as it is") && o.err.contains("removed: lib: pub fn one") && o.out.contains("published tidy 2.0.1"), "{}\n{}", o.out, o.err);
    done(&dir);
}

/// Before 1.0 the minor is the breaking line, and below 0.1 every patch is its own.
#[test]
fn publish_judges_versions_before_one_by_their_breaking_lines() {
    let dir = scratch("bump0");
    published(&dir, "0.0.1", TWO);
    published(&dir, "0.0.2", PURE);
    published(&dir, "0.1.0", PURE);
    // (a patch may add)
    published(&dir, "0.1.1", TWO);
    too_small(&dir, "0.1.2", PURE, &["breaks callers of 0.1.1", "needs 0.2.0 or higher"]);
    published(&dir, "0.2.0", PURE);
    done(&dir);
}

/// A release before the new one that cannot be read is an error, with and without the override; it is never taken as nothing to compare.
#[test]
fn publish_does_not_pass_what_it_cannot_compare() {
    let dir = scratch("bumpread");
    let reg = dir.join("reg");
    published(&dir, "1.0.0", PURE);
    let index = reg.join("index/ti/tidy");
    let good = std::fs::read_to_string(&index).unwrap();
    let blob = reg.join(format!("blobs/{}.siqpkg", hash_in(&good)));
    let archive = std::fs::read(&blob).unwrap();
    let mut damaged = archive.clone();
    *damaged.last_mut().unwrap() ^= 1;
    // A release with a source that does not parse (`pack` does not check), listed by hand.
    let broken = lib(&dir, "tidy", "1.0.0", "", "", "pub fn one( {\n");
    let packed = dir.join("broken.siqpkg");
    let o = siq(&broken, &["pkg", "pack", "-o", packed.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}", o.err);
    let broken_hash = hash_in(&o.out);
    let broken_size = o.out.split(" files, ").nth(1).and_then(|s| s.split(' ').next()).unwrap().to_string();
    std::fs::copy(&packed, reg.join(format!("blobs/{broken_hash}.siqpkg"))).unwrap();
    let broken_line = format!("format 1\npackage tidy\nrelease 1.0.0 {broken_hash} size={broken_size} edition=2027 caps=- uses=- deps=-\n");
    let next = lib(&dir, "tidy", "1.0.1", "", "", PURE);
    let cases: [(&str, Option<&[u8]>, String); 4] = [
        ("has no archive", None, good.clone()),
        ("is damaged or replaced", Some(&damaged), good.clone()),
        ("is not what its archive says", Some(&archive), good.replace("edition=2027", "edition=2028")),
        ("does not parse", Some(&archive), broken_line),
    ];
    for (said, bytes, line) in cases {
        match bytes {
            Some(b) => std::fs::write(&blob, b).unwrap(),
            None => std::fs::remove_file(&blob).unwrap(),
        }
        std::fs::write(&index, line).unwrap();
        let before = files_of(&reg);
        for o in [publish(&next, &reg), publish_accepting(&next, &reg)] {
            assert!(o.status != 0 && o.err.contains("cannot compare with tidy 1.0.0") && o.err.contains(said), "{said}: {}\n{}", o.out, o.err);
        }
        assert_eq!(files_of(&reg), before, "{said}: a refused publish wrote");
    }
    done(&dir);
}

/// A first release is read as every later one is compared with it: a source that does not parse, imported or not, publishes nothing and makes no registry.
#[test]
fn a_first_release_with_a_source_that_does_not_parse_is_not_published() {
    let dir = scratch("bumpfirst");
    let p = lib(&dir, "tidy", "0.1.0", "", "", PURE);
    std::fs::write(p.join("src/broken.sq"), "pub fn two( {\n").unwrap();
    let o = publish(&p, &dir.join("reg"));
    assert!(o.status != 0 && o.err.contains("nothing was published"), "{}\n{}", o.out, o.err);
    assert!(!dir.join("reg").exists(), "a refused package makes no registry");
    done(&dir);
}

/// The methods a package adds to a type of another module are its API, whatever else the module calls by that name.
#[test]
fn publish_sees_an_impl_of_another_modules_type() {
    let dir = scratch("bumpimpl");
    let reg = dir.join("reg");
    let other = "pub struct Ty {\n    pub x: Int\n}\n";
    let private = "use pkg.other\n\nstruct Ty {\n    y: Int\n}\n";
    let with = format!("{private}\nimpl other.Ty {{\n    pub fn extra(self) -> Int {{\n        self.x\n    }}\n}}\n");
    let package = |version: &str, src: &str| {
        let p = lib(&dir, "tidy", version, "", "", src);
        std::fs::write(p.join("src/other.sq"), other).unwrap();
        p
    };
    let o = publish(&package("1.0.0", &with), &reg);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    let before = files_of(&reg);
    let o = publish(&package("1.0.1", private), &reg);
    assert!(o.status != 0 && o.err.contains("breaks callers of 1.0.0") && o.err.contains("removed: lib: impl other::Ty.extra"), "{}{}", o.out, o.err);
    assert_eq!(files_of(&reg), before);
    let o = publish(&package("2.0.0", private), &reg);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    done(&dir);
}

/// An `@` asks for a version: with nothing behind it the command is wrong, and nothing is chosen in its place.
#[test]
fn a_requirement_left_empty_is_an_error() {
    let dir = scratch("emptyreq");
    let reg = dir.join("reg");
    assert_eq!(publish(&lib(&dir, "tidy", "0.1.0", "", "", PURE), &reg).status, 0);
    let user = app(&dir, "print(1)\n");
    let before = files_of(&user);
    for asked in ["tidy@", "tidy@@0.1", "tidy@ "] {
        let o = siq(&user, &["add", asked, "--registry", reg.to_str().unwrap()]);
        assert!(o.status == 1 && o.err.contains("must look like `1`, `1.2` or `1.2.3`"), "{asked}: {}{}", o.out, o.err);
        assert_eq!(files_of(&user), before, "{asked}");
    }
    assert_eq!(siq(&user, &["add", "tidy@0.1", "--registry", reg.to_str().unwrap()]).status, 0);
    done(&dir);
}

/// An index says whose it is before it lists a release.
#[test]
fn an_index_without_its_package_line_is_refused() {
    let dir = scratch("noowner");
    let reg = dir.join("reg");
    assert_eq!(publish(&lib(&dir, "tidy", "0.1.0", "", "", PURE), &reg).status, 0);
    let index = reg.join("index/ti/tidy");
    let good = read(&index);
    let line = good.lines().last().unwrap().to_string();
    let user = app(&dir, "print(1)\n");
    for (bad, said) in [
        (format!("format 1\n{line}\n"), "before the line `package tidy`"),
        (format!("format 1\n{line}\npackage tidy\n"), "before the line `package tidy`"),
        ("format 1\n".to_string(), "no `package tidy` line"),
        (format!("format 1\npackage other\n{line}\n"), "another package's index"),
    ] {
        std::fs::write(&index, &bad).unwrap();
        let o = siq(&user, &["add", "tidy", "--registry", reg.to_str().unwrap()]);
        assert!(o.status == 1 && o.err.contains(said), "{bad}: {}{}", o.out, o.err);
    }
    std::fs::write(&index, &good).unwrap();
    assert_eq!(siq(&user, &["add", "tidy", "--registry", reg.to_str().unwrap()]).status, 0);
    done(&dir);
}
