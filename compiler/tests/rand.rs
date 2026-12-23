//! `std.rand`: the package `tests/rand` prints what the system source and `with rand = rand.seeded(n)` give (`src/main.sq`, `expected.txt`: the same lines on the interpreter, natively and on
//! wasm; `tools/golden_rand.py` checks the seeded bytes against SplitMix64 written in Python), `src/props.sq` holds the tests of the ranges, the uniformity, the shuffle and the replacement,
//! `src/sim_rand.sq` shows that `siq test --sim` draws the system bytes from its seed, and a pure package that holds `rand` and no `net` builds.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/rand"), &dir);
    dir
}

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

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/rand/expected.txt")).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_lines_are_the_same_on_the_interpreter() {
    let dir = package("rand-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, common::without_warning(&o.stderr, "W0015").as_str()), (0, ""));
    assert!(o.stderr.contains("warning[W0015]"), "{}", o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_seeded_bytes_are_splitmix64() {
    let script = common::root().join("compiler/tests/rand/tools/golden_rand.py");
    for cmd in ["python3", "python"] {
        let Ok(ran) = Command::new(cmd).arg(&script).output() else { continue };
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    eprintln!("skipped: no Python");
}

#[test]
fn the_tests_of_the_ranges_and_the_replacement_pass_with_a_system_source_and_in_the_simulation() {
    let dir = package("rand-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--sim", "--sim-runs", "3"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the failing test says: `sim bytes ...`.
fn report(dir: &Path, seed: &str) -> String {
    let o = common::siq_in(dir, &["test", "src/sim_rand.sq", "--sim", "--seed", seed]);
    let text = format!("{}{}", o.stdout, o.stderr);
    let at = text.find("sim bytes ").unwrap_or_else(|| panic!("no report: {text}"));
    text[at..].lines().next().unwrap().to_string()
}

#[test]
fn the_simulation_draws_the_system_bytes_from_its_seed() {
    let dir = package("rand-sim");
    let a = report(&dir, "7");
    assert_eq!(a, report(&dir, "7"));
    let b = report(&dir, "8");
    assert_ne!(a, b);
    // the seeded block does not depend on the simulation seed
    assert_eq!(a.rsplit("seeded ").next(), b.rsplit("seeded ").next());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A public function that draws random bytes says so in its signature; a package that holds `rand` and not `net` builds and runs.
#[test]
fn rand_is_its_own_effect() {
    let dir = common::scratch("rand-effect");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"effect\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"rand\", \"stdio\"]\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), "use std.rand\npub fn token()->Str{\nrand.token(16)\n}\nfn main(){\nprint(token())\n}\n").unwrap();
    let o = common::siq_in(&dir, &["check"]);
    assert!(o.stdout.contains("E0440") || o.stderr.contains("E0440"), "{}{}", o.stdout, o.stderr);
    std::fs::write(dir.join("src/main.sq"), "use std.rand\npub fn token()->Str !rand{\nrand.token(16)\n}\nfn main() !rand !stdio{\nprint(token().len())\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run"]);
    assert_eq!((o.status, o.stderr.as_str(), o.stdout.trim()), (0, "", "22"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lines_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("rand-native");
    let exe = dir.join(if cfg!(windows) { "rand_check.exe" } else { "rand_check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), expected(), "{threads} threads");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

/// `random_get` of WASI gives the bytes of the system source on wasm.
#[test]
fn the_lines_are_the_same_on_wasm() {
    let dir = package("rand-wasm");
    let module = dir.join("rand.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), expected());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
