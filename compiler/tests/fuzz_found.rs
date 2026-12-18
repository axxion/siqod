//! The bugs the differential fuzzer found (`compiler/tests/fuzz/`, `docs/fuzzing.md`), each reduced to a small program in
//! `compiler/tests/fuzzfound/NAME.sq`. `NAME.out` is what it prints and `NAME.trap` (when there is one) the message of the trap that
//! ends it (then the status is 101, else 0); both were checked against the documentation or independent arithmetic, not only
//! recorded. Every program must give exactly that on the interpreter (optimized and not, and the always-copy one), as native code (optimized and not)
//! and on wasm where a runtime is installed (a program the module cannot hold is refused with `E0218` and skipped there).

mod common;

use common::{Out, run_limited, siq_in, trap_message};
use std::path::{Path, PathBuf};
use std::process::Command;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzzfound")
}

fn cases() -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir()) else { return vec![] };
    let mut v: Vec<PathBuf> = rd.map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
    v.sort();
    v
}

fn node() -> bool {
    Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success())
}

fn check(name: &str, backend: &str, o: &Out, out: &str, trap: &Option<String>) -> Option<String> {
    let want_status = if trap.is_some() { 101 } else { 0 };
    let got_trap = if o.status == 0 { String::new() } else { trap_message(&o.stderr) };
    let stdout = o.stdout.replace("\r\n", "\n");
    if stdout != out || o.status != want_status || got_trap != trap.clone().unwrap_or_default() {
        return Some(format!("{name} on {backend}: status {} (want {want_status}), trap {got_trap:?} (want {:?}), output:\n{stdout}\nwant:\n{out}", o.status, trap.clone().unwrap_or_default()));
    }
    None
}

#[test]
fn every_reduced_bug_stays_fixed_on_every_backend() {
    let mut problems = vec![];
    let work = common::scratch("fuzzfound");
    let wasm = node();
    for case in cases() {
        let name = case.file_stem().unwrap().to_string_lossy().to_string();
        let out = std::fs::read_to_string(case.with_extension("out")).unwrap().replace("\r\n", "\n");
        let trap = std::fs::read_to_string(case.with_extension("trap")).ok().map(|t| t.trim().to_string());
        let src = work.join(format!("{name}.sq"));
        std::fs::copy(&case, &src).unwrap();
        let mut results: Vec<(&str, Out)> = vec![];
        results.push(("interpreter", siq_in(&work, &["run", &format!("{name}.sq")])));
        results.push(("interpreter --no-opt", siq_in(&work, &["run", &format!("{name}.sq"), "--no-opt"])));
        // the always-copy oracle (9.22): nothing updated in place, so a reduced bug about sharing shows here too
        results.push(("interpreter --always-copy", siq_in(&work, &["run", &format!("{name}.sq"), "--always-copy"])));
        results.push(("interpreter --always-copy --no-opt", siq_in(&work, &["run", &format!("{name}.sq"), "--always-copy", "--no-opt"])));
        for (backend, flags) in [("native", vec![]), ("native --no-opt", vec!["--no-opt"])] {
            let exe = work.join(format!("{name}{}.exe", if flags.is_empty() { "" } else { "-noopt" }));
            let mut args = vec!["build".to_string(), format!("{name}.sq"), "-o".into(), exe.to_string_lossy().into_owned()];
            args.extend(flags.iter().map(|s| s.to_string()));
            let argv: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let b = siq_in(&work, &argv);
            if b.status != 0 {
                problems.push(format!("{name} on {backend}: build failed:\n{}{}", b.stdout, b.stderr));
                continue;
            }
            results.push((backend, run_limited(Command::new(&exe), 120)));
        }
        if wasm {
            let module = work.join(format!("{name}.wasm"));
            let b = siq_in(&work, &["build", &format!("{name}.sq"), "--target", "wasm", "-o", &module.to_string_lossy()]);
            if b.status == 0 {
                let mut cmd = Command::new("node");
                cmd.arg("--no-warnings").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs")).arg(&module);
                results.push(("wasm", run_limited(cmd, 120)));
            } else if !b.stderr.contains("E0218") {
                problems.push(format!("{name} on wasm: build failed:\n{}{}", b.stdout, b.stderr));
            }
        }
        for (backend, o) in &results {
            if let Some(p) = check(&name, backend, o, &out, &trap) {
                problems.push(p);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
