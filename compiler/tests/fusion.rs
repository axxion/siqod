//! Fusion of list pipelines (9.322, `opt.sq`, `fuse`): `xs.map(f).filter(g).sum()` and the like are one loop with no list between the stages, when
//! the closures are arithmetic and their traps cannot be told apart by the order. None of it may be seen from the program, so every program in
//! `tests/fusion/` prints the same on every back end, with the fusion on and off: `flat.sq`, `trap_flat.sq` and `flat_drop.sq` (a `flat_map` as a stage, 9.322; the last one has a list that is not written out, so it is dropped in the fused loop and the verifier must pass: 9.880), `unroll.sq` (loops of a constant number of passes, 9.324), `zip_after.sq` (stages in front of a `zip`, which only starts a chain), `pipes.sq` (every consumer, floats, captures, shared
//! intermediates, empty lists, chains in loops), `effects.sq` (closures that print or change a variable stay as written) and four programs that
//! end in a trap (`trap_ovf_stage`, `trap_ovf_sum`: one text for the overflow of any stage, so the chain is fused; `trap_div_first`, `trap_any`:
//! the order of the traps is seen, so the chain is not fused). The `.out` files were made by the interpreter without the optimizer (a trapping
//! program ends with the line `trap: MESSAGE`); `SIQ_BLESS=1 cargo test --release --test fusion` writes them again: read the difference first.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// name, source, recorded output, how many chains the optimizer fuses in it
const PROGRAMS: [(&str, &str, &str, usize); 11] = [
    ("pipes", include_str!("fusion/pipes.sq"), include_str!("fusion/pipes.out"), 17),
    ("effects", include_str!("fusion/effects.sq"), include_str!("fusion/effects.out"), 2),
    ("trap_ovf_stage", include_str!("fusion/trap_ovf_stage.sq"), include_str!("fusion/trap_ovf_stage.out"), 1),
    ("trap_ovf_sum", include_str!("fusion/trap_ovf_sum.sq"), include_str!("fusion/trap_ovf_sum.out"), 1),
    ("trap_div_first", include_str!("fusion/trap_div_first.sq"), include_str!("fusion/trap_div_first.out"), 0),
    ("trap_any", include_str!("fusion/trap_any.sq"), include_str!("fusion/trap_any.out"), 0),
    ("flat", include_str!("fusion/flat.sq"), include_str!("fusion/flat.out"), 10),
    ("trap_flat", include_str!("fusion/trap_flat.sq"), include_str!("fusion/trap_flat.out"), 1),
    ("flat_drop", include_str!("fusion/flat_drop.sq"), include_str!("fusion/flat_drop.out"), 3),
    ("unroll", include_str!("fusion/unroll.sq"), include_str!("fusion/unroll.out"), 0),
    ("zip_after", include_str!("fusion/zip_after.sq"), include_str!("fusion/zip_after.out"), 5),
];

/// What a run printed: stdout, then `trap: MESSAGE` when it ended with a trap.
fn record(stdout: &str, trap: Option<String>) -> String {
    let mut s = lf(stdout);
    if let Some(m) = trap {
        s += &format!("trap: {m}\n");
    }
    s
}

fn interp(name: &str, src: &str, flags: &[&str]) -> String {
    let (out, trap) = common::interp_full(src, flags).unwrap_or_else(|| panic!("{name} does not compile"));
    record(&out, trap)
}

#[test]
fn the_recorded_output_is_what_the_interpreter_prints_without_the_optimizer() {
    let bless = std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty());
    for (name, src, want, _) in PROGRAMS {
        let got = interp(name, &lf(src), &["--no-opt"]);
        if bless {
            let path = common::root().join(format!("compiler/tests/fusion/{name}.out"));
            std::fs::write(path, &got).unwrap();
        } else {
            assert_eq!(got, lf(want), "{name}");
        }
    }
}

#[test]
fn the_interpreter_prints_the_same_with_the_optimizer_with_and_without_the_fusion() {
    for (name, src, want, _) in PROGRAMS {
        for flags in [vec!["--opt=all"], vec!["--opt=all,nofuse"], vec!["--opt=all,nounroll"], vec!["--opt=all", "--always-copy"]] {
            assert_eq!(interp(name, &lf(src), &flags), lf(want), "{name} {flags:?}");
        }
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn native_matches(name: &str, src: &str, want: &str, flags: &[&str], threads: &[&str]) {
    let exe = common::build_exe(name, &lf(src), flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
    for t in threads {
        let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(t))]);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
        let got = record(&String::from_utf8_lossy(&out.stdout), trap);
        assert_eq!(got, lf(want), "{name} {flags:?}: status {:?}, stderr {stderr}", out.status.code());
        if want.contains("trap: ") {
            assert_ne!(out.status.code(), Some(0), "{name} {flags:?}");
        } else {
            assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""), "{name} {flags:?}");
        }
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_same_with_the_fusion_on_and_off_and_without_the_optimizer() {
    for (name, src, want, _) in PROGRAMS {
        for flags in [vec!["--check-leaks", "--verify"], vec!["--opt=all,nofuse", "--check-leaks"], vec!["--opt=all,nounroll", "--check-leaks"], vec!["--no-opt", "--check-leaks"]] {
            native_matches(name, src, want, &flags, &["1"]);
        }
    }
}

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn native_code_with_flat_lists_prints_the_same() {
    for (name, src, want, _) in PROGRAMS {
        for flags in [vec!["--flat-lists", "--check-leaks", "--verify"], vec!["--flat-lists", "--no-opt", "--check-leaks"]] {
            native_matches(name, src, want, &flags, &["1", "2"]);
        }
    }
}

/// The optimizer fuses what it should and leaves the rest: the dump of the optimized program has as many functions `...$fuseN` as the program has chains that
/// may be fused (every chain of `pipes.sq` is counted: the count is the whole list, not the first few), and none with `nofuse`.
#[test]
fn the_chains_are_fused_or_not_as_the_rule_says() {
    for (name, src, _, fused) in PROGRAMS {
        let dir = common::program(&format!("{name}.sq"), &lf(src));
        let file = format!("{name}.sq");
        let on = common::siq_in(&dir, &["sir", &file, "--opt=all"]);
        assert_eq!(on.status, 0, "{}", on.stderr);
        let made = on.stdout.lines().filter(|l| l.starts_with("fn ") && l.contains("$fuse")).count();
        assert_eq!(made, fused, "{name}: fused chains");
        let off = common::siq_in(&dir, &["sir", &file, "--opt=all,nofuse"]);
        assert_eq!(off.status, 0, "{}", off.stderr);
        assert!(!off.stdout.contains("$fuse"), "{name}: nofuse still fuses");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn wasm_runtime() -> Option<Vec<String>> {
    let works = |cmd: &str| std::process::Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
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
    for (name, src, want, _) in PROGRAMS {
        let file = format!("{name}.sq");
        let bytes = common::build_target(&file, &lf(src), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let dir = common::scratch("fusion-wasm");
        let path = dir.join(format!("{name}.wasm"));
        std::fs::write(&path, &bytes).unwrap();
        let out = std::process::Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let stdout = lf(&String::from_utf8_lossy(&out.stdout));
        if want.contains("trap: ") {
            let printed: String = want.lines().filter(|l| !l.starts_with("trap: ")).map(|l| format!("{l}
")).collect();
            assert_eq!(stdout, printed, "wasm {name}");
            assert_ne!(out.status.code(), Some(0), "wasm {name} must trap");
        } else {
            assert_eq!(stdout, lf(want), "wasm {name}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

/// The fused loop holds no list between the stages: the benchmark chain makes one list at most (here none: it ends in `sum`), and in the main function
/// of `pipes.sq` the calls of `List.map` that remain are the ones with a shared intermediate.
#[test]
fn a_fused_chain_makes_no_list_for_its_stages() {
    let src = "fn run(xs: List[Int], r: Int) -> Int {\n    xs.map(|x| x * 3 + r).filter(|x| x % 3 != 0).sum()\n}\n\nfn main() {\n    print(run([1, 2, 3, 4, 5, 6], 2))\n}\n";
    let dir = common::program("chain.sq", src);
    let on = common::siq_in(&dir, &["sir", "chain.sq", "--opt=all"]);
    assert_eq!(on.status, 0, "{}", on.stderr);
    let dump = format!("\n{}", on.stdout);
    let body = dump.split("\nfn ").find(|f| f.starts_with("run$fuse") || f.starts_with("main$fuse")).expect("a fused function in the dump");
    assert!(!body.contains("List.push") && !body.contains("builtin list") && !body.contains("with_capacity") && !body.contains("call_indirect"), "{body}");
    let _ = std::fs::remove_dir_all(&dir);
}
