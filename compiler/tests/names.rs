//! A struct with more than one name, changed in place through a `mut` place (`selfhost/src/rc.sq`, `take_fields`): the field is taken out of the struct, changed and put
//! back, and whether the struct had other references is asked once, at the take. Each file of `names/` is one way in which that answer was, or could be, wrong by the time
//! of the store: the other name goes in between, a copy is made in between, the struct is read in between, the change waits, traps or runs beside another thread.
//! They run natively with `--check-leaks`, and `fuzz/names.py` makes more of them.

mod common;

use std::path::Path;
use std::process::Command;

const PROGRAMS: &[&str] = &[
    "cancelled_in_the_change",
    "held_name_goes",
    "kept_before_the_store",
    "kept_by_a_closure",
    "kept_by_an_argument",
    "last_name_goes",
    "nested_places",
    "owned_name_goes",
    "read_before_the_store",
    "sent_by_an_argument",
    "thread_lets_go",
    "trap_in_the_change",
    "waits_in_the_change",
];

/// Its traps are contained natively by a switch that x86-64 Windows and Linux have.
const TRAPS: &str = "trap_in_the_change";

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn read(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/names").join(name);
    lf(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

#[test]
fn every_program_is_listed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/names");
    let mut found: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter_map(|n| n.strip_suffix(".sq").map(str::to_string)).collect();
    found.sort();
    assert_eq!(found, PROGRAMS);
}

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    common::parallel(PROGRAMS, |name| {
        for flags in [&["--no-opt"][..], &["--opt=all"], &["--always-copy"]] {
            let dir = common::program("t.sq", &read(&format!("{name}.sq")));
            let o = common::siq_in(&dir, &[&["run", "t.sq"], flags].concat());
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((lf(&o.stdout), o.status), (read(&format!("{name}.out")), 0), "{name} {flags:?}\n{}", o.stderr);
        }
    });
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn native_code_prints_the_same_and_releases_everything() {
    let mut runs: Vec<(&str, Vec<&str>)> = vec![];
    for name in PROGRAMS {
        if *name == TRAPS && !cfg!(target_arch = "x86_64") {
            continue;
        }
        for flags in [&["--verify", "--verify-regs"][..], &["--no-opt"], &["--flat-lists", "--verify"], &["--flat-lists", "--no-opt"]] {
            let mut all = [&["--check-leaks"], flags].concat();
            if *name == TRAPS {
                all.push("--contain-traps");
            }
            runs.push((*name, all));
        }
    }
    common::parallel(&runs, |(name, flags)| {
        let exe = common::build_exe("t", &read(&format!("{name}.sq")), flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
        for threads in ["1", "4"] {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads).stdin(std::process::Stdio::null());
            let o = common::run_limited(c, 180);
            assert_eq!((lf(&o.stdout), o.status), (read(&format!("{name}.out")), 0), "{name} {flags:?}, {threads} threads\n{}", o.stderr);
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    });
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn wasm_prints_the_same() {
    let Some(cmd) = wasm_runtime() else {
        eprintln!("skipped: no wasmtime and no node");
        return;
    };
    let names: Vec<&str> = PROGRAMS.iter().copied().filter(|n| *n != TRAPS).collect();
    common::parallel(&names, |name| {
        for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"]] {
            let bytes = common::build_target_with("t.sq", &read(&format!("{name}.sq")), "wasm", flags).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let dir = common::scratch("names-wasm");
            let path = dir.join("t.wasm");
            std::fs::write(&path, &bytes).unwrap();
            let o = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((common::text(&o.stdout), o.status.success()), (read(&format!("{name}.out")), true), "{name} {flags:?}: {}", common::text(&o.stderr));
        }
    });
}

/// The seeds 1 to 60 of `fuzz/names.py`, whose expected lines the generator works out itself (it found the compiler before the fix wrong at 7 of the first 40).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn generated_programs_print_what_they_should_and_release_everything() {
    let Some(py) = ["python3", "python", "py"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success())) else {
        eprintln!("skipped: no python");
        return;
    };
    let work = common::scratch("namesfuzz");
    let o = Command::new(py)
        .env("PYTHONUTF8", "1")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz"))
        .args(["names.py", "--flat", "--interp", "--seeds", "1", "60", "--siq"])
        .arg(common::siq())
        .arg("--work")
        .arg(&work)
        .output()
        .unwrap();
    let out = common::text(&o.stdout) + &common::text(&o.stderr);
    assert!(o.status.success() && out.contains("60 programs, 0 findings"), "{out}\n(the programs are in {})", work.display());
    let _ = std::fs::remove_dir_all(&work);
}
