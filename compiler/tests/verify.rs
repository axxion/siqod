//! The SIR verifier (`selfhost/src/verify.sq`, 6.3a): the intermediate representation must be sound after every pass,
//! on every program of the repository, and the verifier must catch deliberately broken SIR.
//!
//! `siq sir FILE --verify` runs the whole pipeline (lowering, `comptime`, every optimizer pass, reference counting,
//! the state machines of `coro`) and checks after each step: it prints `ok`, or `error[E0900]` lines naming the pass,
//! the function, the block and the value. `siq sir FILE --verify-mutants` breaks the program in memory in each way
//! `mutants.sq` knows, before reference counting and after the whole pipeline, and says for each whether the verifier
//! noticed. `siq build --verify` runs the same checks inside a build.

mod common;

use common::{parallel, scratch, siq, siq_in};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

/// Every program of the repository that may compile: examples, the test programs that show what a pass must keep, and every program of the
/// tests that waits or leaves something behind (`task`, `net`, `with`, `defer`): what a cancel does to a function is written by the last
/// pass, and it was wrong once in programs that nobody verified. A program that does not check is skipped below.
fn programs() -> Vec<PathBuf> {
    let mut files = vec![];
    for dir in ["../examples", "tests/opt", "tests/opt_traps", "tests/heap", "tests/lib", "tests/comptime", "tests/slow", "tests/cli/run", "tests/png", "tests/embed"] {
        sources(&root().join(dir), &mut files);
    }
    let mut others = vec![];
    sources(&root().join("tests"), &mut others);
    let waits = |f: &PathBuf| std::fs::read_to_string(f).is_ok_and(|t| ["std.task", "std.net", "std.http", "std.ws", "with ", "defer "].iter().any(|w| t.contains(w)));
    files.extend(others.into_iter().filter(|f| waits(f)));
    files.sort();
    files.dedup();
    files
}

#[test]
fn every_program_of_the_repository_is_sound_after_every_pass() {
    let files = programs();
    let results = parallel(&files, |f| {
        // A module of a package is read from where the package is.
        let own = f.parent().unwrap();
        let dir = own.ancestors().take_while(|d| *d != root()).find(|d| d.join("siq.toml").exists()).unwrap_or(own).to_path_buf();
        let name = f.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/");
        let o = siq_in(&dir, &["sir", &name, "--verify"]);
        (f.clone(), o.status, format!("{}{}", o.stdout, o.stderr))
    });
    let mut verified = 0;
    let mut broken = vec![];
    for (f, status, text) in results {
        if status == 0 && text.trim() == "ok" {
            verified += 1;
        } else if text.contains("E0900") {
            broken.push(format!("{}:\n{}", f.display(), text.lines().take(6).collect::<Vec<_>>().join("\n")));
        }
        // Anything else is a program that does not compile (on purpose: `error.sq`) and has no SIR.
    }
    assert!(broken.is_empty(), "the verifier found unsound SIR:\n{}", broken.join("\n"));
    assert!(verified >= 700, "only {verified} programs were verified");
}

#[test]
fn the_compiler_is_sound_after_every_pass_when_it_builds_itself() {
    let dir = scratch("verify-self");
    let out = dir.join("stage.exe");
    let o = siq_in(&root().join("../selfhost"), &["build", ".", "--verify", "-o", &out.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(!o.stderr.contains("E0900"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The kinds of damage the mutants make; each must be caught on some program of the set below.
const KINDS: [&str; 24] = [
    "no-terminator",
    "jump-out-of-range",
    "jump-arg-count",
    "branch-on-non-bool",
    "binop-type",
    "use-before-def",
    "use-not-dominated",
    "defined-twice",
    "never-defined",
    "frame-defined-twice",
    "frame-never-defined",
    "call-arity",
    "call-bad-target",
    "return-type",
    "tuple-get-range",
    "field-range",
    "dup-before-rc",
    "rc-delete-dup",
    "rc-delete-drop",
    "rc-double-drop",
    "rc-leak-dup",
    "rc-drop-early",
    "rc-drop-borrowed",
    "rc-take-borrowed",
];

#[test]
fn broken_sir_is_caught() {
    let set = ["../examples/shapes.sq", "../examples/users.sq", "tests/lib/buf.sq", "tests/heap/linked_list.sq", "tests/heap/mut_field_updates.sq", "tests/heap/enum_in_struct.sq", "tests/heap/tuple_recursion.sq", "tests/heap/closure_env.sq", "tests/cancel/after_pad.sq", "tests/cancel/endless.sq"];
    let files: Vec<PathBuf> = set.iter().map(|p| root().join(p)).collect();
    let results = parallel(&files, |f| {
        let dir = f.parent().unwrap().to_path_buf();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let o = siq_in(&dir, &["sir", &name, "--verify-mutants"]);
        assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        (name, o.stdout)
    });
    let mut caught = BTreeSet::new();
    for (name, text) in &results {
        for line in text.lines() {
            assert!(!line.starts_with("MISSED"), "{name}: the verifier did not notice: {line}");
            assert!(!line.starts_with("unsound"), "{name}: {line}");
            if let Some(rest) = line.strip_prefix("caught ") {
                caught.insert(rest.split(' ').next().unwrap().to_string());
            }
        }
    }
    for k in KINDS {
        assert!(caught.contains(k), "no program showed that `{k}` is caught (caught: {caught:?})");
    }
}

#[test]
fn a_clean_program_has_no_findings_and_the_flag_is_known() {
    let dir = common::program("t.sq", "fn main() {\nlet xs = [1, 2, 3]\nprint(xs.map(_ * 2))\n}\n");
    let o = siq_in(&dir, &["sir", "t.sq", "--verify"]);
    assert_eq!((o.status, o.stdout.trim()), (0, "ok"), "{}", o.stderr);
    let o2 = siq_in(&dir, &["sir", "t.sq", "--verify-each"]);
    assert_eq!((o2.status, o2.stdout.trim()), (0, "ok"), "{}", o2.stderr);
    let o = siq_in(&dir, &["explain", "E0900"]);
    assert_eq!(o.status, 0);
    assert!(o.stdout.contains("verifier"), "{}", o.stdout);
    let _ = (siq(), std::fs::remove_dir_all(&dir));
}
