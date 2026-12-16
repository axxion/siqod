//! The determinism corpus (9.355): one small program for each row of the probe table (`docs/verification.md`), run twice and on every
//! backend this machine has, and the output must be the same bytes. Every program of `tests/determinism/` that has no `.pin` file is
//! "stable": its stdout, its exit status and the first `error:` line must be equal on all of
//!
//!   interp, interp2 (the second run), interp-noopt (`--no-opt`), interp-t7 (`SIQ_THREADS=7`),
//!   native, native2, native-t1, native-t3, native-t7, native-t24 (the thread counts; the programs here are
//!   written to give the same bytes at all of them), wasm (built by `siq`, run by node), and
//!   linux, linux2, linux-t1, linux-t3, linux-t7 (a `--target linux` build run in WSL, when `SIQ_DET_LINUX=1`),
//!
//! and equal to the golden file `NAME.out` beside the program (the interpreter's output; `SIQ_BLESS=1` rewrites it, and a diff is
//! read before it is kept). A program with a `NAME.pin` file is a documented difference: its `reason:` says why, each `differs: A B`
//! says which two backends must NOT agree (so a change that removes the difference is noticed), `equal: A B ...` names the backends
//! that must still agree, `same-error-line: A B ...` the ones whose first `error:` line must agree, `skip: DIM reason` a backend that
//! cannot run it. A test file (a program with `test` blocks) runs as `siq test --sim --seed S --show-output` for three seeds; the
//! `(N seeds, M us)` timing of its lines is masked. AArch64, RISC-V and macOS are the fuzz driver's (`fuzz/run.py`), not run here.
//!
//! The same routine judges four mutants (a `par_reduce` cut by the thread count, a `Map` that iterates in insertion order, a `libm`
//! call in `math.sq`, a program that prints a pointer): each must fail it.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("determinism")
}

/// What one run of one backend gave.
#[derive(Clone, PartialEq, Debug)]
struct Obs {
    status: i32,
    stdout: String,
    err_line: String,
}

fn obs_of(status: i32, stdout: &[u8], stderr: &[u8]) -> Obs {
    let err = common::text(stderr);
    let err_line = err.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string();
    Obs { status, stdout: common::text(stdout), err_line }
}

fn run_cmd(cmd: &mut Command) -> Obs {
    let o = common::output_within(cmd).unwrap();
    obs_of(o.status.code().unwrap_or(-1), &o.stdout, &o.stderr)
}

fn first_difference(a: &Obs, b: &Obs) -> String {
    if a.status != b.status {
        return format!("status {} against {}", a.status, b.status);
    }
    if a.err_line != b.err_line {
        return format!("first error line `{}` against `{}`", a.err_line, b.err_line);
    }
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.stdout.lines().collect(), b.stdout.lines().collect());
    for i in 0..la.len().max(lb.len()) {
        let (x, y) = (la.get(i).copied().unwrap_or("<end>"), lb.get(i).copied().unwrap_or("<end>"));
        if x != y {
            let cut = |s: &str| s.chars().take(120).collect::<String>();
            return format!("line {}: `{}` against `{}`", i + 1, cut(x), cut(y));
        }
    }
    "equal".to_string()
}

/// The `(N seeds, M us` timing of a `siq test` line, which moves from run to run, replaced by a fixed text (the trace hash after it stays: it
/// is the same on every run); `prefix` (the directory of the program) is dropped.
fn mask(text: &str, prefix: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut l = line.replace(prefix, "").replace(&prefix.replace(char::from(92u8), "/"), "");
        if let Some(b) = l.find(" seeds, ") {
            if let Some(p) = l[..b].rfind('(') {
                let rest = l[b + 8..].to_string();
                let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
                if l[p + 1..b].chars().all(|c| c.is_ascii_digit()) && digits > 0 && rest[digits..].starts_with(" us") {
                    l = format!("{}(N seeds, M us{}", &l[..p], &rest[digits + 3..]);
                }
            }
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// A `.pin` file.
#[derive(Default, Debug)]
struct Pin {
    reason: String,
    differs: Vec<(String, String)>,
    equal: Vec<Vec<String>>,
    same_err: Vec<Vec<String>>,
    host_limit: Vec<(String, String)>,
    skip: Vec<String>,
    child: Option<String>,
}

fn parse_pin(text: &str) -> Pin {
    let mut p = Pin::default();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (key, rest) = line.split_once(':').unwrap_or((line, ""));
        let words: Vec<String> = rest.split_whitespace().map(String::from).collect();
        match key {
            "reason" => p.reason = rest.trim().to_string(),
            "differs" => p.differs.push((words[0].clone(), words[1].clone())),
            "equal" => p.equal.push(words),
            "same-error-line" => p.same_err.push(words),
            "host-limit" => p.host_limit.push((words[0].clone(), words[1].clone())),
            "skip" => p.skip.push(words[0].clone()),
            "child" => p.child = Some(words[0].clone()),
            other => panic!("unknown pin directive `{other}`"),
        }
    }
    p
}

fn is_test_file(src: &str) -> bool {
    src.lines().any(|l| l.starts_with("test \"") || l.starts_with("test fn"))
}

/// The programs of the corpus: (name, source, pin).
fn programs() -> Vec<(String, String, Option<Pin>)> {
    let mut names: Vec<String> = std::fs::read_dir(corpus_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".sq")).map(String::from))
        .filter(|n| !n.ends_with("_child"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let src = std::fs::read_to_string(corpus_dir().join(format!("{n}.sq"))).unwrap();
            let pin = std::fs::read_to_string(corpus_dir().join(format!("{n}.pin"))).ok().map(|t| parse_pin(&t));
            (n, src, pin)
        })
        .collect()
}

/// The command that runs a wasm module (the module's path follows), if there is one: `SIQOD_WASMTIME` or node.
fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

fn wsl_path(p: &Path) -> Option<String> {
    let s = p.to_string_lossy().replace('\\', "/");
    let b = s.as_bytes();
    (b.len() > 2 && b[1] == b':').then(|| format!("/mnt/{}{}", (b[0] as char).to_ascii_lowercase(), &s[2..]))
}

const LINUX_DIMS: [&str; 5] = ["linux", "linux2", "linux-t1", "linux-t3", "linux-t7"];

/// The programs built for Linux and run in WSL (Ubuntu, the guard and the lock of the machine) once for the whole corpus; the
/// observations by (program, dim). Empty when `SIQ_DET_LINUX` is not `1` or WSL is not there.
fn linux_runs(progs: &[(String, String, Option<Pin>)], stdroot: Option<&Path>) -> HashMap<(String, String), Obs> {
    let mut got = HashMap::new();
    if std::env::var("SIQ_DET_LINUX").as_deref() != Ok("1") || !cfg!(windows) {
        return got;
    }
    let root = common::scratch("det-linux");
    let src = root.join("src");
    let elf = root.join("elf");
    let out = root.join("out");
    for d in [&src, &elf, &out] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut names: Vec<String> = vec![];
    for (n, s, _) in progs {
        if !is_test_file(s) {
            names.push(n.clone());
        }
        std::fs::write(src.join(format!("{n}.sq")), s).unwrap();
    }
    std::fs::copy(corpus_dir().join("proc_child.sq"), src.join("proc_child.sq")).unwrap();
    let all: Vec<String> = names.iter().cloned().chain(["proc_child".to_string()]).collect();
    let built = common::parallel(&all, |n| {
        let mut args = vec!["build".to_string(), format!("{n}.sq"), "--target".into(), "linux".into(), "-o".into(), elf.join(format!("{n}.elf")).to_string_lossy().into_owned()];
        if let Some(s) = stdroot {
            args.push("--std".into());
            args.push(s.to_string_lossy().into_owned());
        }
        let o = common::siq_in(&src, &args.iter().map(String::as_str).collect::<Vec<_>>());
        (n.clone(), o.status == 0)
    });
    let ok: Vec<String> = built.iter().filter(|(_, ok)| *ok).map(|(n, _)| n.clone()).collect();
    let (Some(elf_w), Some(out_w)) = (wsl_path(&elf), wsl_path(&out)) else { return got };
    let mut script = String::from("#!/bin/bash\ntest -d /root/.siq || { echo guard; exit 3; }\nexec 9>/root/linux-slot.lock\nflock 9\n");
    script.push_str(&format!("T=/root/det-$$\nmkdir -p $T/w\ncp {elf_w}/*.elf $T/\nchmod +x $T/*.elf\ncd $T/w\n"));
    for n in &ok {
        for d in LINUX_DIMS {
            let threads = d.strip_prefix("linux-t").map(|t| format!("SIQ_THREADS={t} ")).unwrap_or_default();
            script.push_str(&format!(
                "{threads}DET_CHILD=$T/proc_child.elf timeout 120 $T/{n}.elf > {out_w}/{n}.{d}.out 2> {out_w}/{n}.{d}.err; echo $? > {out_w}/{n}.{d}.st\n"
            ));
        }
    }
    script.push_str("cd /\nrm -rf $T\n");
    std::fs::write(root.join("run.sh"), script.replace("\r\n", "\n")).unwrap();
    let sh = wsl_path(&root.join("run.sh")).unwrap();
    let o = Command::new("wsl").args(["-d", "Ubuntu", "--", "bash", &sh]).output().expect("wsl");
    assert!(o.status.success(), "the WSL run failed ({:?}): {}{}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    for n in &ok {
        for d in LINUX_DIMS {
            let rd = |ext: &str| std::fs::read(out.join(format!("{n}.{d}.{ext}"))).unwrap_or_default();
            let st: i32 = String::from_utf8_lossy(&rd("st")).trim().parse().unwrap_or(-1);
            got.insert((n.clone(), d.to_string()), obs_of(st, &rd("out"), &rd("err")));
        }
    }
    got
}

/// What `check_program` runs and where the standard library comes from.
struct Setup<'a> {
    dims: Vec<&'static str>,
    std: Option<&'a Path>,
    wasm: Option<Vec<String>>,
    linux: &'a HashMap<(String, String), Obs>,
}

const ALL_DIMS: [&str; 10] = ["interp", "interp2", "interp-noopt", "interp-t7", "native", "native2", "native-t1", "native-t3", "native-t7", "native-t24"];

/// All the observations of one program. A backend that is not there (no node, no WSL, a build the backend refuses and the pin
/// skips) is left out of the map.
struct Runs {
    obs: BTreeMap<String, Obs>,
    problems: Vec<String>,
    rerun: Box<dyn Fn(&str) -> Option<Obs>>,
}

fn collect(name: &str, src: &str, pin: Option<&Pin>, setup: &Setup) -> Runs {
    let dir = common::scratch(&format!("det-{name}"));
    let file = dir.join(format!("{name}.sq"));
    std::fs::write(&file, src).unwrap();
    let skip = |d: &str| pin.is_some_and(|p| p.skip.iter().any(|s| s == d));
    let want = |d: &str| setup.dims.iter().any(|x| *x == d || (d.starts_with("linux") && *x == "linux"));
    let any_native = setup.dims.iter().any(|d| d.starts_with("native"));
    let any_interp = setup.dims.iter().any(|d| d.starts_with("interp"));
    let mut problems = vec![];
    let std_args: Vec<String> = setup.std.map(|s| vec!["--std".to_string(), s.to_string_lossy().into_owned()]).unwrap_or_default();
    let cwd = common::scratch(&format!("detcwd-{name}"));
    let file_s = file.to_string_lossy().into_owned();
    let mut obs: BTreeMap<String, Obs> = BTreeMap::new();
    let exe_ext = if cfg!(windows) { ".exe" } else { "" };

    if is_test_file(src) {
        let prefix = format!("{}{}", dir.to_string_lossy(), std::path::MAIN_SEPARATOR);
        let sim_run = |extra: &[&str], env: Option<(&str, &str)>, run_dir: &Path, path: &str| -> Obs {
            let mut out = Obs { status: 0, stdout: String::new(), err_line: String::new() };
            for seed in ["7", "8", "123"] {
                let mut c = Command::new(common::siq());
                c.current_dir(run_dir).args(["test", path, "--sim", "--seed", seed, "--show-output"]).args(extra).args(&std_args);
                if let Some((k, v)) = env {
                    c.env(k, v);
                }
                let o = run_cmd(&mut c);
                out.status = out.status.max(o.status);
                out.stdout.push_str(&format!("# seed {seed}\n{}", mask(&o.stdout, &prefix)));
                if out.err_line.is_empty() {
                    out.err_line = o.err_line;
                }
            }
            out
        };
        let dir2 = dir.clone();
        let rel = format!("{name}.sq");
        for (d, extra, env, cwd_run) in [
            ("interp", vec![], None, true),
            ("interp2", vec![], None, true),
            ("interp-noopt", vec!["--no-opt"], None, true),
            ("interp-t7", vec![], Some(("SIQ_THREADS", "7")), true),
            ("interp-cwd", vec![], None, false),
        ] {
            if want(d) || (d == "interp-cwd" && want("interp")) {
                let o = if cwd_run { sim_run(&extra, env, &dir2, &rel) } else { sim_run(&extra, env, &cwd, &file_s) };
                obs.insert(d.to_string(), o);
            }
        }
        return Runs { obs, problems, rerun: Box::new(|_| None) };
    }

    let run_interp = {
        let std_args = std_args.clone();
        let dir = dir.clone();
        let name = name.to_string();
        move |flags: &[&str], threads: Option<&str>| -> Obs {
            let mut c = Command::new(common::siq());
            c.current_dir(&dir).arg("run").arg(format!("{name}.sq")).args(flags).args(&std_args);
            if let Some(t) = threads {
                c.env("SIQ_THREADS", t);
            }
            run_cmd(&mut c)
        }
    };
    if any_interp {
        obs.insert("interp".into(), run_interp(&[], None));
        if want("interp2") {
            obs.insert("interp2".into(), run_interp(&[], None));
        }
        if want("interp-noopt") {
            obs.insert("interp-noopt".into(), run_interp(&["--no-opt"], None));
        }
        if want("interp-t7") {
            obs.insert("interp-t7".into(), run_interp(&[], Some("7")));
        }
    }
    let mut child_exe: Option<PathBuf> = None;
    let mut native_exe: Option<PathBuf> = None;
    let mut wasm_mod: Option<PathBuf> = None;
    if any_native {
        if let Some(child) = pin.and_then(|p| p.child.clone()) {
            let cs = corpus_dir().join(format!("{child}.sq"));
            std::fs::copy(&cs, dir.join(format!("{child}.sq"))).unwrap();
            let exe = dir.join(format!("{child}{exe_ext}"));
            let o = common::siq_in(&dir, &["build", &format!("{child}.sq"), "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{child}: {}{}", o.stdout, o.stderr);
            child_exe = Some(exe);
        }
    }
    if any_native {
        let exe = dir.join(format!("{name}{exe_ext}"));
        let mut args = vec!["build".to_string(), format!("{name}.sq"), "-o".into(), exe.to_string_lossy().into_owned()];
        args.extend(std_args.clone());
        let o = common::siq_in(&dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
        if o.status == 0 {
            native_exe = Some(exe);
        } else {
            problems.push(format!("native build failed: {}{}", o.stdout, o.stderr));
        }
    }
    if want("wasm") && setup.wasm.is_some() && !skip("wasm") {
        let m = dir.join(format!("{name}.wasm"));
        let mut args = vec!["build".to_string(), format!("{name}.sq"), "--target".into(), "wasm".into(), "-o".into(), m.to_string_lossy().into_owned()];
        args.extend(std_args.clone());
        let o = common::siq_in(&dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
        if o.status == 0 {
            wasm_mod = Some(m);
        } else {
            problems.push(format!("wasm build failed (a `skip: wasm` line in the .pin file says so): {}{}", o.stdout, o.stderr));
        }
    }
    let run_native = {
        let cwd = cwd.clone();
        let child = child_exe.clone();
        move |exe: &Path, threads: Option<&str>| -> Obs {
            let mut c = Command::new(exe);
            c.current_dir(&cwd);
            if let Some(ch) = &child {
                c.env("DET_CHILD", ch);
            }
            if let Some(t) = threads {
                c.env("SIQ_THREADS", t);
            }
            run_cmd(&mut c)
        }
    };
    if let Some(exe) = &native_exe {
        obs.insert("native".into(), run_native(exe, None));
        if want("native2") {
            obs.insert("native2".into(), run_native(exe, None));
        }
        for t in ["1", "3", "7", "24"] {
            if want(&format!("native-t{t}")) {
                obs.insert(format!("native-t{t}"), run_native(exe, Some(t)));
            }
        }
    }
    if let (Some(m), Some(rt)) = (&wasm_mod, &setup.wasm) {
        let mut c = Command::new(&rt[0]);
        c.current_dir(&cwd).args(&rt[1..]).arg(m);
        obs.insert("wasm".into(), run_cmd(&mut c));
    }
    for d in LINUX_DIMS {
        if want(d) && !skip("linux") {
            if let Some(o) = setup.linux.get(&(name.to_string(), d.to_string())) {
                obs.insert(d.to_string(), o.clone());
            }
        }
    }
    let rerun: Box<dyn Fn(&str) -> Option<Obs>> = Box::new(move |d: &str| match d {
        "interp" | "interp2" => Some(run_interp(&[], None)),
        "interp-t7" => Some(run_interp(&[], Some("7"))),
        d if d.starts_with("native") => {
            let t = d.strip_prefix("native-t");
            native_exe.as_ref().map(|e| run_native(e, t))
        }
        _ => None,
    });
    Runs { obs, problems, rerun }
}

/// Everything wrong with one program (empty: it passes): the pins and the equality, and the golden file.
fn judge(name: &str, src: &str, pin: Option<&Pin>, golden: Option<&str>, runs: &Runs) -> Vec<String> {
    let mut bad: Vec<String> = vec![];
    let obs = &runs.obs;
    let has = |d: &str| obs.contains_key(d);
    let only_skips = pin.is_some_and(|p| p.differs.is_empty() && p.equal.is_empty() && p.same_err.is_empty() && p.host_limit.is_empty());
    match pin.filter(|_| !only_skips) {
        None => {
            for p in &runs.problems {
                bad.push(format!("{name}: {p}"));
            }
            let Some(reference) = obs.get("interp") else {
                return bad;
            };
            for (d, o) in obs {
                if o != reference {
                    bad.push(format!("{name}: {d} differs from interp: {}", first_difference(reference, o)));
                }
            }
            if let Some(g) = golden {
                if reference.stdout != g {
                    bad.push(format!("{name}: the output is not the golden file's (`SIQ_BLESS=1` after reading the diff): {}", first_difference(&Obs { status: 0, stdout: g.to_string(), err_line: String::new() }, &Obs { status: 0, stdout: reference.stdout.clone(), err_line: String::new() })));
                }
            }
            if reference.status != 0 && !is_test_file(src) {
                bad.push(format!("{name}: a stable program ends with status {} ({})", reference.status, reference.err_line));
            }
        }
        Some(p) => {
            if p.reason.is_empty() {
                bad.push(format!("{name}: the .pin file has no `reason:`"));
            }
            for group in &p.equal {
                let present: Vec<&String> = group.iter().filter(|d| has(d)).collect();
                if let Some(first) = present.first() {
                    for d in &present[1..] {
                        if obs[*d] != obs[*first] {
                            bad.push(format!("{name}: {d} must equal {first}: {}", first_difference(&obs[*first], &obs[*d])));
                        }
                    }
                }
            }
            for group in &p.same_err {
                let present: Vec<&String> = group.iter().filter(|d| has(d)).collect();
                if let Some(first) = present.first() {
                    for d in &present[1..] {
                        if obs[*d].err_line != obs[*first].err_line {
                            bad.push(format!("{name}: first error line of {d} (`{}`) is not {first}'s (`{}`)", obs[*d].err_line, obs[*first].err_line));
                        }
                    }
                }
            }
            // A limit of the host (the engine decides how deep): the two may agree or differ in how far the program got, but not in how
            // it ended (status, first error line), and what the one printed is the start of what the other printed.
            for (a, b) in &p.host_limit {
                if !has(a) || !has(b) {
                    continue;
                }
                let (x, y) = (&obs[a], &obs[b]);
                if x.status != y.status || x.err_line != y.err_line {
                    bad.push(format!("{name}: {a} and {b} must end the same way (a host limit moves how far, not how): {}", first_difference(x, y)));
                } else if !x.stdout.starts_with(&y.stdout) && !y.stdout.starts_with(&x.stdout) {
                    bad.push(format!("{name}: {a} and {b} printed different things before the limit: {}", first_difference(x, y)));
                }
            }
            for (a, b) in &p.differs {
                if !has(a) || !has(b) {
                    continue;
                }
                // A race may agree once: the second program is run again, up to 25 times, before the pinned difference counts as gone.
                let mut differs = obs[a] != obs[b];
                let mut tries = 0;
                while !differs && tries < 25 {
                    tries += 1;
                    if let Some(again) = (runs.rerun)(b) {
                        differs = again != obs[a];
                    } else {
                        break;
                    }
                }
                if !differs {
                    bad.push(format!("{name}: {a} and {b} agree, but the pin says they differ (`{}`): if the difference is gone, remove the line and document the change", p.reason));
                }
            }
        }
    }
    bad
}

/// A program with no pin, or one that only skips a backend, must give the same bytes everywhere and as its golden file.
fn is_stable(pin: &Option<Pin>) -> bool {
    pin.as_ref().is_none_or(|p| p.differs.is_empty() && p.equal.is_empty() && p.same_err.is_empty() && p.host_limit.is_empty())
}

fn setup_for<'a>(dims: &[&'static str], std: Option<&'a Path>, linux: &'a HashMap<(String, String), Obs>) -> Setup<'a> {
    Setup { dims: dims.to_vec(), std, wasm: if dims.contains(&"wasm") { wasm_runtime() } else { None }, linux }
}

fn full_dims() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = ALL_DIMS.to_vec();
    v.push("wasm");
    if std::env::var("SIQ_DET_LINUX").as_deref() == Ok("1") {
        v.push("linux");
    }
    v
}

fn golden_path(name: &str) -> PathBuf {
    corpus_dir().join(format!("{name}.out"))
}

#[test]
fn every_program_gives_the_same_bytes_on_every_backend_and_the_pinned_ones_differ() {
    let progs = programs();
    assert!(progs.len() >= 14, "the corpus is gone: {} programs", progs.len());
    let linux = linux_runs(&progs, None);
    let setup = setup_for(&full_dims(), None, &linux);
    let bless = std::env::var("SIQ_BLESS").as_deref() == Ok("1");
    let results = common::parallel(&progs, |(name, src, pin)| {
        let runs = collect(name, src, pin.as_ref(), &setup);
        let golden = std::fs::read_to_string(golden_path(name)).ok();
        if is_stable(pin) && bless {
            if let Some(o) = runs.obs.get("interp") {
                std::fs::write(golden_path(name), &o.stdout).unwrap();
            }
            return (name.clone(), vec![], runs.obs.keys().cloned().collect::<Vec<_>>(), !is_stable(pin));
        }
        let mut bad = judge(name, src, pin.as_ref(), golden.as_deref(), &runs);
        if is_stable(pin) && golden.is_none() {
            bad.push(format!("{name}: no golden file {name}.out (SIQ_BLESS=1 writes it)"));
        }
        (name.clone(), bad, runs.obs.keys().cloned().collect::<Vec<_>>(), !is_stable(pin))
    });
    let mut failures = vec![];
    for (name, bad, dims, pinned) in &results {
        println!("{:<18} {:<8} {}", name, if bad.is_empty() { if *pinned { "pinned" } else { "stable" } } else { "FAILS" }, dims.join(" "));
        failures.extend(bad.iter().cloned());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_pin_names_its_reason() {
    for (name, _, pin) in programs() {
        if let Some(p) = pin {
            assert!(!p.reason.is_empty(), "{name}.pin has no reason");
            assert!(!p.differs.is_empty() || !p.equal.is_empty() || !p.skip.is_empty() || !p.host_limit.is_empty(), "{name}.pin pins nothing");
        }
    }
}

/// 'No library libm': the elementary functions are Siqod code over `+ - * /`, comparisons and integer operations. `math.sq` has no `extern`
/// block and no foreign import, and the one primitive it declares is `sqrt` (IEEE 754 square root, correctly rounded by the hardware
/// instruction on every target, and by a loop in the interpreter).
fn host_calls_in(src: &str) -> Vec<String> {
    let mut found = vec![];
    let lines: Vec<&str> = src.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        for bad in ["extern", "@import", "use std.ffi", "unsafe{", "unsafe {"] {
            if code.contains(bad) {
                found.push(format!("line {}: `{bad}`", i + 1));
            }
        }
        if code.trim() == "@intrinsic" && !lines.get(i + 1).is_some_and(|n| n.starts_with("pub fn sqrt(")) {
            found.push(format!("line {}: an `@intrinsic` that is not `sqrt`", i + 1));
        }
    }
    found
}

#[test]
fn math_sq_calls_no_library_and_no_host() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/math.sq")).unwrap();
    assert!(host_calls_in(&src).is_empty(), "std/math.sq reaches outside Siqod: {:?}", host_calls_in(&src));
    let mutant = format!("{src}\nextern\"c\"{{\nfn sin(x:Float)->Float\n}}\n");
    assert!(!host_calls_in(&mutant).is_empty(), "the check does not see an extern block");
    let mutant = format!("{src}
@intrinsic
pub fn sin(x:Float)->Float
");
    assert!(!host_calls_in(&mutant).is_empty(), "the check does not see a second intrinsic");
}

fn std_copy(tag: &str) -> PathBuf {
    let to = common::scratch(tag);
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let (f, t) = (e.path(), to.join(e.file_name()));
            if f.is_dir() {
                copy(&f, &t);
            } else {
                std::fs::copy(&f, &t).unwrap();
            }
        }
    }
    copy(&common::root().join("compiler/std"), &to);
    to
}

fn patch(path: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "the mutant's anchor is gone from {}: {from}", path.display());
    std::fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// The corpus program `name` judged against its golden file with a library or a source of its own: what the run says is wrong.
fn mutant_run(name: &str, src: &str, std: Option<&Path>, dims: &[&'static str]) -> Vec<String> {
    let linux = HashMap::new();
    let setup = setup_for(dims, std, &linux);
    let pin = std::fs::read_to_string(corpus_dir().join(format!("{name}.pin"))).ok().map(|t| parse_pin(&t));
    let runs = collect(name, src, pin.as_ref(), &setup);
    let golden = std::fs::read_to_string(golden_path(name)).ok();
    judge(name, src, pin.as_ref(), golden.as_deref(), &runs)
}

fn corpus_src(name: &str) -> String {
    std::fs::read_to_string(corpus_dir().join(format!("{name}.sq"))).unwrap()
}

#[test]
fn mutant_par_reduce_cut_by_the_thread_count_fails_the_corpus() {
    let std = std_copy("det-mut-par");
    patch(&std.join("task.sq"), "let size=task.par_chunk(n)", "let size=(n+task.sys_threads()-1)/task.sys_threads()");
    let bad = mutant_run("float_sum", &corpus_src("float_sum"), Some(&std), &["interp", "native", "native-t3", "native-t7"]);
    assert!(!bad.is_empty(), "a par_reduce that cuts by the thread count passed the corpus");
    let bad = mutant_run("par_helpers", &corpus_src("par_helpers"), Some(&std), &["interp", "native", "native-t3", "native-t7"]);
    assert!(!bad.is_empty(), "a par_reduce that cuts by the thread count passed the corpus (par_helpers)");
}

#[test]
fn mutant_map_in_insertion_order_fails_the_corpus() {
    let std = std_copy("det-mut-map");
    patch(&std.join("core.sq"), "out.push(self.keys[order[i]])\n}\nout\n}", "out.push(self.keys[i])\n}\nout\n}");
    patch(&std.join("core.sq"), "out.push(self.values[order[i]])", "out.push(self.values[i])");
    patch(&std.join("core.sq"), "let at=order[i]", "let at=i");
    let bad = mutant_run("map_order", &corpus_src("map_order"), Some(&std), &["interp"]);
    assert!(!bad.is_empty(), "a Map that iterates in insertion order passed the corpus");
}

#[test]
fn mutant_that_prints_a_pointer_fails_the_corpus() {
    // The program of ptr_addr.sq without its pin: a stable program that prints a pointer.
    let bad = mutant_run("ptr_mutant", &corpus_src("ptr_addr"), None, &["interp", "native"]);
    assert!(!bad.is_empty(), "a program that prints an address passed the corpus");
}
