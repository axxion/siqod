//! Drawn programs run natively against the interpreter (`docs/verification.md`): `siq selfcheck-opt drawn SEED COUNT` writes a source file with `COUNT` programs of
//! each kind of `selfhost/src/progcheck.sq` (several functions, recursion, `mut` and `own` parameters, closures, lists with several names, float loops), and
//! `drawn-want` says what each does on the interpreter that never writes in place and runs no optimizer pass. The file is built with and without the optimizer, with the vector
//! loops that are off by default, and with flat lists, all with the leak check: this is where a list that is written in place while another name holds it, a missing or
//! doubled release and a wrong vector instruction show, which the passes checked on the interpreter (`opt_exh.rs`) cannot.
//!
//! By hand, for other programs: `SIQ_DRAWN_SEED=N` and `SIQ_DRAWN_COUNT=N`.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Case {
    /// The arguments that select it: the program and its input.
    args: [String; 2],
    /// The innermost line of the text and the message of the trap.
    trap: Option<(usize, String)>,
    printed: Vec<String>,
}

fn siq_text(args: &[&str]) -> String {
    let out = common::siq_in(&common::root(), args);
    assert_eq!(out.status, 0, "siq {args:?}: {}", out.stderr);
    out.stdout
}

fn cases(want: &str) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for line in want.lines().filter(|l| !l.is_empty()) {
        assert!(!line.starts_with("FAIL"), "{line}");
        let p: Vec<&str> = line.splitn(5, ' ').collect();
        if p[0] == "=" && p.len() == 3 {
            out.push(Case { args: [p[1].into(), p[2].into()], trap: None, printed: vec![] });
        } else if p[0] == "!" && p.len() == 5 {
            out.push(Case { args: [p[1].into(), p[2].into()], trap: Some((p[3].parse().unwrap(), p[4].into())), printed: vec![] });
        } else {
            out.last_mut().unwrap().printed.push(line.into());
        }
    }
    out
}

/// What `main` prints for a case.
fn lines_of(c: &Case) -> Vec<String> {
    let mut out = vec![format!("= {} {}", c.args[0], c.args[1])];
    out.extend(c.printed.iter().cloned());
    out
}

fn text_lines(bytes: &[u8]) -> Vec<String> {
    common::text(bytes).lines().filter(|l| !l.is_empty()).map(String::from).collect()
}

/// The first difference of the build `exe` from what is wanted: all the runs that end in one process, and a process for each trap.
fn differs(exe: &Path, ends: &[&Case], traps: &[&Case]) -> Option<String> {
    let args: Vec<&str> = ends.iter().flat_map(|c| c.args.iter().map(String::as_str)).collect();
    let out = common::run_exe(exe, &args);
    let got = text_lines(&out.stdout);
    let mut at = 0;
    for c in ends {
        for want in lines_of(c) {
            if got.get(at) != Some(&want) {
                return Some(format!("program {} with input {}: `{}`, not `{want}`", c.args[0], c.args[1], got.get(at).map_or("the end", |s| s.as_str())));
            }
            at += 1;
        }
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() || !err.is_empty() || at != got.len() {
        return Some(format!("ended with {}: {err}", out.status));
    }
    let bad = common::parallel(traps, |c| {
        let (line, message) = c.trap.as_ref().unwrap();
        let out = common::run_exe(exe, &[&c.args[0], &c.args[1]]);
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        let first = err.lines().next().unwrap_or("").to_string();
        let place = err.lines().skip(1).filter(|l| l.contains(".sq:")).find_map(|l| l.rsplit(':').next()?.trim().parse::<usize>().ok()).unwrap_or(0);
        let same = first == format!("error: {message}") && place == *line && text_lines(&out.stdout) == lines_of(c);
        (!same).then(|| format!("program {} with input {}: `{first}` at line {place}, not `{message}` at line {line}\n{}", c.args[0], c.args[1], common::text(&out.stdout)))
    });
    bad.into_iter().flatten().next()
}

fn number(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default)
}

#[test]
fn drawn_programs_do_natively_what_the_interpreter_says() {
    let seed = number("SIQ_DRAWN_SEED", 1).to_string();
    let count = number("SIQ_DRAWN_COUNT", 10).to_string();
    let source = siq_text(&["selfcheck-opt", "drawn", &seed, &count]);
    let all = cases(&siq_text(&["selfcheck-opt", "drawn-want", &seed, &count]));
    let ends: Vec<&Case> = all.iter().filter(|c| c.trap.is_none()).collect();
    // A process each: a sample of them.
    let traps: Vec<&Case> = all.iter().filter(|c| c.trap.is_some()).step_by(4).collect();
    assert!(ends.len() > 100 && traps.len() > 15, "{} runs that end, {} traps", ends.len(), traps.len());
    let builds: [(&str, &[&str]); 4] = [
        ("noopt", &["--no-opt", "--check-leaks"]),
        ("opt", &["--check-leaks"]),
        ("optional", &["--opt=all,vecx,iv,tail,gvn,room", "--check-leaks"]),
        ("flat", &["--flat-lists", "--check-leaks"]),
    ];
    let bad: Vec<String> = common::parallel(&builds, |(name, flags)| {
        // `common::program` removes its directory with the thread, so the program runs here.
        let exe = common::build_exe(&format!("drawn_{name}"), &source, flags).unwrap_or_else(|e| panic!("{name}: {e}"));
        differs(&exe, &ends, &traps).map(|d| format!("{name}, seed {seed}: {d}"))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 9.1188: the proof that a counter does not start below zero looks at both sides of a sum. With `x1 = x0 + x0`, `x2 = x1 + x1`, ... that is twice the work for each
/// step of the chain, so the sums it looks at are counted.
#[test]
fn a_chain_of_sums_compiles_in_linear_time() {
    let steps = 60;
    let mut src = String::from("fn f(xs: List[Int], ys: List[Float]) -> Float {\n    var s = 0.0\n    let x0 = xs.len()\n");
    for k in 0..steps {
        src.push_str(&format!("    let x{} = x{k} + x{k}\n", k + 1));
    }
    src.push_str(&format!("    var i = x{steps}\n    while i < ys.len() {{\n        s += ys[i]\n        i += 1\n    }}\n    s\n}}\n\nfn main() {{\n    print(f([], [1.5, 2.5]))\n}}\n"));
    let dir = common::program("sums.sq", &src);
    for list in ["--opt=all", "--opt=all,vecx"] {
        let mut build = Command::new(common::siq());
        build.current_dir(&dir).args(["build", "sums.sq", "-o", "sums.exe", list]).stdout(Stdio::null());
        // Without the count it would not end in a lifetime, so it is not waited for as long as the other programs of the tests are.
        let mut child = build.spawn().unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_secs(60) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{list}: the chain of {steps} sums is not compiled after 60 s");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(status.success(), "{list}: {status}");
        assert_eq!(common::text(&common::run_exe(&dir.join("sums.exe"), &[]).stdout).trim(), "4.0");
    }
}
