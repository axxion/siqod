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


#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn what_leaks_today_natively() {
    let dir = package("secret-plain-native", "plain");
    // The tools (`siq test`, the trace, the benchmark) run on the interpreter or build for themselves: compared once, in the interpreter test.
    let got = table_of(&dir, true, true) + &channels(&dir, true);
    let want = plain_expected();
    assert!(want.starts_with(&got), "native:\n{got}\ninterpreter table:\n{want}");
}






