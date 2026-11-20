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
    on_targets(name, src, want, true);
}

/// The interpreter and the native executable only (a program that uses files: the wasm module has none, E0218).
fn on_host(name: &str, src: &str, want: &str) {
    on_targets(name, src, want, false);
}

fn on_targets(name: &str, src: &str, want: &str, wasm: bool) {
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
    if let Some(cmd) = wasm.then(wasm_runtime).flatten() {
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

/// 5.12c: `write_atomic`, `rename`, `copy`, `metadata` and `remove_dir` on the disk and in a memory file system, with the
/// save-game crash: a temporary file written and never renamed leaves the old file whole.
#[test]
fn atomic_writes_rename_copy_metadata_and_remove_dir() {
    on_host("fs_atomic", include_str!("shipped/fs_atomic.sq"), include_str!("shipped/fs_atomic.out"));
}

/// 5.12d: the accumulator behind `window.fixed_step` and `web.fixed_step`, driven with scripted frame times on every target:
/// steps and alpha per frame, the spiral-of-death cap, the order of updates and draws.
#[test]
fn the_fixed_step_accumulator_follows_scripted_frame_times() {
    on_all("fixed_step", include_str!("shipped/fixed_step.sq"), include_str!("shipped/fixed_step.out"));
}

/// 5.12d: `window.fixed_step` and `web.fixed_step` check (same name and shape); a window needs Windows to run, a page a browser.
#[test]
fn fixed_step_checks_in_the_window_and_web_libraries() {
    let win = "use std.window

pub fn main() {\n    let _id = window.fixed_step(120.0, |step| {\n        let _s = step\n    }, |alpha| {\n        let _a = alpha\n    })\n}\n";
    let web = "use std.web

pub fn main() {\n    let _id = web.fixed_step(120.0, |step| {\n        let _s = step\n    }, |alpha| {\n        let _a = alpha\n    })\n}\n";
    assert!(common::codes(win).is_empty(), "{:?}", common::codes(win));
    assert!(common::codes(web).is_empty(), "{:?}", common::codes(web));
}

/// 5.12c: the file functions are not on `--target wasm` (E0218), and say so.
#[test]
fn files_are_refused_on_wasm_with_e0218() {
    let src = "pub fn main() {\n    let _r = fs.rename(\"a\", \"b\")\n}\n";
    let out = common::build_target("t.sq", src, "wasm", false).expect("it has a main");
    let errors = out.expect_err("wasm has no files");
    assert!(errors.iter().any(|e| e.contains("E0218") && e.contains("std.fs")), "{errors:?}");
}

/// 5.12c: `env.data_dir`, `config_dir` and `cache_dir` follow the variables of the system the program runs on and create the
/// directory; the interpreter and the native executable agree. (The paths of every system are in `std.env`'s own tests.)
#[test]
fn user_directories_are_made_where_the_system_keeps_them() {
    let base = common::scratch("shipped-dirs");
    let home = base.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let h = home.to_string_lossy().replace('\\', "/");
    let src = lf(include_str!("shipped/user_dirs.sq"));
    let dir = common::program("dirs.sq", &src);
    let vars = |c: &mut Command| {
        c.env("HOME", &home).env("APPDATA", home.join("Roaming")).env("LOCALAPPDATA", home.join("Local")).env("XDG_DATA_HOME", "").env("XDG_CONFIG_HOME", "").env("XDG_CACHE_HOME", "");
    };
    let mut run = Command::new(common::siq());
    run.current_dir(&dir).args(["run", "dirs.sq"]);
    vars(&mut run);
    let interp = lf(&String::from_utf8_lossy(&common::output_within(&mut run).unwrap().stdout));
    let want = if cfg!(windows) {
        format!("{h}/Roaming/my-game true\n{h}/Roaming/my-game/config true\n{h}/Local/my-game/cache true\ntrue\n")
    } else if cfg!(target_os = "macos") {
        format!("{h}/Library/Application Support/my-game true\n{h}/Library/Application Support/my-game/config true\n{h}/Library/Caches/my-game true\ntrue\n")
    } else {
        format!("{h}/.local/share/my-game true\n{h}/.config/my-game true\n{h}/.cache/my-game true\ntrue\n")
    };
    assert_eq!(interp, want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let exe = common::build_exe("dirs", &src, &["--check-leaks"]).unwrap();
        let mut c = Command::new(&exe);
        vars(&mut c);
        let out = common::output_within(&mut c).unwrap();
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "native");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&base);
}
