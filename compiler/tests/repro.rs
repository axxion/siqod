//! Reproducible builds across hosts (6.3d): the executables, images and bundles `siq build` writes for every target are
//! made of nothing the host contributes, so a fixed set of programs gives the same bytes whichever machine builds them.
//! Two checks:
//!
//! - `the_pinned_seed_writes_the_recorded_bytes`: the pinned seed of this host (`bootstrap/seeds.sha256`: the same
//!   compiler built once for each of the four hosts) builds `tests/repro/*.sq` for every target, and the SHA-256 of
//!   everything it wrote is compared with `tests/expect/builds.txt`. The file is the same on Windows, Linux and macOS,
//!   so a host whose builds differ fails here and names the program and the target. The compiler under test is not
//!   involved, so the file changes only with a new seed (`SIQ_BLESS=1 cargo test --test repro` writes it).
//! - `the_pinned_seed_builds_the_tree`: the same seed builds `selfhost/` (stage 1), so a seed that the sources outgrew is noticed.
//! - `the_compiler_under_test_builds_the_same_bytes_every_time`: the compiler under test builds the programs twice, in
//!   directories of different names: nothing may depend on the place, the time or the order of a hash table.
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
    let dir = scratch(&format!("repro-{program}"));
    std::fs::copy(root().join("compiler/tests/repro").join(format!("{program}.sq")), dir.join("p.sq")).unwrap();
    let mut cmd = Command::new(compiler);
    // An APK is signed by the debug key of the user (made from random numbers on each machine and kept in `~/.siq`):
    // the key of the tests makes the bytes the same everywhere.
    cmd.current_dir(&dir).env("SIQ_ANDROID_KEY", root().join("compiler/tests/android/debug-key")).arg("build").arg("p.sq").args(args_of(label, flags)).arg("-o").arg("out");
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
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn build_all(compiler: &Path, programs: &[&str]) -> BTreeMap<String, String> {
    let jobs: Vec<(&str, &str, &[&str])> = programs.iter().flat_map(|p| BUILDS.iter().map(move |(l, f)| (*p, *l, *f))).collect();
    let results = parallel(&jobs, |(p, l, f)| build(compiler, p, l, f));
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
/// compiler refuses): the rule in `docs/tasks.md` (R.2g) is a new seed whenever that happens, and this test is where it
/// shows. Stage 1 only; stage 2 = stage 3 is `bootstrap.rs`.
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
    let _ = std::fs::remove_dir_all(&dir);
    let errors: Vec<&str> = o.stderr.lines().filter(|l| l.starts_with("error")).take(5).collect();
    assert_eq!(o.status, 0, "the pinned seed {tag} cannot build selfhost/ any more: pin a new seed (docs/tasks.md R.2g)
{}", errors.join("
"));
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
