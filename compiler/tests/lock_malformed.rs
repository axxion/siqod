//! A damaged `siq.lock` or `siq.toml` is an answer, never a trap: every command that reads them ends with status 0, 1 or 2 and
//! a message, whatever the file holds (the format line, `dep`, `caps` and `uses` records that are doubled, orphaned or cut,
//! huge numbers, line ends, a byte order mark, NUL, bytes that are not UTF-8, an empty or truncated file, very long lines).
//! The first case that was a trap: a `dep` record with a hash shorter than twelve bytes made `siq check` cut the hash for its
//! message at byte 12 (found by the mutations of `fuzz.rs`, kept in `fuzz/corpus/package/`).

mod common;

use common::{output_within, scratch};
use std::path::{Path, PathBuf};
use std::process::Command;

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\nlib = { path = \"../lib\", caps = [\"stdio\"] }\n";
const LIB_MANIFEST: &str = "[package]\nname = \"lib\"\nversion = \"1.2.3\"\nedition = \"2027\"\n";
const LIB: &str = "pub fn one() -> Int {\n    1\n}\n";
const MAIN: &str = "use lib\n\npub fn main() !stdio {\n    print(\"{lib.one()}\")\n}\n";

/// Every command that reads the manifest or the lock; the language server and the MCP server are given an empty input.
const COMMANDS: &[&[&str]] = &[
    &["check"],
    &["check", "--locked"],
    &["build", "-o", "out.exe"],
    &["run"],
    &["run", "--locked"],
    &["test"],
    &["lock"],
    &["lock", "--release"],
    &["semver"],
    &["lsp"],
    &["mcp"],
];

/// Words that mean a reader gave up on its own text instead of answering.
const TRAPS: &[&str] = &["panicked", "byte range", "index out of", "out of range", "stack overflow", "overflow", "unwrap", "trap"];

fn package(name: &str) -> (PathBuf, PathBuf) {
    let root = scratch(name);
    for (dir, manifest, src, file) in [("app", MANIFEST, MAIN, "main.sq"), ("lib", LIB_MANIFEST, LIB, "lib.sq")] {
        std::fs::create_dir_all(root.join(dir).join("src")).unwrap();
        std::fs::write(root.join(dir).join("siq.toml"), manifest).unwrap();
        std::fs::write(root.join(dir).join("src").join(file), src).unwrap();
    }
    (root.clone(), root.join("app"))
}

/// What is wrong with how `siq ARGS` ended in `app`, if anything.
fn flaw(app: &Path, args: &[&str]) -> Option<String> {
    let o = output_within(Command::new(common::siq()).current_dir(app).args(args).env_remove("CI")).unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let status = o.status.code().unwrap_or(-1);
    if !matches!(status, 0..=2) {
        return Some(format!("`siq {}` ended with status {status}: {}", args.join(" "), text.lines().next().unwrap_or("")));
    }
    TRAPS.iter().find(|w| text.contains(*w)).map(|w| format!("`siq {}` printed `{w}`: {}", args.join(" "), text.lines().find(|l| l.contains(w)).unwrap_or("")))
}

/// The same, for the commands that must refuse the damaged file: status 2 and a message that names it.
fn refusal(app: &Path, args: &[&str], names: &str, words: &str) -> Option<String> {
    let o = output_within(Command::new(common::siq()).current_dir(app).args(args).env_remove("CI")).unwrap();
    let err = String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n");
    let status = o.status.code().unwrap_or(-1);
    (status != 2 || !err.contains(names) || !err.contains(words)).then(|| format!("`siq {}` should refuse with `{words}` (status 2): status {status}, {}", args.join(" "), err.lines().take(3).collect::<Vec<_>>().join(" | ")))
}

fn long(c: &str, n: usize) -> String {
    c.repeat(n)
}

/// (name, the lock, the words of the refusal; empty when the lock is read).
fn locks() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let h = HASH;
    let dep = format!("dep lib 1.2.3 {h}\n");
    let both = format!("format 2\n{dep}caps lib stdio\nuses lib\n");
    let mut v: Vec<(&'static str, Vec<u8>, &'static str)> = vec![];
    let mut add = |name: &'static str, text: Vec<u8>, words: &'static str| v.push((name, text, words));
    // the format line
    add("empty", vec![], "");
    add("format-only", b"format 2\n".to_vec(), "");
    add("format-1-only", b"format 1\n".to_vec(), "");
    add("format-3", b"format 3\n".to_vec(), "is not one this siq reads");
    add("format-huge", b"format 99999999999999999999999\n".to_vec(), "is not one this siq reads");
    add("format-negative", b"format -1\n".to_vec(), "is not one this siq reads");
    add("format-empty", b"format \n".to_vec(), "is not one this siq reads");
    add("format-no-space", b"format\n".to_vec(), "unrecognized record");
    add("format-late", format!("{dep}format 2\ncaps lib\nuses lib\n").into_bytes(), "");
    add("format-twice-down", format!("format 2\nformat 1\n{dep}").into_bytes(), "");
    add("format-twice-up", format!("format 1\nformat 2\n{dep}").into_bytes(), "has no `caps lib` record");
    // `dep` records
    add("dep-short-hash", b"dep lib 1.2.3 abc\n".to_vec(), "");
    add("dep-empty-hash", b"dep lib 1.2.3 \n".to_vec(), "");
    add("dep-non-ascii-hash", "dep lib 1.2.3 \u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\n".as_bytes().to_vec(), "");
    add("dep-few-words", b"dep lib\n".to_vec(), "expected `dep <name> <version> <sha256>`");
    add("dep-many-words", format!("dep lib 1.2.3 {h} extra\n").into_bytes(), "expected `dep <name> <version> <sha256>`");
    add("dep-twice", format!("{dep}{dep}").into_bytes(), "appears twice");
    add("dep-twice-format-2", format!("format 2\n{dep}caps lib\nuses lib\n{dep}caps lib\nuses lib\n").into_bytes(), "appears twice");
    add("dep-double-space", format!("dep lib  1.2.3 {h}\n").into_bytes(), "expected `dep <name> <version> <sha256>`");
    add("dep-huge-version", format!("dep lib 99999999999999999999.99999999999999999999.9 {h}\n").into_bytes(), "");
    add("dep-path-name", format!("dep ../../x 1.2.3 {h}\n").into_bytes(), "");
    add("dep-changed-short", b"format 2\ndep lib 9.9.9 ab\ncaps lib stdio\nuses lib\n".to_vec(), "");
    add("dep-gone", format!("format 2\ndep zzz 1.0.0 {h}\ncaps zzz\nuses zzz\n").into_bytes(), "");
    add("dep-long-name", format!("dep {} 1.0.0 {h}\n", long("n", 2 << 20)).into_bytes(), "");
    // `caps` and `uses` records
    add("caps-orphan", b"format 2\ncaps nothing stdio\n".to_vec(), "names no earlier `dep`");
    add("uses-orphan", b"format 2\nuses nothing stdio\n".to_vec(), "names no earlier `dep`");
    add("caps-before-dep", format!("format 2\ncaps lib\n{dep}uses lib\n").into_bytes(), "names no earlier `dep`");
    add("caps-no-name", b"format 2\ncaps \n".to_vec(), "names no earlier `dep`");
    add("caps-bare", b"format 2\ncaps\n".to_vec(), "unrecognized record");
    add("uses-before-caps", format!("format 2\n{dep}uses lib stdio\n").into_bytes(), "before its `caps lib`");
    add("caps-twice", format!("format 2\n{dep}caps lib\ncaps lib\n").into_bytes(), "a second `caps lib`");
    add("caps-in-format-1", format!("{dep}caps lib stdio\n").into_bytes(), "need `format 2` first");
    add("format-2-without-caps", format!("format 2\n{dep}").into_bytes(), "has no `caps lib` record");
    add("caps-spaces-and-nul", format!("format 2\n{dep}caps lib stdio   fs\t\nuses lib \0 \n").into_bytes(), "");
    add("caps-many", format!("format 2\n{dep}caps lib {}\nuses lib\n", long("io ", 50_000)).into_bytes(), "");
    add("uses-unknown-effects", format!("format 2\n{dep}caps lib\nuses lib teleport {}\n", long("x", 10_000)).into_bytes(), "");
    add("both-records", both.clone().into_bytes(), "");
    // line ends, byte order mark, NUL, bytes that are not UTF-8
    add("crlf", format!("format 2\r\n{dep}caps lib stdio\r\nuses lib\r\napi 0.1.0\r\nmain: fn main()\t()\r\n").replace("dep lib 1.2.3 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n", &format!("dep lib 1.2.3 {h}\r\n")).into_bytes(), "");
    add("crlf-doubled", format!("format 2\r\r\n{dep}").into_bytes(), "");
    add("cr-only", b"\r\r\r".to_vec(), "");
    add("lf-only", b"\n\n\n".to_vec(), "");
    add("bom", b"\xef\xbb\xbfformat 2\n".to_vec(), "");
    add("bom-api", b"\xef\xbb\xbfapi 1.0.0\n".to_vec(), "");
    add("bom-alone", b"\xef\xbb\xbf".to_vec(), "");
    add("nul", b"\0\0\0".to_vec(), "unrecognized record");
    add("nul-in-dep", b"dep \0 \0 \0\n".to_vec(), "");
    add("nul-in-hash", b"dep lib 1.2.3 0123456789\0abcdef\n".to_vec(), "");
    add("not-utf8", b"dep lib 1.2.3 \xff\xfe\xc0\n".to_vec(), "");
    add("not-utf8-api", b"api \xff\n\xc3\n".to_vec(), "");
    add("not-utf8-only", b"\xff\xff\xff\xff".to_vec(), "");
    add("overlong-utf8", b"api \xc0\xaf\n".to_vec(), "");
    add("surrogate-utf8", b"api \xed\xa0\x80\n".to_vec(), "");
    // `api` and `edition` records
    add("api-only", b"api 1.0.0\n".to_vec(), "");
    add("api-empty", b"api \n".to_vec(), "");
    add("api-no-tab", b"api 1.0.0\nnotab\n".to_vec(), "unrecognized record");
    add("api-twice", b"api 1.0.0\nm: a\tb\napi 2.0.0\n".to_vec(), "");
    add("edition-empty", b"api 1.0.0\nedition \n".to_vec(), "");
    add("edition-before-api", b"edition 2027\napi 1.0.0\n".to_vec(), "unrecognized record");
    add("edition-huge", b"api 1.0.0\nedition 99999999999999999999\n".to_vec(), "");
    add("api-huge-version", b"api 99999999999999999999.1.1\n".to_vec(), "");
    add("api-odd-version", b"api 1.x.-3\n".to_vec(), "");
    add("tab-only", b"\t\n".to_vec(), "unrecognized record");
    add("api-tabs", b"api 1.0.0\n\t\t\t\n".to_vec(), "");
    add("api-empty-key-value", b"api 1.0.0\n\tvalue\nkey\t\n".to_vec(), "");
    add("garbage", b"garbage\n".to_vec(), "unrecognized record");
    add("comments", b"#\n#\n# format 9\n".to_vec(), "");
    add("no-final-newline", b"api 1.0.0".to_vec(), "");
    add("trailing-spaces", b"api 1.0.0   \n   \n".to_vec(), "");
    add("api-long-line", format!("api 1.0.0\n{}\t{}\n", long("k", 3 << 20), long("v", 1 << 20)).into_bytes(), "");
    add("long-garbage-line", format!("{}\n", long("g", 4 << 20)).into_bytes(), "unrecognized record");
    // cut short
    let full = format!("format 2\n{dep}caps lib stdio\nuses lib\napi 0.1.0\nmain: fn main()\t()\n");
    for (name, n) in [("cut-in-format", 4usize), ("cut-after-format", 9), ("cut-in-dep", 25), ("cut-in-hash", 50), ("cut-in-caps", 9 + dep.len() + 6), ("cut-in-uses", 9 + dep.len() + 20), ("cut-in-api", full.len() - 20)] {
        v.push((name, full.as_bytes()[..n].to_vec(), "?"));
    }
    // many records
    let many: String = (0..20_000).map(|i| format!("dep d{i} 1.0.0 {h}\n")).collect();
    v.push(("many-deps", many.into_bytes(), ""));
    let many_caps: String = (0..5_000).map(|i| format!("dep d{i} 1.0.0 {h}\ncaps d{i} stdio\nuses d{i}\n")).collect();
    v.push(("many-recorded-deps", format!("format 2\n{many_caps}").into_bytes(), ""));
    v
}

/// The refusals are checked with the words each case gives; `?` is a cut that either way ends in an answer.
fn run_lock_case(app: &Path, name: &str, lock: &[u8], words: &str) -> Vec<String> {
    let mut found = vec![];
    for args in COMMANDS {
        std::fs::write(app.join("siq.lock"), lock).unwrap();
        if let Some(f) = flaw(app, args) {
            found.push(format!("lock `{name}`: {f}"));
        }
        if !words.is_empty() && words != "?" && matches!(args[0], "check" | "run" | "test" | "lock") {
            std::fs::write(app.join("siq.lock"), lock).unwrap();
            if let Some(f) = refusal(app, args, "siq.lock", words) {
                found.push(format!("lock `{name}`: {f}"));
            }
        }
    }
    found
}

#[test]
fn a_damaged_lock_file_ends_every_command_in_an_answer() {
    let (root, app) = package("lockbad");
    let mut found = vec![];
    for (name, lock, words) in locks() {
        found.extend(run_lock_case(&app, name, &lock, words));
    }
    // a lock that is read must not be a reason to refuse an undamaged package: the one the compiler writes is read back
    let _ = std::fs::remove_file(app.join("siq.lock"));
    assert_eq!(flaw(&app, &["lock"]), None);
    let written = std::fs::read(app.join("siq.lock")).unwrap();
    assert!(written.starts_with(b"format 2\ndep lib 1.2.3 "), "{}", String::from_utf8_lossy(&written));
    for args in [&["check", "--locked"][..], &["run", "--locked"]] {
        let o = output_within(Command::new(common::siq()).current_dir(&app).args(args).env_remove("CI")).unwrap();
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(found.is_empty(), "{} findings:\n{}", found.len(), found.join("\n"));
}

/// A hash that is not a package hash is refused where the lock is read (it names files); a well-formed one that differs is a
/// changed dependency, shown by its first digits.
#[test]
fn a_hash_that_is_short_or_odd_is_refused_and_a_different_one_is_named() {
    let (root, app) = package("lockhash");
    let check = |hash: &str| {
        std::fs::write(app.join("siq.lock"), format!("format 2\ndep lib 1.2.3 {hash}\ncaps lib stdio\nuses lib\n")).unwrap();
        let o = output_within(Command::new(common::siq()).current_dir(&app).args(["check", "--locked"]).env_remove("CI")).unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n"))
    };
    for (label, hash) in [("short", "abc"), ("one", "a"), ("non-ascii", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"), ("twelve", "0123456789ab"), ("thirteen", "0123456789abc")] {
        let (status, err) = check(hash);
        assert_eq!(status, Some(2), "{label}: {err}");
        assert!(err.contains("siq.lock line 2") && err.contains("64 lower-case hexadecimal digits"), "{label}: {err}");
    }
    let (status, err) = check(&"0123456789abcdef".repeat(4));
    assert_eq!(status, Some(2), "{err}");
    assert!(err.contains("changed (hash 0123456789ab -> "), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

/// (name, the manifest, the words of the refusal; empty when it is read).
fn manifests() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let head = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";
    let mut v: Vec<(&'static str, Vec<u8>, &'static str)> = vec![];
    let mut add = |name: &'static str, text: Vec<u8>, words: &'static str| v.push((name, text, words));
    add("empty", vec![], "");
    add("blank-lines", b"\n\n\n".to_vec(), "");
    add("comment-only", b"# nothing\n".to_vec(), "");
    add("no-package", b"[deps]\n".to_vec(), "");
    add("no-name", b"[package]\nversion = \"1.0.0\"\n".to_vec(), "");
    add("no-version", b"[package]\nname = \"app\"\n".to_vec(), "");
    add("no-edition", b"[package]\nname = \"app\"\nversion = \"0.1.0\"\n".to_vec(), "");
    add("package-twice", format!("{head}[package]\n").into_bytes(), "appears twice");
    add("package-is-a-string", b"package = \"app\"\n".to_vec(), "");
    add("name-is-a-number", b"[package]\nname = 7\nversion = \"1.0.0\"\n".to_vec(), "");
    add("name-empty", b"[package]\nname = \"\"\nversion = \"1.0.0\"\nedition = \"2027\"\n".to_vec(), "");
    add("version-huge", b"[package]\nname = \"app\"\nversion = \"99999999999999999999.1.1\"\nedition = \"2027\"\n".to_vec(), "");
    add("version-negative", b"[package]\nname = \"app\"\nversion = \"-1.0.0\"\nedition = \"2027\"\n".to_vec(), "");
    add("edition-huge", b"[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"99999999999999999999\"\n".to_vec(), "");
    add("edition-number", b"[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = 2027\n".to_vec(), "");
    add("integer-huge", format!("{head}[caps]\nn = 99999999999999999999999999\n").into_bytes(), "");
    add("integer-min", format!("{head}[caps]\nn = -9223372036854775809\n").into_bytes(), "");
    add("float", format!("{head}[caps]\nn = 1.5e999\n").into_bytes(), "");
    add("unterminated-string", format!("{head}[caps]\nallow = [\"io\n").into_bytes(), "");
    add("unterminated-array", format!("{head}[caps]\nallow = [\"io\"\n").into_bytes(), "");
    add("unterminated-table", format!("{head}[caps\n").into_bytes(), "");
    add("unterminated-inline", format!("{head}[deps]\nx = {{ path = \"../x\"\n").into_bytes(), "");
    add("lone-bracket", b"[\n".to_vec(), "");
    add("lone-quote", b"\"\n".to_vec(), "");
    add("lone-equals", b"=\n".to_vec(), "");
    add("key-without-value", format!("{head}[caps]\nallow =\n").into_bytes(), "");
    add("value-without-key", format!("{head}[caps]\n= 1\n").into_bytes(), "");
    add("bad-escape", format!("{head}[caps]\nallow = [\"\\q\"]\n").into_bytes(), "");
    add("escape-at-end", format!("{head}[caps]\nallow = [\"\\").into_bytes(), "");
    add("unicode-escape-huge", format!("{head}[caps]\nallow = [\"\\uFFFFFFFF\"]\n").into_bytes(), "");
    add("deps-not-a-table", format!("{head}deps = 1\n").into_bytes(), "");
    add("dep-missing-path", format!("{head}[deps]\nx = {{ caps = [\"io\"] }}\n").into_bytes(), "");
    add("dep-path-missing-dir", format!("{head}[deps]\nx = {{ path = \"../nowhere\" }}\n").into_bytes(), "");
    add("dep-path-self", format!("{head}[deps]\nx = {{ path = \".\" }}\n").into_bytes(), "");
    add("dep-path-empty", format!("{head}[deps]\nx = {{ path = \"\" }}\n").into_bytes(), "");
    add("dep-path-nul", format!("{head}[deps]\nx = {{ path = \"../a\\u0000b\" }}\n").into_bytes(), "");
    add("dep-path-long", format!("{head}[deps]\nx = {{ path = \"{}\" }}\n", long("a/", 100_000)).into_bytes(), "");
    add("dep-cycle", format!("{head}[deps]\nlib = {{ path = \"../app\" }}\n").into_bytes(), "");
    add("dep-caps-not-a-list", format!("{head}[deps]\nlib = {{ path = \"../lib\", caps = 1 }}\n").into_bytes(), "");
    add("dep-caps-unknown", format!("{head}[deps]\nlib = {{ path = \"../lib\", caps = [\"teleport\"] }}\n").into_bytes(), "");
    add("dep-version-huge", format!("{head}[deps]\nlib = {{ path = \"../lib\", version = \"99999999999999999999\" }}\n").into_bytes(), "");
    add("dep-version-range", format!("{head}[deps]\nlib = {{ path = \"../lib\", version = \">=1.0, <\" }}\n").into_bytes(), "");
    add("key-twice", format!("{head}[caps]\na = 1\na = 1\n").into_bytes(), "is set twice");
    add("table-twice", format!("{head}[caps]\n[caps]\n").into_bytes(), "appears twice");
    add("crlf", "[package]\r\nname = \"app\"\r\nversion = \"0.1.0\"\r\nedition = \"2027\"\r\n".as_bytes().to_vec(), "");
    add("cr-in-value", b"[package]\r\nname = \"a\rb\"\r\n".to_vec(), "");
    add("cr-only", b"\r\r\r".to_vec(), "");
    add("bom", format!("\u{feff}{head}").into_bytes(), "");
    add("bom-alone", b"\xef\xbb\xbf".to_vec(), "");
    add("nul", b"\0\0\0".to_vec(), "");
    add("nul-in-string", format!("{head}[caps]\nallow = [\"i\0o\"]\n").into_bytes(), "");
    add("not-utf8", b"[package]\nname = \"\xff\xfe\"\n".to_vec(), "");
    add("not-utf8-only", b"\xff\xff\xff\xff".to_vec(), "");
    add("truncated-in-header", b"[packa".to_vec(), "");
    add("truncated-after-key", b"[package]\nname".to_vec(), "");
    add("truncated-in-string", b"[package]\nname = \"ap".to_vec(), "");
    add("no-final-newline", head.trim_end().as_bytes().to_vec(), "");
    add("long-line", format!("{head}[caps]\nallow = [\"{}\"]\n", long("x", 4 << 20)).into_bytes(), "");
    add("long-key", format!("{head}[caps]\n{} = 1\n", long("k", 2 << 20)).into_bytes(), "");
    add("long-comment", format!("{head}# {}\n", long("c", 4 << 20)).into_bytes(), "");
    add("deep-arrays", format!("{head}[deps]\nx = {}1{}\n", long("[", 100_000), long("]", 100_000)).into_bytes(), "nested more than 64 levels");
    add("deep-tables", format!("{head}[deps]\nx = {}1{}\n", long("{a=", 100_000), long("}", 100_000)).into_bytes(), "nested more than 64 levels");
    v
}

#[test]
fn a_damaged_manifest_ends_every_command_in_an_answer() {
    let (root, app) = package("manifestbad");
    let valid_lock = {
        assert_eq!(flaw(&app, &["lock"]), None);
        std::fs::read(app.join("siq.lock")).unwrap()
    };
    let mut found = vec![];
    for (name, manifest, words) in manifests() {
        for with_lock in [false, true] {
            for args in COMMANDS {
                std::fs::write(app.join("siq.toml"), &manifest).unwrap();
                if with_lock {
                    std::fs::write(app.join("siq.lock"), &valid_lock).unwrap();
                } else {
                    let _ = std::fs::remove_file(app.join("siq.lock"));
                }
                if let Some(f) = flaw(&app, args) {
                    found.push(format!("manifest `{name}`{}: {f}", if with_lock { " with a lock" } else { "" }));
                }
                if !with_lock && !words.is_empty() && args[0] == "check" && args.len() == 1 {
                    if let Some(f) = refusal(&app, args, "siq.toml", words) {
                        found.push(format!("manifest `{name}`: {f}"));
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(found.is_empty(), "{} findings:\n{}", found.len(), found.join("\n"));
}
