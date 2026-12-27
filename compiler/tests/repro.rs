//! Reproducible builds across hosts (6.3d): the executables, images and bundles `siq build` writes for every target are
//! made of nothing the host contributes, so a fixed set of programs gives the same bytes whichever machine builds them.
//! Two checks:
//!
//! - `the_pinned_seed_writes_the_recorded_bytes`: the pinned seed of this host (`bootstrap/seeds.sha256`: the same
//!   compiler built once for each of the four hosts) builds `tests/repro/*.sq` for every target, and the SHA-256 of
//!   everything it wrote is compared with `tests/expect/builds.txt`. The file is the same on Windows, Linux and macOS,
//!   so a host whose builds differ fails here and names the program and the target. The compiler under test is not
//!   involved, so the file changes only with a new seed (`SIQ_BLESS=1 cargo test --test repro` writes it).
//! - `the_pinned_seed_builds_the_tree`: the same seed builds `selfhost/` (stage 1), alone or through the chain's links after it, as the bootstrap scripts do.
//! - `the_compiler_under_test_builds_the_same_bytes_every_time`: the compiler under test builds the programs twice, in
//!   directories of different names: nothing may depend on the place, the time or the order of a hash table.
//! - `the_build_does_not_depend_on_the_directory_the_clock_or_the_environment`: the same, the second time in a deep directory
//!   of a long name, with an old source file, another time zone, user, locale, `PATH` order, home and temporary directory
//!   and thread count, more than two seconds later (6.3, "Trust in the compiler").
//! - `the_chain_manifest_agrees_with_the_pins_and_the_history`: `bootstrap/chain.sha256` (what `bootstrap/verify-chain.ps1`
//!   rebuilds from the frozen Rust compiler) names every pinned seed with its hash, in the order of the history, with its
//!   bridge patches in place, and `docs/seed-release.md` lists the hashes of the newest release.
//!
//! The seed is `SIQ_SEED`, or the one the bootstrap script downloaded into `selfhost/target/bootstrap`, when either is
//! the pinned executable of this host; without it the first test says so and passes.

mod common;

use common::sha256::{hex, sha256};
use common::{parallel, run_limited, scratch, siq};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

const PROGRAMS: [&str; 5] = ["hello", "shapes", "tasks", "library", "vectors"];

/// What is built: the target, and the flags.
const BUILDS: [(&str, &[&str]); 20] = [
    ("windows", &[]),
    ("windows -g", &["--target", "windows", "-g"]),
    ("linux", &[]),
    ("linux -g", &["--target", "linux", "-g"]),
    ("linux-arm64", &[]),
    ("linux-riscv64", &[]),
    ("linux-riscv64 -g", &["--target", "linux-riscv64", "-g"]),
    ("macos", &[]),
    ("macos -g", &["--target", "macos", "-g"]),
    ("ios-arm64", &[]),
    ("ios-sim", &[]),
    ("ios-arm64 --exe", &["--target", "ios-arm64", "--exe"]),
    ("android-arm64", &[]),
    ("android-arm64 --lib", &["--target", "android-arm64", "--lib"]),
    ("android-x64", &[]),
    ("android", &[]),
    ("freestanding", &[]),
    ("freestanding-riscv64", &[]),
    ("wasm", &[]),
    ("android-x64 --exe", &["--target", "android-x64", "--exe"]),
];

fn args_of(label: &str, flags: &[&str]) -> Vec<String> {
    if flags.is_empty() { vec!["--target".to_string(), label.to_string()] } else { flags.iter().map(|s| s.to_string()).collect() }
}

/// Every file under `dir` except `skip`, in name order, as (relative path, bytes).
fn files_under(dir: &Path, skip: &str) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.retain(|(n, _)| n != skip);
    out
}

/// `PROGRAM` built for `label` by `compiler`, in a directory of its own: the size and SHA-256 of everything written, or
/// `refused CODE` when the compiler refuses the program for that target.
fn build(compiler: &Path, program: &str, label: &str, flags: &[&str]) -> String {
    build_in(compiler, program, label, flags, false)
}

/// `build`, and with `hostile` in the worst place the host can offer: a deep directory of a long name, another working
/// directory than the program's, an old modification time on the source, other time zone, user name, locale, `PATH` order and
/// temporary and home directories, a thread count of its own.
fn build_in(compiler: &Path, program: &str, label: &str, flags: &[&str], hostile: bool) -> String {
    let base = scratch(&format!("repro-{program}"));
    let dir = if hostile { base.join("a-deep").join("directory-of-a-much-longer-name-than-the-other-has").join("x") } else { base.clone() };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(root().join("compiler/tests/repro").join(format!("{program}.sq")), dir.join("p.sq")).unwrap();
    let mut cmd = Command::new(compiler);
    // The place of the source is in no byte, with `-g` neither (`package.debug_name`), so the worst case gives it as an absolute path.
    let source = if hostile { dir.join("p.sq") } else { PathBuf::from("p.sq") };
    if hostile {
        let other = base.join("other-home");
        std::fs::create_dir_all(&other).unwrap();
        // 2001-09-09, long before the compiler was written
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(dir.join("p.sq")).unwrap().set_modified(old).unwrap();
        let mut path: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
        path.reverse();
        cmd.env("TZ", "Pacific/Kiritimati").env("LANG", "tr_TR.UTF-8").env("LC_ALL", "tr_TR.UTF-8").env("SOURCE_DATE_EPOCH", "1");
        cmd.env("USER", "someone-else").env("USERNAME", "someone-else").env("LOGNAME", "someone-else").env("COMPUTERNAME", "ANOTHER").env("HOSTNAME", "another");
        cmd.env("TMPDIR", &other).env("TEMP", &other).env("TMP", &other).env("HOME", &other).env("USERPROFILE", &other).env("SIQ_THREADS", "3");
        cmd.env("PATH", std::env::join_paths(path).unwrap());
    }
    // An APK is signed by the debug key of the user (made from random numbers on each machine and kept in `~/.siq`):
    // the key of the tests makes the bytes the same everywhere.
    cmd.current_dir(&dir).env("SIQ_ANDROID_KEY", root().join("compiler/tests/android/debug-key")).arg("build").arg(source).args(args_of(label, flags)).arg("-o").arg("out");
    let o = run_limited(cmd, 300);
    let result = if o.status == 0 {
        let files = files_under(&dir, "p.sq");
        let mut all = vec![];
        let mut size = 0;
        for (name, bytes) in &files {
            all.extend_from_slice(name.as_bytes());
            all.push(0);
            all.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            all.extend_from_slice(bytes);
            size += bytes.len();
        }
        format!("{size} {}", hex(&sha256(&all)))
    } else {
        let code = o.stderr.lines().find_map(|l| l.strip_prefix("error[").and_then(|r| r.split(']').next())).unwrap_or("failed");
        format!("refused {code}")
    };
    let _ = std::fs::remove_dir_all(&base);
    result
}

fn build_all(compiler: &Path, programs: &[&str]) -> BTreeMap<String, String> {
    build_all_in(compiler, programs, false)
}

fn build_all_in(compiler: &Path, programs: &[&str], hostile: bool) -> BTreeMap<String, String> {
    let jobs: Vec<(&str, &str, &[&str])> = programs.iter().flat_map(|p| BUILDS.iter().map(move |(l, f)| (*p, *l, *f))).collect();
    let results = parallel(&jobs, |(p, l, f)| build_in(compiler, p, l, f, hostile));
    jobs.iter().zip(results).map(|((p, l, _), r)| (format!("{p} {l}"), r)).collect()
}

/// The pinned seeds: (SHA-256, file name, release tag).
fn pinned() -> Vec<(String, String, String)> {
    let text = std::fs::read_to_string(root().join("bootstrap/seeds.sha256")).unwrap();
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() >= 3).then(|| (f[0].to_string(), f[1].to_string(), f[2].to_string()))
    }).collect()
}

fn host_seed_name() -> &'static str {
    if cfg!(windows) {
        "siq-windows-x64.exe"
    } else if cfg!(target_os = "macos") {
        "siq-macos-arm64"
    } else if cfg!(target_arch = "aarch64") {
        "siq-linux-arm64"
    } else {
        "siq-linux-x64"
    }
}

/// The pinned seed executable of this host and its release tag, when it is at hand.
fn find_seed() -> Option<(PathBuf, String)> {
    let pins = pinned();
    let mut candidates: Vec<PathBuf> = vec![];
    if let Some(p) = std::env::var_os("SIQ_SEED").filter(|p| !p.is_empty()) {
        candidates.push(PathBuf::from(p));
    }
    if let Ok(rd) = std::fs::read_dir(root().join("selfhost/target/bootstrap")) {
        candidates.extend(rd.map(|e| e.unwrap().path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("seed-"))));
    }
    for c in candidates {
        let Ok(bytes) = std::fs::read(&c) else { continue };
        let h = hex(&sha256(&bytes));
        if let Some((_, _, tag)) = pins.iter().find(|(sha, name, _)| *sha == h && name == host_seed_name()) {
            return Some((c, tag.clone()));
        }
    }
    None
}

fn expected_path() -> PathBuf {
    root().join("compiler/tests/expect/builds.txt")
}

fn render(tag: &str, got: &BTreeMap<String, String>) -> String {
    let mut s = String::from("# The bytes the pinned seed writes for compiler/tests/repro/*.sq on every target (6.3d): one line per program and build,\n# the size and SHA-256 of everything written, or `refused CODE`. The same on every host; `SIQ_BLESS=1 cargo test --test repro`\n# writes it after a new seed is pinned.\n");
    s.push_str(&format!("seed {tag}\n"));
    for (k, v) in got {
        s.push_str(&format!("{k} {v}\n"));
    }
    s
}

#[test]
fn the_pinned_seed_writes_the_recorded_bytes() {
    let Some((seed, tag)) = find_seed() else {
        eprintln!("no pinned seed of this host is at hand (SIQ_SEED, or selfhost/target/bootstrap by bootstrap.sh): skipped");
        return;
    };
    let got = build_all(&seed, &PROGRAMS);
    if std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty()) {
        std::fs::write(expected_path(), render(&tag, &got)).unwrap();
        return;
    }
    let want = std::fs::read_to_string(expected_path()).unwrap_or_else(|_| panic!("{} is missing: SIQ_BLESS=1 writes it", expected_path().display())).replace("\r\n", "\n");
    let mut recorded: BTreeMap<String, String> = BTreeMap::new();
    let mut recorded_tag = String::new();
    for l in want.lines().filter(|l| !l.starts_with('#')) {
        if let Some(t) = l.strip_prefix("seed ") {
            recorded_tag = t.to_string();
            continue;
        }
        // the key is the program and the build (which may have flags), the value the last two words
        let words: Vec<&str> = l.split(' ').collect();
        recorded.insert(words[..words.len() - 2].join(" "), words[words.len() - 2..].join(" "));
    }
    assert_eq!(recorded_tag, tag, "builds.txt was recorded by the seed {recorded_tag}, this is {tag}: SIQ_BLESS=1 writes it again");
    let mut diffs = vec![];
    for (k, v) in &got {
        match recorded.get(k) {
            Some(r) if r == v => {}
            Some(r) => diffs.push(format!("{k}: recorded {r}, built {v}")),
            None => diffs.push(format!("{k}: not recorded, built {v}")),
        }
    }
    for k in recorded.keys() {
        if !got.contains_key(k) {
            diffs.push(format!("{k}: recorded but not built"));
        }
    }
    assert!(diffs.is_empty(), "this host writes other bytes than the recorded ones ({} of {}):\n{}", diffs.len(), got.len(), diffs.join("\n"));
}

/// A seed that cannot build the tree makes a fresh clone unbuildable (the sources started to use something the pinned
/// compiler refuses): the rule of `docs/seed-release.md` (R.2g) is a new seed whenever that happens. Stage 1 only; stage 2 = stage 3
/// is `bootstrap.rs`. Once the tree has outgrown the seed (the chain of `bootstrap/chain.sha256` is what builds it then:
/// `docs/verification.md`, "The trust chain"), the test does not pretend: it builds what the seed can still build, the
/// commit that the chain names after the seed's own (the bridge, built by this seed), and says so; without that commit in
/// the clone it says so and skips.
#[test]
fn the_pinned_seed_builds_the_tree() {
    let Some((seed, tag)) = find_seed() else {
        eprintln!("no pinned seed of this host is at hand: skipped");
        return;
    };
    // When this seed built the compiler under test from the tree (stage 1, the first step of that build), it is known: no second build.
    if common::seed_built_the_tree(&seed) {
        return;
    }
    let dir = scratch("repro-seed-tree");
    let mut cmd = Command::new(&seed);
    cmd.current_dir(root().join("selfhost")).arg("build").arg("-o").arg(dir.join("stage1"));
    let o = run_limited(cmd, 600);
    if o.status == 0 {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    // The tree is newer than the seed's reach: the bootstrap scripts then build the links of the chain that follow the seed, one
    // with the other, and the last one builds the tree. The same is done here, so that a chain that stops short of the tree fails.
    let chain = std::fs::read_to_string(root().join("bootstrap/chain.sha256")).unwrap();
    let mut links: Vec<String> = Vec::new();
    let mut seen_seed = false;
    for l in chain.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() < 5 || w[1] != host_seed_name() {
            continue;
        }
        if seen_seed {
            links.push(w[0].to_string());
        }
        if w[3] == tag {
            seen_seed = true;
        }
    }
    let errors = |e: &str| e.lines().filter(|l| l.starts_with("error")).take(5).collect::<Vec<_>>().join("\n");
    if links.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("the pinned seed {tag} cannot build selfhost/ and bootstrap/chain.sha256 names no bridge after it: pin a new seed (docs/seed-release.md)\n{}", errors(&o.stderr));
    }
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(root()).args(args).output();
    let mut compiler = seed;
    for (k, commit) in links.iter().enumerate() {
        if !git(&["cat-file", "-e", &format!("{commit}^{{commit}}")]).is_ok_and(|g| g.status.success()) {
            let _ = std::fs::remove_dir_all(&dir);
            eprintln!("the tree is newer than the pinned seed {tag} and the bridge {commit} is not in this clone: skipped");
            return;
        }
        let at = dir.join(format!("link{k}"));
        std::fs::create_dir_all(&at).unwrap();
        let tar = at.join("bridge.tar");
        let made = git(&["archive", "--format=tar", "-o", &tar.to_string_lossy(), commit, "selfhost"]).is_ok_and(|g| g.status.success())
            && Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(&at).status().is_ok_and(|s| s.success());
        if !made {
            let _ = std::fs::remove_dir_all(&dir);
            eprintln!("the tree is newer than the pinned seed {tag}; the bridge {commit} could not be unpacked (no `git archive` or `tar`): skipped");
            return;
        }
        let next = at.join(if cfg!(windows) { "siq.exe" } else { "siq" });
        let mut cmd = Command::new(&compiler);
        cmd.current_dir(at.join("selfhost")).arg("build").arg("-o").arg(&next);
        let b = run_limited(cmd, 600);
        assert_eq!(b.status, 0, "the chain after the pinned seed {tag} cannot build its link {commit} (bootstrap/chain.sha256):\n{}", errors(&b.stderr));
        compiler = next;
    }
    let mut cmd = Command::new(&compiler);
    cmd.current_dir(root().join("selfhost")).arg("build").arg("-o").arg(dir.join("tree-stage1"));
    let t = run_limited(cmd, 600);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(t.status, 0, "the last link of bootstrap/chain.sha256 cannot build selfhost/: add a bridge (`verify-chain -Add`) or pin a new seed\n{}", errors(&t.stderr));
    eprintln!("the tree is newer than the pinned seed {tag} (the chain builds it, docs/verification.md): {} link(s) after the seed, then the tree", links.len());
}

#[test]
fn the_compiler_under_test_builds_the_same_bytes_every_time() {
    let compiler = siq();
    // `SIQ_REPRO_ALL=1` builds all the programs and leaves the list in `target/repro-current.txt`: the same file from
    // every host, for the compiler of this commit, is what a new seed's `builds.txt` will say.
    let all = std::env::var_os("SIQ_REPRO_ALL").is_some_and(|v| !v.is_empty());
    let programs: &[&str] = if all { &PROGRAMS } else { &["hello", "shapes", "tasks"] };
    let a = build_all(&compiler, programs);
    let b = build_all(&compiler, programs);
    if all {
        let _ = std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("target/repro-current.txt"), render("compiler under test", &a));
    }
    let diffs: Vec<String> = a.iter().filter(|(k, v)| b.get(*k) != Some(v)).map(|(k, v)| format!("{k}: {v} then {}", b[k])).collect();
    assert!(diffs.is_empty(), "the same program built twice gave different bytes:\n{}", diffs.join("\n"));
    assert!(a.values().filter(|v| !v.starts_with("refused")).count() > 30, "{a:?}");
}

/// The bytes depend on the source and the compiler and on nothing else the host has (6.3 on "Trust in the compiler"): the
/// programs are built for every target in a quiet place, and again, more than two seconds later (the resolution of a time in
/// a zip), in the place `build_in` makes for the worst case. Nothing in an executable, an image, a bundle or the debug information
/// of `-g` may say where, when, by whom or under which locale it was made. (The one thing a build does take from its user is
/// the signing key of an APK, which `SIQ_ANDROID_KEY` fixes here: `docs/verification.md`, "Reproducible builds".)
#[test]
fn the_build_does_not_depend_on_the_directory_the_clock_or_the_environment() {
    let compiler = siq();
    let programs = ["hello", "shapes", "tasks"];
    let quiet = build_all_in(&compiler, &programs, false);
    std::thread::sleep(std::time::Duration::from_millis(2200));
    let worst = build_all_in(&compiler, &programs, true);
    let diffs: Vec<String> = quiet.iter().filter(|(k, v)| worst.get(*k) != Some(v)).map(|(k, v)| format!("{k}: {v} in a quiet place, {} in the worst", worst[k])).collect();
    assert!(diffs.is_empty(), "a build depends on its place, its time or its environment:\n{}", diffs.join("\n"));
    assert!(quiet.values().filter(|v| !v.starts_with("refused")).count() > 30, "{quiet:?}");
}

/// The manifest of the trust chain is read by the scripts and by people: it must say what `seeds.sha256` says and be in the order of
/// the history, or the scripts' first divergence would be a mistake of the files. (The rebuild itself is `bootstrap/verify-chain`, which
/// takes tens of minutes and needs the history and cargo; `docs/verification.md`, "The trust chain".)
#[test]
fn the_chain_manifest_agrees_with_the_pins_and_the_history() {
    let read = |name: &str| std::fs::read_to_string(root().join(name)).unwrap().replace("\r\n", "\n");
    let assets = ["siq-windows-x64.exe", "siq-linux-x64", "siq-linux-arm64", "siq-macos-arm64"];
    // (commit, asset, hash, tag, from, patch)
    let rows: Vec<Vec<String>> = read("bootstrap/chain.sha256").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.split_whitespace().map(String::from).collect()).collect();
    assert!(rows.iter().all(|r| r.len() >= 4 && r[0].len() == 40 && r[2].len() == 64), "a line of chain.sha256 is not `COMMIT ASSET SHA-256 TAG [FROM [PATCH]]`");
    let mut commits: Vec<&str> = vec![];
    for r in &rows {
        if commits.last() != Some(&r[0].as_str()) {
            assert!(!commits.contains(&r[0].as_str()), "{} is split in chain.sha256", r[0]);
            commits.push(&r[0]);
        }
    }
    for c in &commits {
        let of: Vec<&Vec<String>> = rows.iter().filter(|r| r[0] == *c).collect();
        let names: Vec<&str> = of.iter().map(|r| r[1].as_str()).collect();
        assert_eq!(names, assets, "link {c}: the four assets, in this order");
        assert!(of.iter().all(|r| r[3..] == of[0][3..]), "link {c}: the tag, builder and patch must be the same on its four lines");
        let from = of[0].get(4).map_or("prev", |s| s.as_str());
        assert!(from == "rust" || from == "prev", "link {c}: the builder is `rust` or `prev`");
        if let Some(p) = of[0].get(5).filter(|p| *p != "-") {
            assert!(root().join("bootstrap/bridge").join(p).is_file(), "link {c}: the bridge patch bootstrap/bridge/{p} is missing");
        }
    }
    assert_eq!(rows.iter().find(|r| r[0] == commits[0]).map(|r| r[4..].first().map_or("rust", |s| s.as_str())), Some("rust"), "link 0 is built by the Rust compiler");
    // The pins: every line of seeds.sha256 is a line of the chain with the same hash (the commit of the tag is looked up where git has the tag).
    for l in read("bootstrap/seeds.sha256").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<&str> = l.split_whitespace().collect();
        let r = rows.iter().find(|r| r[1] == f[1] && r[2] == f[0]).unwrap_or_else(|| panic!("{} {} ({}) is pinned in seeds.sha256 and is not a link of chain.sha256", f[1], f[0], f[2]));
        assert_eq!(r[3], f[2], "{}: the tag in chain.sha256 and in seeds.sha256", f[1]);
        if let Ok(o) = Command::new("git").current_dir(root()).args(["rev-parse", "--verify", "--quiet", &format!("{}^{{commit}}", f[2])]).output() {
            if o.status.success() {
                assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), r[0], "the tag {} names another commit than chain.sha256 does", f[2]);
            }
        }
    }
    // The order of the history: each link is a descendant of the one before (where git has the commits).
    for w in commits.windows(2) {
        let o = Command::new("git").current_dir(root()).args(["merge-base", "--is-ancestor", w[0], w[1]]).output();
        if let Ok(o) = o {
            if o.status.code() == Some(1) {
                panic!("{} is not an ancestor of {}: chain.sha256 is out of the order of the history", w[0], w[1]);
            }
        }
    }
    // The document lists the hashes of the newest pinned release.
    let pins = read("bootstrap/seeds.sha256");
    let newest = pins.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_whitespace().nth(2)).last().unwrap().to_string();
    let doc = read("docs/seed-release.md");
    for l in pins.lines().filter(|l| !l.starts_with('#') && l.split_whitespace().nth(2) == Some(&newest)) {
        let f: Vec<&str> = l.split_whitespace().collect();
        assert!(doc.contains(f[0]), "docs/seed-release.md does not list {} of {newest} ({})", f[1], f[0]);
    }
}

/// Two runs that build the compiler under test at once: the second leaves the first one's file as it is (bytes and time).
#[test]
fn a_compiler_built_twice_keeps_the_first_file() {
    let dir = common::scratch("publish-once");
    let (first, second, to) = (dir.join("a"), dir.join("b"), dir.join("siq"));
    std::fs::write(&first, "first").unwrap();
    common::publish(&first, &to);
    let made = std::fs::metadata(&to).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    std::fs::write(&second, "second").unwrap();
    common::publish(&second, &to);
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "first");
    assert_eq!(std::fs::metadata(&to).unwrap().modified().unwrap(), made);
    assert!(!first.exists() && !second.exists());
}

/// `-g` names the sources from the root of their package, whichever way the package was named on the command line and wherever it is.
#[test]
fn debug_information_does_not_say_where_a_package_is() {
    let base = scratch("repro-package-g");
    let make = |place: &str| -> PathBuf {
        let root = base.join(place);
        std::fs::create_dir_all(root.join("src/util")).unwrap();
        std::fs::write(root.join("siq.toml"), "[package]\nname = \"prog\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
        std::fs::write(root.join("src/main.sq"), "use pkg.util.a\nfn main() {\n    print(a.f(3))\n}\n").unwrap();
        std::fs::write(root.join("src/util/a.sq"), "pub fn f(x: Int) -> Int {\n    x + 1\n}\n").unwrap();
        root
    };
    let (near, far) = (make("p"), make("another-place/deeper/p"));
    let build = |cwd: &Path, what: &str, target: &str| -> Vec<u8> {
        let out = base.join("out.bin");
        let mut cmd = Command::new(siq());
        cmd.current_dir(cwd).args(["build", what, "--target", target, "-g", "-o"]).arg(&out);
        let o = run_limited(cmd, 300);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let mut all = std::fs::read(&out).unwrap();
        if target == "windows" {
            all.extend(std::fs::read(out.with_extension("pdb")).unwrap());
        }
        all
    };
    for target in ["linux", "windows", "macos"] {
        let want = build(&near, ".", target);
        assert!(want.windows(11).any(|w| w == b"src/main.sq"), "{target}: the source is not named");
        for (cwd, what) in [(&base, near.to_string_lossy().into_owned()), (&base, far.to_string_lossy().into_owned()), (&far, far.join("src/main.sq").to_string_lossy().into_owned())] {
            assert!(build(cwd, &what, target) == want, "{target}: {what} gives other bytes");
        }
    }
}
