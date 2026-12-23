//! Higher-order library functions given a closure that is made at the call site (9.93, with 7.9d2): the call of a closure that was just made
//! is a direct call, and a function that is not inlined and calls its closure parameter gets a copy for the closure (`opt.sq`, `specialize`).
//! None of it may be seen from the program, so every program in `tests/hof/` prints the same on every back end and under every oracle:
//! `known.sq` (captures of every kind, named functions, a closure that changes what it captures, wrappers inlined twice, a closure given on
//! through two layers, two closure parameters, closures that escape into a struct, a list and the result, recursion, nested combinators,
//! structs and strings, `sort_by` on both paths, `sort_cmp`, floats, packed captures, a closure too big to copy, `Opt` helpers, a trap in the middle
//! of `map`), `owners.sq` (`mut` and `own` parameters of the closure, `Map.edit`, `Shared`, `par_map`, tasks, a trap in a sort key) and
//! `noalloc.sq` (a `!noalloc` function that gives a closure to a library function: the exact check accepts it since the call is direct).
//! The `.out` files were made by the interpreter (a trapping program ends with the line `trap: MESSAGE`).

mod common;

use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// name, source, recorded output
const PROGRAMS: [(&str, &str, &str); 3] = [
    ("known", include_str!("hof/known.sq"), include_str!("hof/known.out")),
    ("owners", include_str!("hof/owners.sq"), include_str!("hof/owners.out")),
    ("noalloc", include_str!("hof/noalloc.sq"), include_str!("hof/noalloc.out")),
];

/// What a run printed: stdout, then `trap: MESSAGE` when it ended with a trap.
fn record(stdout: &str, trap: Option<String>) -> String {
    let mut s = lf(stdout);
    if let Some(m) = trap {
        s += &format!("trap: {m}\n");
    }
    s
}

fn stdout_of(recorded: &str) -> String {
    recorded.lines().filter(|l| !l.starts_with("trap: ")).map(|l| format!("{l}\n")).collect()
}

fn interp(name: &str, src: &str, flags: &[&str]) -> String {
    let (out, trap) = common::interp_full(src, flags).unwrap_or_else(|| panic!("{name} does not compile"));
    record(&out, trap)
}

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for (name, src, want) in PROGRAMS {
        assert_eq!(interp(name, &lf(src), &[]), lf(want), "{name}");
    }
}

#[test]
fn the_interpreter_prints_the_same_without_the_optimizer_and_with_every_update_a_copy() {
    for (name, src, want) in PROGRAMS {
        for flags in [vec!["--no-opt"], vec!["--always-copy"], vec!["--always-copy", "--no-opt"]] {
            assert_eq!(interp(name, &lf(src), &flags), lf(want), "{name} {flags:?}");
        }
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_same_with_and_without_the_optimizer() {
    for (name, src, want) in PROGRAMS {
        for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &lf(src), &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            let out = common::run_exe(&exe, &[]);
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
            let got = record(&String::from_utf8_lossy(&out.stdout), trap);
            assert_eq!(got, lf(want), "{name} {flags:?}: status {:?}, stderr {stderr}", out.status.code());
            if want.contains("trap: ") {
                assert_ne!(out.status.code(), Some(0), "{name} {flags:?}");
            } else {
                assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""), "{name} {flags:?}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// The same programs with `--flat-lists` (9.20 S1b, internal: x86-64 only): a `List` of a struct of scalars keeps its rows in the list. Every
/// program must print what the interpreter printed, with and without the optimizer, with the leak check, and the tasks on 1, 2 and 8 threads.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn native_code_with_flat_lists_prints_the_same() {
    for (name, src, want) in PROGRAMS {
        for flags in [vec!["--flat-lists", "--check-leaks", "--verify"], vec!["--flat-lists", "--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &lf(src), &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            for threads in ["1", "2", "8"] {
                let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
                let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
                let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
                let got = record(&String::from_utf8_lossy(&out.stdout), trap);
                assert_eq!(got, lf(want), "{name} {flags:?} on {threads} threads: status {:?}, stderr {stderr}", out.status.code());
                if want.contains("trap: ") {
                    assert_ne!(out.status.code(), Some(0), "{name} {flags:?}");
                } else {
                    assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""), "{name} {flags:?}");
                }
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// What the optimizer makes of the calls: in `main` of a program that gives closures to `filter`, `map`, `fold` and `any`, no closure is built and
/// none is called (the closures are in the copies of the library functions, and are inlined there), whatever the closure captures.
#[test]
fn the_calls_of_main_build_no_closure() {
    let src = lf(include_str!("hof/direct.sq"));
    let dir = common::program("direct.sq", &src);
    let out = common::siq_in(&dir, &["sir", "direct.sq", "--opt=all,nofuse"]);
    assert_eq!(out.status, 0, "{}", out.stderr);
    let dump = format!("\n{}", out.stdout);
    let main = dump.split("\nfn ").find(|f| f.starts_with("main ")).expect("main in the dump").to_string();
    assert!(!main.contains("closure ") && !main.contains("call_indirect"), "main still builds or calls a closure:\n{main}");
    assert!(main.contains("call List.filter") && main.contains("call List.map") && main.contains("call List.fold") && main.contains("call List.any"), "{main}");
    let _ = std::fs::remove_dir_all(&dir);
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
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn wasm_prints_the_same() {
    let Some(cmd) = wasm_runtime() else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
        return;
    };
    for (name, src, want) in PROGRAMS {
        let file = format!("{name}.sq");
        let bytes = common::build_target(&file, &lf(src), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let dir = common::scratch("hof-wasm");
        let path = dir.join(format!("{name}.wasm"));
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let stdout = lf(&String::from_utf8_lossy(&out.stdout));
        if want.contains("trap: ") {
            assert_eq!(stdout, stdout_of(want), "wasm {name}");
            assert_ne!(out.status.code(), Some(0), "wasm {name} must trap");
        } else {
            assert_eq!(stdout, lf(want), "wasm {name}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

#[test]
fn arm64_and_riscv64_print_the_same_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        for (name, src, want) in PROGRAMS {
            let file = format!("{name}.sq");
            let dir = common::program(&file, &lf(src));
            let exe = dir.join("run");
            let o = common::siq_in(&dir, &["build", &file, "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
            assert_eq!(o.status, 0, "{name} {target}: {}", o.stderr);
            let ran = common::output_within(Command::new(&qemu).arg(&exe).env("SIQ_THREADS", "1")).unwrap();
            let stderr = String::from_utf8_lossy(&ran.stderr).into_owned();
            let stdout = lf(&common::text(&ran.stdout));
            if want.contains("trap: ") {
                assert_eq!(stdout, stdout_of(want), "{name} on {target}");
                assert_ne!(ran.status.code(), Some(0), "{name} on {target} must trap");
            } else {
                assert_eq!((ran.status.code(), stderr.as_str()), (Some(0), ""), "{name} on {target}");
                assert_eq!(stdout, lf(want), "{name} on {target} under {qemu}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
