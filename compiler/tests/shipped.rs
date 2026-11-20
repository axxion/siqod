//! 5.12: what a shipped game needs from the library (exact integers in JSON, derives on collections, atomic files,
//! user directories, a fixed time step). Each program of `tests/shipped/` runs on the interpreter, as a native executable
//! (leak checks on) and as a wasm module (when a WASI runtime is at hand), and all three print the recorded `.out`.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// The command that runs a module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime` or node's `wasi`.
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

/// Run `src` on every target of this host; each must print `want`.
fn on_all(name: &str, src: &str, want: &str) {
    
    let src = lf(src);
    let want = lf(want);
    let interp = common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
    assert_eq!(lf(&interp), want, "{name}: interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let exe = common::build_exe(name, &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name}: native");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name}: native");
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target(&format!("{name}.sq"), &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let dir = common::scratch(&format!("shipped-{name}-wasm"));
        let path = dir.join(format!("{name}.wasm"));
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name}: wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 5.12a: integers stay `Int` through `json.parse`, `json.print`, `encode` and `decode`: 2^53+1, the extremes of `Int`, narrower types.
#[test]
fn json_keeps_integers_exact_on_every_target() {
    on_all("json_ints", include_str!("shipped/json_ints.sq"), include_str!("shipped/json_ints.out"));
}

/// 5.12b: a struct with `Map`, `OrdMap`, `Set` and `List` fields derives `Eq`, `Show`, `Json`, `Clone` (and `Hash`) and round-trips through JSON.
#[test]
fn collections_derive_and_round_trip_through_json_on_every_target() {
    on_all("collections_derive", include_str!("shipped/collections_derive.sq"), include_str!("shipped/collections_derive.out"));
}

/// 5.12b: a part that really lacks the trait is still E0428.
#[test]
fn a_collection_of_a_part_without_the_trait_stays_e0428() {
    let src = "@derive(Eq)\nstruct S {\n    m: Map[Str, |Int| -> Int],\n}\n\nfn main() {\n    print(1)\n}\n";
    assert_eq!(common::codes(src), vec!["E0428".to_string()]);
    let src = "@derive(Show)\nstruct S {\n    s: Set[Ptr[Int]],\n}\n\nfn main() {\n    print(1)\n}\n";
    assert_eq!(common::codes(src), vec!["E0428".to_string()]);
    let src = "@derive(Eq, Show, Clone, Hash, Json)\nstruct S {\n    m: Map[Str, Int],\n    o: OrdMap[Int, Str],\n    s: Set[Int],\n}\n\nfn main() {\n    print(1)\n}\n";
    assert!(common::codes(src).is_empty());
}
