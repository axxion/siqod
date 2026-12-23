//! Integer type parameters (8.7, 8.1b, `docs/design.md` 3.5a, `siq topic constgen`). The package `tests/constgen` holds two prototypes
//! written with `const N: Int` parameters: `Bits[W]` (a subset of `std.fixint` whose width relations are checked by the compiler)
//! and `Qty[B, S, U]` (a dimension and a unit in the type). Its output (`expected.txt`) is the same on the interpreter, natively, on
//! `wasm` and (where qemu is installed) on `linux-arm64` and `linux-riscv64`. What must not compile is in `tests/diag/constgen_*.sq`
//! and `tests/comptime_err/constgen_instances.sq` (recorded by `tests/expect.rs`).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/constgen"), &dir);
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
    std::fs::read_to_string(common::root().join("compiler/tests/constgen/expected.txt")).unwrap().replace("\r\n", "\n")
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

#[test]
fn the_prototypes_print_their_lines_on_the_interpreter() {
    let dir = package("constgen-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(o.stdout.replace("\r\n", "\n"), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_prototypes_print_the_same_lines_natively() {
    let dir = package("constgen-native");
    let exe = dir.join(if cfg!(windows) { "check.exe" } else { "check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_prototypes_print_the_same_lines_on_wasm() {
    let dir = package("constgen-wasm");
    let module = dir.join("check.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout), expected());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<Vec<String>> {
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) && names[0].contains("aarch64") {
        return Some(vec![]);
    }
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| vec![n.to_string()])
}

#[test]
fn the_prototypes_print_the_same_lines_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(runner) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = package("constgen-qemu");
        let exe = dir.join(format!("check-{target}"));
        let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let mut c = match runner.split_first() {
            Some((q, rest)) => {
                let mut c = Command::new(q);
                c.args(rest).arg(&exe);
                c
            }
            None => Command::new(&exe),
        };
        let ran = common::output_within(&mut c).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{target}");
        assert_eq!(common::text(&ran.stdout), expected(), "{target}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

const BOX: &str = "struct Box[const N: Int] { v: Int }\nimpl[const N: Int] Box[N] {\n    fn of(x: Int) -> Box[N] { Box { v: x } }\n    fn size(self) -> Int { N }\n    fn grow[const M: Int](self) -> Box[N + M] { Box { v: self.v } }\n    fn pick[const K: Int](self) -> Int where K >= 1, K <= N { self.v + K }\n}\n";

/// A literal argument, an inferred one, the value `N`, a sum in the result and a bound that holds.
#[test]
fn an_integer_parameter_is_an_argument_a_value_and_a_sum() {
    let main = "fn main() {
    let a: Box[3] = Box.of(1)
    let b = a.grow[4]()
    let c: Box[7] = b
    print(\"{a.size()} {b.size()} {c.size()} {b.pick[7]()}\")
}
";
    assert_eq!(common::interp(&[BOX, main].concat()).unwrap().trim(), "3 7 7 8");
}

/// An index that has the look of an integer argument stays an index when the method is not generic over integers.
#[test]
fn an_index_with_a_number_stays_an_index() {
    let src = "struct Table { fns: List[|Int| -> Int] }
fn main() {
    let t = Table { fns: [|x| x + 1, |x| x * 2] }
    print(\"{t.fns[1](20)}\")
}
";
    assert_eq!(common::interp(src).unwrap().trim(), "40");
}

/// `where` is a name where it is not a bound.
#[test]
fn where_is_still_a_name() {
    let src = "fn main() {
    let where = 3
    print(\"{where + 1}\")
}
";
    assert_eq!(common::interp(src).unwrap().trim(), "4");
}

/// A bound that does not hold, the integer arguments of two types that differ, and an argument nothing determines.
#[test]
fn what_is_wrong_is_found_by_the_checker() {
    let wrong_bound = [BOX, "fn main() {
    let a: Box[3] = Box.of(1)
    print(\"{a.pick[4]()}\")
}
"].concat();
    let (ok, diags) = common::check(&wrong_bound);
    assert!(!ok && diags.contains("E0521") && diags.contains("`4 <= 3` does not hold"), "{diags}");
    let wrong_type = [BOX, "fn main() {
    let a: Box[3] = Box.of(1)
    let b: Box[4] = a
    print(\"{b.size()}\")
}
"].concat();
    let (ok, diags) = common::check(&wrong_type);
    assert!(!ok && diags.contains("E0400") && diags.contains("the integer argument `N` of `Box` differs: 4 and 3"), "{diags}");
    let from_sum = "struct V[const N: Int] { x: Int }
fn one_more[const N: Int](v: V[N + 1]) -> Int { v.x }
fn main() {
    let a: V[3] = V { x: 1 }
    print(\"{one_more(a)}\")
}
";
    let (ok, diags) = common::check(from_sum);
    assert!(!ok && diags.contains("E0523"), "{diags}");
    let explicit = "struct V[const N: Int] { x: Int }
fn one_more[const N: Int](v: V[N + 1]) -> Int { v.x + N }
fn main() {
    let a: V[3] = V { x: 1 }
    print(\"{one_more[2](a)}\")
}
";
    assert_eq!(common::interp(explicit).unwrap().trim(), "3");
}

/// Operators through the operator traits: `*` adds the integer arguments in the type, `+` needs one type; `derive` and a trait for one size work.
#[test]
fn operators_add_the_integer_arguments_in_the_type() {
    let src = "@derive(Eq, Show)\nstruct Vecn[const N: Int] { x: Int }\ntrait Named { fn name(self) -> Str }\nimpl Named for Vecn[3] { fn name(self) -> Str { \"vec3\" } }\nimpl[const N: Int] Add for Vecn[N] {\n    fn add(self, o: Vecn[N]) -> Vecn[N] { Vecn { x: self.x + o.x + N } }\n}\nimpl[const A: Int, const B: Int] Mul[Vecn[B], Vecn[A + B]] for Vecn[A] {\n    fn mul(self, o: Vecn[B]) -> Vecn[A + B] { Vecn { x: self.x * o.x } }\n}\nfn dim[const N: Int](v: Vecn[N]) -> Int { N }\nfn main() {\n    let a: Vecn[3] = Vecn { x: 1 }\n    let d: Vecn[5] = Vecn { x: 4 }\n    let e = a * d\n    print(\"{dim(e)} {e.x} {(a + a).x} {a.name()} {a == a}\")\n}\n";
    assert_eq!(common::interp(src).unwrap().trim(), "8 4 5 vec3 true");
}

/// Sums are one type however they are written, and a bound of the caller proves the bound of the callee.
#[test]
fn sums_are_normalized_and_the_callers_bounds_are_assumed() {
    let rest = "fn twice[const N: Int](b: Box[N]) -> Box[N * 2] where N >= 1 {
    b.grow[N]()
}
fn flipped[const N: Int, const M: Int](a: Box[N], b: Box[M]) -> Box[M + N] {
    a.grow[M]()
}
fn main() {
    let a: Box[3] = Box.of(1)
    let b: Box[5] = Box.of(2)
    let c: Box[2 + 6] = flipped(a, b)
    print(\"{twice(a).size()} {c.size()}\")
}
";
    assert_eq!(common::interp(&[BOX, rest].concat()).unwrap().trim(), "6 8");
}
