//! What leaks a secret (9.515) and `std.secret` (9.516). The package `tests/secret` holds a canary text and sends it through every channel
//! the language and the library have, with two kinds of carrier (`kinds/plain.sq`: the text itself, `kinds/sealed.sq`: a `secret.Secret`):
//! `src/cases.sq` prints a row for each formatter and carrier and, run with a mode, writes the canary to one channel outside the program
//! (standard output, the log, the `err` of `main`, a panic, a trap, a network write, a save slot); `src/encode.sq` (plain only) holds the
//! encoders; `src/fails.sq`, `src/simtest.sq` and `src/benches.sq` are what `siq test`, `siq test --sim --trace` and `siq bench` print.
//! A leak is the canary text, its hex, its base64 (both alphabets) or its first bytes as numbers in what a process wrote.
//! `expected_plain.txt` states what leaks today (a value of the language is printable everywhere: that is the table) and
//! `expected_sealed.txt` must have no leak; both are the same on the interpreter and natively. `refuse/*.sq` are programs that do not
//! compile for a `Secret` (the encoders, `==`, `<`, a hash, text where a `Str` is wanted), `refuse/expected.txt` has their single error.
//! The mutants (a `Secret` that holds its value in a field, with an `Eq`, that does not count, that shows its value) must each be caught.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/secret";
const CANARY: &str = "SQCANARY-4f9a0c2e7b13d5a8-LEAKED!";

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

/// The package in a scratch directory with the carrier kind (`plain` or `sealed`) installed as `src/kind.sq`.
fn package(tag: &str, kind: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(CHECK), &dir);
    std::fs::copy(dir.join(format!("kinds/{kind}.sq")), dir.join("src/kind.sq")).unwrap();
    if kind == "sealed" {
        // The encoders compile for the plain kind only (a `Secret` has no JSON form): `refuse/` holds what the sealed kind says to them.
        std::fs::remove_file(dir.join("src/encode.sq")).unwrap();
    }
    dir
}

fn expected(name: &str) -> String {
    std::fs::read_to_string(common::root().join(CHECK).join(name)).unwrap().replace("\r\n", "\n")
}

fn base64(bytes: &[u8], url: bool) -> String {
    let t: &[u8] = if url { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_" } else { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/" };
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(t[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if !url {
                out.push('=');
            }
        }
    }
    out
}

/// Whether `text` holds the canary in any of its forms.
fn leaks(text: &str) -> bool {
    let b = CANARY.as_bytes();
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let nums = |sep: &str| b[..6].iter().map(|x| x.to_string()).collect::<Vec<_>>().join(sep);
    [CANARY.to_string(), hex, base64(b, false), base64(b, true), nums(", "), nums(",")].iter().any(|f| text.contains(f.as_str()))
}

fn lines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The channels that leave the program: the mode, and whether the output of the process holds the canary, with the status.
const MODES: [&str; 10] = ["print", "log", "main-err", "panic", "unwrap", "expect", "trap-index", "trap-overflow", "net-write", "save"];

fn exe_name(dir: &Path, name: &str) -> PathBuf {
    dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() })
}

/// What a run of `cases.sq` with `mode` did, one line: `mode: LEAK|ok (status N)`. `native` builds the program first.
fn channel(dir: &Path, mode: &str, native: bool) -> String {
    let (status, text) = if native {
        let exe = exe_name(dir, "cases");
        if !exe.exists() {
            let o = common::siq_in(dir, &["build", "src/cases.sq", "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{}", o.stderr);
        }
        let ran = common::output_within(Command::new(&exe).arg(mode)).unwrap();
        (ran.status.code().unwrap_or(-1), common::text(&ran.stdout) + &common::text(&ran.stderr))
    } else {
        let o = common::siq_in(dir, &["run", "src/cases.sq", "--", mode]);
        (o.status, o.stdout + &o.stderr)
    };
    // A trap ends with 101 on the interpreter and natively; `main` returning an error is 1.
    format!("{mode}: {} (status {status})", if leaks(&text) { "LEAK" } else { "ok" })
}

fn channels(dir: &Path, native: bool) -> String {
    let mut out = String::new();
    for m in MODES {
        out += &channel(dir, m, native);
        out.push('\n');
    }
    out
}

/// The three runs of the tools: `siq test` on the failing tests, `siq test --sim --trace`, `siq bench`; what they wrote, scanned.
fn tools(dir: &Path) -> String {
    let mut out = String::new();
    let o = common::siq_in(dir, &["test", "src/fails.sq"]);
    out += &format!("siq test (failures): {} (status {})\n", if leaks(&(o.stdout.clone() + &o.stderr)) { "LEAK" } else { "ok" }, o.status);
    let trace = dir.join("trace.txt");
    let o = common::siq_in(dir, &["test", "src/simtest.sq", "--sim", "--seed", "1", "--trace", &trace.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let t = std::fs::read_to_string(&trace).unwrap();
    out += &format!("siq test --sim output: {}\n", if leaks(&(o.stdout.clone() + &o.stderr)) { "LEAK" } else { "ok" });
    out += &format!("siq test --sim trace: {}\n", if leaks(&t) { "LEAK" } else { "ok" });
    let o = common::siq_in(dir, &["bench", "src/benches.sq", "--millis", "50"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    out += &format!("siq bench: {}\n", if leaks(&(o.stdout.clone() + &o.stderr)) { "LEAK" } else { "ok" });
    out
}

fn table_of(dir: &Path, native: bool, plain: bool) -> String {
    let mut out = String::new();
    let mut programs = vec!["cases"];
    if plain {
        programs.push("encode");
    }
    for p in programs {
        let src = format!("src/{p}.sq");
        let text = if native {
            let exe = exe_name(dir, p);
            let o = common::siq_in(dir, &["build", &src, "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{}", o.stderr);
            let ran = common::output_within(&mut Command::new(&exe)).unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            common::text(&ran.stdout)
        } else {
            let o = common::siq_in(dir, &["run", &src]);
            assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
            o.stdout
        };
        out += &lines(&text);
    }
    out
}

fn same(got: &str, name: &str) {
    if std::env::var_os("SIQ_BLESS").is_some() {
        std::fs::write(common::root().join(CHECK).join(name), got).unwrap();
    }
    let want = expected(name);
    if got != want {
        let n = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!("differs from {name} at line {}:\n got: {}\nwant: {}\n--- all:\n{got}", n + 1, got.lines().nth(n).unwrap_or("(none)"), want.lines().nth(n).unwrap_or("(none)"));
    }
}

fn plain_expected() -> String {
    expected("expected_plain.txt")
}

#[test]
fn what_leaks_today_on_the_interpreter() {
    let dir = package("secret-plain-interp", "plain");
    let got = table_of(&dir, false, true) + &channels(&dir, false) + &tools(&dir);
    assert!(got.contains("LEAK"), "the plain carriers must leak: that is the table");
    same(&got, "expected_plain.txt");
}

#[test]
fn nothing_leaks_from_a_secret_on_the_interpreter() {
    let dir = package("secret-sealed-interp", "sealed");
    let got = table_of(&dir, false, false) + &channels(&dir, false) + &tools(&dir);
    assert!(!got.contains("LEAK"), "{got}");
    same(&got, "expected_sealed.txt");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn what_leaks_today_natively() {
    let dir = package("secret-plain-native", "plain");
    // The tools (`siq test`, the trace, the benchmark) run on the interpreter or build for themselves: compared once, in the interpreter test.
    let got = table_of(&dir, true, true) + &channels(&dir, true);
    let want = plain_expected();
    assert!(want.starts_with(&got), "native:\n{got}\ninterpreter table:\n{want}");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn nothing_leaks_from_a_secret_natively() {
    let dir = package("secret-sealed-native", "sealed");
    let got = table_of(&dir, true, false) + &channels(&dir, true);
    let want = expected("expected_sealed.txt");
    assert!(want.starts_with(&got), "native:\n{got}\ninterpreter table:\n{want}");
    assert!(!got.contains("LEAK"), "{got}");
}

/// A `Secret` is refused by the encoders, `==`, `<`, a derived `Hash`, a `Map` key, the list methods and the functions that take text: one error each
/// (one for each bound of a library type that is not met: `contains` is `Eq`, `sorted` is `Ord`).
fn refusals(dir: &Path, std: Option<&Path>) -> String {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("refuse")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".sq")).collect();
    names.sort();
    let mut out = String::new();
    for n in names {
        let rel = format!("refuse/{n}");
        let mut args = vec!["check", rel.as_str(), "--brief"];
        let s = std.map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
        if std.is_some() {
            args.push("--std");
            args.push(&s);
        }
        let o = common::siq_in(dir, &args);
        out += &lines(&o.stdout);
        out += &lines(&o.stderr);
        if o.status == 0 {
            out += &format!("{rel} compiles\n");
        }
        // A machine fix never inserts the release.
        if std.is_some() {
            continue;
        }
        let mut jargs = vec!["check", rel.as_str(), "--json"];
        if std.is_some() {
            jargs.push("--std");
            jargs.push(&s);
        }
        let j = common::siq_in(dir, &jargs);
        assert!(!j.stdout.contains("reveal") && !j.stderr.contains("reveal"), "a fix of {rel} writes `reveal`: {}", j.stdout);
    }
    out
}

#[test]
fn a_secret_is_refused_where_it_would_be_written_or_compared() {
    let dir = package("secret-refuse", "sealed");
    let got = refusals(&dir, None);
    same(&got, "refuse/expected.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

/// No refusal offers what cannot be done (9.546): `Secret` is a type of the library, so neither a note nor a fix says "derive it" (on it, or on a wrapper
/// of it), and the one that says why names the type; the bounds of `Map.new` and `contains` are named in a note.
#[test]
fn a_refusal_of_a_secret_offers_no_derive() {
    let dir = package("secret-no-derive", "sealed");
    let mut names: Vec<String> = std::fs::read_dir(dir.join("refuse")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".sq")).collect();
    names.sort();
    for n in names {
        let rel = format!("refuse/{n}");
        let o = common::siq_in(&dir, &["check", rel.as_str()]);
        let text = lines(&o.stdout) + &lines(&o.stderr);
        assert!(!text.contains("derive it") && !text.contains("= fix"), "{rel} offers a derive:\n{text}");
        if matches!(n.as_str(), "eq.sq" | "order.sq" | "map_key.sq" | "list_methods.sq" | "derive_eq.sq") {
            assert!(text.contains("by design"), "{rel} does not say why:\n{text}");
        }
        if n == "map_key.sq" {
            assert!(text.contains("`new` is declared for `Map[K, V]` where `K: Ord`"), "{text}");
        }
        if n == "list_methods.sq" {
            assert!(text.contains("`contains` is declared for `List[T]` where `T: Eq`") && text.contains("`sorted` is declared for `List[T]` where `T: Ord`"), "{text}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Five damaged copies of `std/secret.sq`: the value held in a field (a derived `Json`, `Eq` and `Show` of the language see it), an `Eq`, a `reveal` that does not
/// count, a `Show` that writes the value, and a `reveal` that writes the value into a panic text. Each must still compile and each must change what the tests above
/// compare (a leak in the table, a run that ends in a trap, a count that is not 3, a refusal that is no longer one).
#[test]
fn the_mutants_of_the_module_are_caught() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/secret.sq")).unwrap().replace("\r\n", "\n");
    let mutants: [(&str, Vec<(&str, &str)>); 5] = [
        ("held in a field", vec![("priv take:||->T", "priv take:T"), ("secret.Secret{take:||value}", "secret.Secret{take:value}"), ("(self.take)()", "self.take"), ("(other.take)()", "other.take")]),
        ("with an Eq", vec![("impl[T]Show for secret.Secret[T]{", "impl[T]Eq for secret.Secret[T]{\nfn eq(self,other:secret.Secret[T])->Bool{\ntrue\n}\n}\nimpl[T]Show for secret.Secret[T]{")]),
        ("without the count", vec![("secret.sys_store(at,secret.sys_load(at)+1)", "let _unused=at")]),
        ("showing the value", vec![("impl[T]Show for secret.Secret[T]{\nfn show(self)->Str{\nsecret.REDACTED", "impl[T:Show]Show for secret.Secret[T]{\nfn show(self)->Str{\n\"{(self.take)()}\"")]),
        ("writing the value in reveal", vec![("impl[T]secret.Secret[T]{", "impl[T:Show]secret.Secret[T]{"), ("pub fn reveal(self)->T{\n", "pub fn reveal(self)->T{\npanic(\"{(self.take)()}\")\n")]),
    ];
    let sealed = package("secret-mutants", "sealed");
    for (name, edits) in mutants {
        let mut text = src.clone();
        for (from, to) in &edits {
            assert!(text.contains(from), "{name}: `{from}` is not in secret.sq");
            text = text.replace(from, to);
        }
        let std = common::scratch("secret-mutant-std");
        copy(&common::root().join("compiler/std"), &std);
        std::fs::write(std.join("secret.sq"), text).unwrap();
        let sd = std.to_string_lossy().to_string();
        let o = common::siq_in(&sealed, &["run", "src/cases.sq", "--std", &sd]);
        assert!(!o.stderr.contains("does not compile"), "the mutant `{name}` is not a program:\n{}", o.stderr);
        let table = lines(&o.stdout);
        let caught_table = o.status != 0 || leaks(&(o.stdout.clone() + &o.stderr)) || table.contains("LEAK") || !table.contains("releases after 3");
        let caught_refusals = refusals(&sealed, Some(&std)) != expected("refuse/expected.txt");
        assert!(caught_table || caught_refusals, "the mutant `{name}` was not caught:\n{table}");
        let _ = std::fs::remove_dir_all(&std);
    }
}

#[test]
fn the_release_shows_in_the_simulation_trace() {
    let dir = package("secret-sim-count", "sealed");
    let trace = dir.join("trace.txt");
    let o = common::siq_in(&dir, &["test", "src/simtest.sq", "--sim", "--seed", "1", "--trace", &trace.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let t = std::fs::read_to_string(&trace).unwrap();
    assert_eq!(t.matches("draw 2 ->").count(), 1, "{t}");
    assert!(!leaks(&t) && !leaks(&o.stdout));
    let plain = package("secret-sim-count-plain", "plain");
    let o = common::siq_in(&plain, &["test", "src/simtest.sq", "--sim", "--seed", "1", "--trace", &trace.to_string_lossy()]);
    assert_eq!(o.status, 0);
    assert_eq!(std::fs::read_to_string(&trace).unwrap().matches("draw 2 ->").count(), 0);
}

/// `std.secret` stays small: the public names are the type, `new`, `reveal`, `equal`, `equal_text`, `releases` and `REDACTED`, and no
/// function of the module writes (`print`, `eprint`, `log`) or encodes.
#[test]
fn the_module_is_small_and_never_writes() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/secret.sq")).unwrap().replace("\r\n", "\n");
    let mut public: Vec<String> = src.lines().filter(|l| l.starts_with("pub ")).map(|l| l.split(['(', '{', ':', '[']).next().unwrap().trim().to_string()).collect();
    public.sort();
    assert_eq!(public, ["pub const REDACTED", "pub fn equal", "pub fn equal_text", "pub fn new", "pub fn releases", "pub fn reveal", "pub struct Secret"].map(String::from).to_vec());
    for bad in ["print(", "eprint(", "log.", "json.", "io."] {
        let code: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        assert!(!code.contains(bad), "secret.sq uses `{bad}`");
    }
}
