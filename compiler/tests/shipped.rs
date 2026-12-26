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
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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

/// `siq test` of `src` (a file named `name`) with `args`: status, standard output, standard error.
fn siq_test(name: &str, src: &str, args: &[&str]) -> (i32, String, String) {
    let dir = common::program(name, &lf(src));
    let mut all = vec!["test", name];
    all.extend_from_slice(args);
    let o = common::siq_in(&dir, &all);
    let _ = std::fs::remove_dir_all(&dir);
    (o.status, lf(&o.stdout), lf(&o.stderr))
}

/// 6.10a: `siq test --filter NAME` runs the tests whose name has the text or matches the glob, `--filter` repeats, and `--list` names the
/// tests (kind, name, file, line; `--json` for tools) and runs none.
#[test]
fn test_filter_and_list_select_tests() {
    let src = include_str!("shipped/test_filter.sq");
    let (status, out, _) = siq_test("test_filter.sq", src, &["--filter", "parse"]);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("\"parse one\"") && out.contains("\"parse two\"") && out.contains("\"parse is stable\""), "{out}");
    assert!(!out.contains("format number") && !out.contains("failing on purpose"), "{out}");
    assert!(out.ends_with("3 passed, 0 failed\n"), "{out}");
    // A glob (the whole name), the `=` spelling, and several filters together.
    let (_, out, _) = siq_test("test_filter.sq", src, &["--filter", "parse*", "--filter=format"]);
    assert!(out.ends_with("4 passed, 0 failed\n"), "{out}");
    let (_, out, _) = siq_test("test_filter.sq", src, &["--filter", "*number"]);
    assert!(out.contains("format number") && out.ends_with("1 passed, 0 failed\n"), "{out}");
    let (_, out, _) = siq_test("test_filter.sq", src, &["--filter", "arse"]);
    assert!(out.ends_with("3 passed, 0 failed\n"), "{out}");
    // A filter that matches nothing runs nothing and is status 1 with a note (9.223), so it does not look like a pass;
    // `--allow-empty` makes it 0.
    let (status, out, err) = siq_test("test_filter.sq", src, &["--filter", "no such test"]);
    assert_eq!(status, 1, "{out}{err}");
    assert!(out.starts_with("\n0 passed, 0 failed\n"), "{out}");
    assert!(format!("{out}{err}").contains("no test matched no such test"), "{out}{err}");
    let (status, out, _) = siq_test("test_filter.sq", src, &["--filter", "no such test", "--allow-empty"]);
    assert_eq!((status, out.as_str()), (0, "\n0 passed, 0 failed\n"));
    let (status, _, _) = siq_test("test_filter.sq", src, &[]);
    assert_eq!(status, 1);
    // The list.
    let (status, out, _) = siq_test("test_filter.sq", src, &["--list"]);
    assert_eq!(status, 0);
    assert_eq!(out, "test_filter.sq:2: test \"parse one\"\ntest_filter.sq:6: test \"parse two\"\ntest_filter.sq:10: test \"format number\"\ntest_filter.sq:14: test \"failing on purpose\"\ntest_filter.sq:18: prop \"parse is stable\"\n");
    let (_, out, _) = siq_test("test_filter.sq", src, &["--list", "--filter", "stable", "--json"]);
    assert_eq!(out, "{\"tests\":[{\"file\":\"test_filter.sq\",\"line\":18,\"col\":1,\"kind\":\"prop\",\"name\":\"parse is stable\"}]}\n");
}

/// 6.10b: a failing `assert` says the expression, the values of both sides, and where it is: in `siq test`, and in a program on the
/// interpreter, as a native executable and as a wasm module.
#[test]
fn a_failing_assert_says_what_was_compared() {
    let (status, out, _) = siq_test("assert_detail.sq", include_str!("shipped/assert_detail.sq"), &[]);
    assert_eq!(status, 1);
    assert_eq!(out, lf(include_str!("shipped/assert_detail.out")));
    let src = lf(include_str!("shipped/assert_main.sq"));
    let want = "error: assertion failed: f(1) should be 3\n  expression: f(1) == 3\n  left: 2\n  right: 3\n  at assert_main.sq:9:5\n";
    let dir = common::program("assert_main.sq", &src);
    let o = common::siq_in(&dir, &["run", "assert_main.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((o.status, lf(&o.stdout).as_str()), (101, "before\n"));
    assert!(lf(&o.stderr).starts_with(want), "{}", o.stderr);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("assert_main", &src, &["--check-leaks"]).unwrap();
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!((out.status.code(), lf(&String::from_utf8_lossy(&out.stdout)).as_str()), (Some(101), "before\n"));
        assert!(lf(&String::from_utf8_lossy(&out.stderr)).starts_with(want), "{}", String::from_utf8_lossy(&out.stderr));
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target("assert_main.sq", &src, "wasm", true).expect("it has a main").unwrap();
        let dir = common::scratch("shipped-assert-wasm");
        let path = dir.join("assert_main.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(lf(&String::from_utf8_lossy(&out.stderr)).contains(want), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

fn write_file(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn manifest(name: &str, deps: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{deps}")
}

/// 6.10e: `siq check` reports an unknown name in a `test` or `prop` body in every kind of file: a single file, `main`, a package module
/// `main` imports, one nothing imports (it used to be skipped: the check passed there and failed where another package imported the
/// module), one in a directory below `src/`, a library with `src/lib.sq` and no `main`, and a library as a dependency; and a clean
/// package still checks. `siq test` of the package takes the same modules.
#[test]
fn check_reports_unknown_names_in_tests_of_every_kind_of_file() {
    let dir = common::scratch("shipped-check-tests");
    write_file(&dir, "app/siq.toml", &manifest("app", ""));
    write_file(&dir, "app/src/main.sq", "use pkg.used\n\npub fn main() {\n    print(\"{used.one()}\")\n}\n\ntest \"in main\" {\n    assert missing_in_main(1) == 2\n}\n");
    write_file(&dir, "app/src/used.sq", "pub fn one() -> Int {\n    1\n}\n\ntest \"in used\" {\n    assert missing_in_used(1) == 2\n}\n\nprop \"prop in used\" (n: Int) {\n    assert missing_in_prop(n) == n\n}\n");
    write_file(&dir, "app/src/unused.sq", "pub fn two() -> Int {\n    2\n}\n\ntest \"in a module nothing imports\" {\n    assert missing_in_unused(1) == 2\n}\n");
    write_file(&dir, "app/src/sub/deep.sq", "test \"in a directory below src\" {\n    assert missing_in_deep(1) == 2\n}\n");
    let o = common::siq_in(&dir.join("app"), &["check"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{all}");
    for name in ["missing_in_main", "missing_in_used", "missing_in_prop", "missing_in_unused", "missing_in_deep"] {
        assert!(all.contains(&format!("unknown name `{name}`")), "{name} not reported:\n{all}");
    }
    assert!(all.contains("src/unused.sq:") && all.contains("src/sub/deep.sq:"), "{all}");
    // Naming the directory, and `.` from inside it, are the same; naming one file checks that file and what it imports.
    let o = common::siq_in(&dir, &["check", "app"]);
    assert!(o.stderr.contains("missing_in_unused") && o.stderr.contains("missing_in_deep"), "{}", o.stderr);
    let o = common::siq_in(&dir.join("app"), &["check", "src/main.sq"]);
    assert!(o.stderr.contains("missing_in_used") && !o.stderr.contains("missing_in_unused"), "{}", o.stderr);
    // The tests of the package: the same modules.
    let o = common::siq_in(&dir.join("app"), &["test"]);
    assert_eq!(o.status, 1);
    assert!(format!("{}{}", o.stdout, o.stderr).contains("missing_in_unused"), "{}{}", o.stdout, o.stderr);
    // A library: `src/lib.sq`, no `main`; a bad test there, and the same package as a dependency of an application.
    write_file(&dir, "lib/siq.toml", &manifest("lib2", ""));
    write_file(&dir, "lib/src/lib.sq", "use pkg.helper\n\npub fn answer() -> Int {\n    helper.base() + 2\n}\n\ntest \"bare name\" {\n    assert base() == 40\n}\n\nprop \"prop\" (n: Int) {\n    assert missing_in_lib_prop(n) == n\n}\n");
    write_file(&dir, "lib/src/helper.sq", "pub fn base() -> Int {\n    40\n}\n\ntest \"helper\" {\n    assert missing_in_helper(1) == 1\n}\n");
    for target in [vec!["check"], vec!["check", "src/lib.sq"]] {
        let o = common::siq_in(&dir.join("lib"), &target);
        let all = format!("{}{}", o.stdout, o.stderr);
        assert_eq!(o.status, 1, "{target:?}: {all}");
        for name in ["base", "missing_in_lib_prop", "missing_in_helper"] {
            assert!(all.contains(&format!("unknown name `{name}`")), "{target:?}: {name} not reported:\n{all}");
        }
    }
    write_file(&dir, "app2/siq.toml", &manifest("app2", "\n[deps]\nlib2 = { path = \"../lib\" }\n"));
    write_file(&dir, "app2/src/main.sq", "use lib2\n\npub fn main() {\n    print(\"{lib2.answer()}\")\n}\n");
    assert_eq!(common::siq_in(&dir.join("app2"), &["lock"]).status, 0);
    let o = common::siq_in(&dir.join("app2"), &["check"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("unknown name `base`") && o.stderr.contains("lib/src/lib.sq"), "{}", o.stderr);
    // Clean modules: nothing reported, tests run.
    write_file(&dir, "good/siq.toml", &manifest("good", ""));
    write_file(&dir, "good/src/main.sq", "pub fn main() {\n    print(\"hi\")\n}\n");
    write_file(&dir, "good/src/extra.sq", "pub fn two() -> Int {\n    2\n}\n\ntest \"two\" {\n    assert two() == 2\n}\n");
    let o = common::siq_in(&dir.join("good"), &["check"]);
    assert_eq!((o.status, format!("{}{}", o.stdout, o.stderr).trim()), (0, "ok"));
    let o = common::siq_in(&dir.join("good"), &["test"]);
    assert!(o.stdout.contains("\"two\"") && o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    // A single file, and a library module of the compiler.
    let one = common::program("single.sq", "test \"x\" {\n    assert nosuchname(1) == 2\n}\n\nprop \"p\" (n: Int) {\n    assert nosuchprop(n) == n\n}\n");
    let o = common::siq_in(&one, &["check", "single.sq"]);
    assert!(o.stderr.contains("unknown name `nosuchname`") && o.stderr.contains("unknown name `nosuchprop`"), "{}", o.stderr);
    let o = common::siq_in(&dir, &["check", "std.env"]);
    assert_eq!((o.status, format!("{}{}", o.stdout, o.stderr).trim()), (0, "ok"));
    let _ = std::fs::remove_dir_all(&one);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The interpreter and the native executable (a program that needs sockets of the system: the wasm module has none, E0218). Where the
/// system gives no sockets the program prints a line with `: skipped` and the test passes without comparing.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn on_sockets(name: &str, src: &str, want: &str) {
    let src = lf(src);
    let interp = common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
    let exe = common::build_exe(name, &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name}: native");
    let got = lf(&String::from_utf8_lossy(&out.stdout));
    if got.contains(": skipped") || lf(&interp).contains(": skipped") {
        eprintln!("{name}: skipped: no sockets here ({})", got.trim());
        return;
    }
    assert_eq!(got, lf(want), "{name}: native");
    assert_eq!(lf(&interp), lf(want), "{name}: interpreter");
}

/// The native executable only (a program that calls C: the interpreter stops at the call, the wasm module has no raw memory).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn on_native(name: &str, src: &str, want: &str) {
    let src = lf(src);
    let exe = common::build_exe(name, &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name}: native");
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(want), "{name}: native");
}

/// 5.12e: `std.netplay` over the simulated network, 10,000 messages at 10% loss and 100 ms of jitter, fragments of 100 KB, spoofed and
/// damaged datagrams, timeouts, encryption, tokens, bad networks: the same lines on the interpreter, natively and in wasm.
#[test]
fn netplay_over_the_simulator_is_the_same_on_every_target() {
    on_all("netplay_sim", include_str!("shipped/netplay_sim.sq"), include_str!("shipped/netplay_sim.out"));
}

/// 5.12f: a fake Steam in memory under `std.netplay`: sessions that wait for a pump, three channels, a lossy Steam, 100 KB, encryption, a refused session and
/// determinism, the same lines on the interpreter, natively and in wasm.
#[test]
fn netplay_over_a_fake_steam_is_the_same_on_every_target() {
    on_all("steam_fake", include_str!("shipped/steam_fake.sq"), include_str!("shipped/steam_fake.out"));
}

/// 5.12f: the real backend without Steam: a library that is not there, and a library that is there without the Steam functions, are `Err` values
/// (never a trap, never a failed start), and the messages say what to do.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_missing_steam_library_is_an_error_value() {
    on_native("steam_missing", include_str!("shipped/steam_missing.sq"), include_str!("shipped/steam_missing.out"));
}

/// 5.12e: public UDP: echo, timeouts, many datagrams, addresses, broadcast and multicast where the system lets them through, under tasks;
/// C36: the same lines on the interpreter.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn udp_sockets_on_the_loopback_interface() {
    on_sockets("udp_loopback", include_str!("shipped/udp_loopback.sq"), include_str!("shipped/udp_loopback.out"));
}

/// 5.12e: the same netplay exchange over real UDP sockets, plain and encrypted; C36: on the interpreter too (`netplay.udp`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn netplay_over_real_udp_on_the_loopback_interface() {
    on_sockets("netplay_udp", include_str!("shipped/netplay_udp.sq"), include_str!("shipped/netplay_udp.out"));
}

/// C36: two tasks of one program exchange datagrams (waiting in the scheduler, a limit on the size, errors as values, IPv6 where there
/// is a loopback): the same lines on the interpreter and natively.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn udp_between_tasks_on_the_interpreter_and_natively() {
    on_sockets("udp_tasks", include_str!("lib/udp_tasks.sq"), include_str!("lib/udp_tasks.out"));
}

/// C36: `siq test` runs tests that bind UDP sockets, send datagrams between two peers and between tasks, and see failures as `err`.
#[test]
fn siq_test_runs_udp_peers() {
    let dir = common::scratch("shipped-udp-tests");
    write_file(&dir, "udp_tests.sq", &lf(include_str!("shipped/udp_tests.sq")));
    let o = common::siq_in(&dir, &["test", "udp_tests.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(untimed(&o.stdout).trim_end().ends_with("3 passed, 0 failed"), "{}", o.stdout);
}

/// 9.1075: `tls.Conn.read_line` has the limit of `net.Conn` (a line without end stops at it, what follows is still read) and joins 20,000 small records without
/// copying the line for each.
#[test]
fn siq_test_reads_lines_over_tls() {
    let dir = common::scratch("shipped-tls-lines");
    write_file(&dir, "tls_lines.sq", &lf(include_str!("shipped/tls_lines.sq")));
    let mut runs = vec![vec!["test", "tls_lines.sq"]];
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        runs.push(vec!["test", "tls_lines.sq", "--native"]);
    }
    for args in runs {
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
        assert!(untimed(&o.stdout).trim_end().ends_with("6 passed, 0 failed"), "{args:?}: {}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.293: the stub resolver against a DNS server of the test on the loopback interface: the honest reply is taken, forged ones (another
/// source port, identifier, question, owner name, not a response) are not, and a reply cut short is asked again over TCP.
#[test]
fn siq_test_runs_the_dns_stub_resolver_against_a_loopback_server() {
    let dir = common::scratch("shipped-dns-stub");
    write_file(&dir, "dns_stub.sq", &lf(include_str!("shipped/dns_stub.sq")));
    let o = common::siq_in(&dir, &["test", "dns_stub.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(untimed(&o.stdout).trim_end().ends_with("6 passed, 0 failed"), "{}", o.stdout);
    // The test with real sockets is marked `@sim(off)` (9.528): under `--sim` it is skipped, not run and not passed.
    let o = common::siq_in(&dir, &["test", "dns_stub.sq", "--sim", "--sim-runs", "2", "--filter", "asked again over TCP"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("skip  dns_stub.sq \"a reply cut short is asked again over TCP\"") && o.stdout.contains("0 passed, 0 failed, 1 skipped"), "{}", o.stdout);
}

/// 5.12e: sockets are not on `--target wasm` (E0218), also for UDP; a program that only simulates builds.
#[test]
fn udp_is_refused_on_wasm_with_e0218() {
    let src = "pub fn main() {\n    let _r = net.udp_bind(\"0.0.0.0:0\")\n}\n";
    let out = common::build_target("t.sq", src, "wasm", false).expect("it has a main");
    let errors = out.expect_err("wasm has no sockets");
    assert!(errors.iter().any(|e| e.contains("E0218") && e.contains("std.net")), "{errors:?}");
    let src = "pub fn main() {\n    let _t = netplay.udp(\"0.0.0.0:0\")\n}\n";
    let out = common::build_target("t.sq", src, "wasm", false).expect("it has a main");
    let errors = out.expect_err("wasm has no sockets");
    assert!(errors.iter().any(|e| e.contains("E0218")), "{errors:?}");
}

/// The lines of a `siq test` report without the times (`(12 us)`), which differ from run to run.
fn untimed(out: &str) -> String {
    out.lines()
        .map(|l| match (l.rfind(" ("), l.ends_with(" us)")) {
            (Some(at), true) => &l[..at],
            _ => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 6.10c: `siq test --jobs N` runs the tests on N threads and reports them in the order of the program, the same lines as one thread
/// (the times apart), for a package and for a file; a number below 1 or a word is an error.
#[test]
fn jobs_run_the_tests_in_parallel_and_report_in_order() {
    let dir = common::scratch("shipped-jobs");
    write_file(&dir, "app/siq.toml", &manifest("app", ""));
    let mut main = String::from("pub fn main() {\n    print(\"hi\")\n}\n\n");
    let mut other = String::new();
    for i in 0..12 {
        let spin = if i % 3 == 0 { 40_000 } else { 100 };
        let body = format!("test \"t{i:02}\" {{\n    var n = 0\n    for k in 0..{spin} {{\n        n += k % 7\n    }}\n    assert n > 0\n}}\n\n");
        if i % 2 == 0 {
            main.push_str(&body)
        } else {
            other.push_str(&body)
        }
    }
    other.push_str("test \"fails\" {\n    assert 1 == 2\n}\n\nprop \"sum commutes\" (a: Int, b: Int) {\n    assert a % 100 + b % 100 == b % 100 + a % 100\n}\n");
    write_file(&dir, "app/src/main.sq", &main);
    write_file(&dir, "app/src/other.sq", &other);
    let app = dir.join("app");
    let one = common::siq_in(&app, &["test"]);
    assert_eq!(one.status, 1, "{}", one.stdout);
    assert!(one.stdout.ends_with("13 passed, 1 failed\n"), "{}", one.stdout);
    let want = untimed(&one.stdout);
    for jobs in [vec!["--jobs", "2"], vec!["--jobs=4"], vec!["-j", "16"]] {
        let many = common::siq_in(&app, &[&["test"][..], &jobs].concat());
        assert_eq!(many.status, 1, "{jobs:?}: {}{}", many.stdout, many.stderr);
        assert_eq!(untimed(&many.stdout), want, "{jobs:?}");
    }
    // A filter and the JSON report come out the same way.
    let many = common::siq_in(&app, &["test", "--jobs", "3", "--filter", "t0", "--json"]);
    let json = common::siq_in(&app, &["test", "--filter", "t0", "--json"]);
    assert_eq!(many.status, 0, "{}", many.stdout);
    let names = |s: &str| s.split("\"test\":\"").skip(1).map(|t| t.split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&many.stdout), names(&json.stdout));
    assert_eq!(names(&many.stdout), ["t00", "t02", "t04", "t06", "t08", "t01", "t03", "t05", "t07", "t09"]);
    for bad in ["0", "-2", "many"] {
        let o = common::siq_in(&app, &["test", "--jobs", bad]);
        assert_eq!(o.status, 2, "{bad}: {}", o.stderr);
        assert!(o.stderr.contains("--jobs needs a number"), "{bad}: {}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 6.10c: `siq test --changed` runs the tests of the files whose fingerprint differs from the last green run's (the file, the modules it
/// imports, the dependencies, `siq.toml`), records the files that passed in the cache of the user, and compiles nothing when none changed.
#[test]
fn changed_runs_only_the_tests_of_files_that_changed() {
    let dir = common::scratch("shipped-changed");
    write_file(&dir, "app/siq.toml", &manifest("app", ""));
    write_file(&dir, "app/src/main.sq", "use pkg.top\n\npub fn main() {\n    print(\"{top.value()}\")\n}\n\ntest \"main\" {\n    assert top.value() == 3\n}\n");
    write_file(&dir, "app/src/top.sq", "use pkg.base\n\npub fn value() -> Int {\n    base.one() + 2\n}\n\ntest \"top\" {\n    assert value() == 3\n}\n");
    write_file(&dir, "app/src/base.sq", "pub fn one() -> Int {\n    1\n}\n\ntest \"base\" {\n    assert one() == 1\n}\n");
    write_file(&dir, "app/src/alone.sq", "pub fn zero() -> Int {\n    0\n}\n\ntest \"alone\" {\n    assert zero() == 0\n}\n");
    let app = dir.join("app");
    let run = |args: &[&str]| {
        let o = common::siq_in(&app, &[&["test", "--changed"][..], args].concat());
        (o.status, untimed(&o.stdout))
    };
    let ran = |out: &str| ["main", "top", "base", "alone"].into_iter().filter(|n| out.contains(&format!("\"{n}\""))).collect::<Vec<_>>();
    // The first run runs everything and writes the cache; the second finds nothing to do.
    let (status, out) = run(&[]);
    assert_eq!((status, ran(&out)), (0, vec!["main", "top", "base", "alone"]), "{out}");
    assert!(out.ends_with("4 passed, 0 failed, 0 unchanged"), "{out}");
    // kept outside the package, in the cache of the user (here: of the tests)
    assert!(!app.join("target").exists(), "target is there");
    let cache = std::fs::read_to_string(record_of_green()).unwrap();
    assert_eq!(cache.lines().count(), 4, "{cache}");
    let (status, out) = run(&[]);
    assert_eq!((status, out.trim()), (0, "0 passed, 0 failed, nothing changed since the last green run (4 files)"));
    // Another copy of the package has no record of its own, whatever `target/` holds.
    let copy = common::scratch("shipped-changed-copy");
    write_file(&copy, "target/test-cache", &cache);
    write_file(&copy, "siq.toml", &manifest("app", ""));
    for name in ["main", "top", "base", "alone"] {
        write_file(&copy, &format!("src/{name}.sq"), &std::fs::read_to_string(app.join(format!("src/{name}.sq"))).unwrap());
    }
    let o = common::siq_in(&copy, &["test", "--changed"]);
    assert!(o.stdout.contains("4 passed, 0 failed, 0 unchanged"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&copy);
    // An edit of a file is a change; the files that import it run too, one that does not is left alone.
    write_file(&app, "src/base.sq", "pub fn one() -> Int {\n    1\n}\n\ntest \"base\" {\n    assert one() == 1\n}\n\nconst EDITED: Int = 1\n");
    let (status, out) = run(&[]);
    assert_eq!((status, ran(&out)), (0, vec!["main", "top", "base"]), "{out}");
    assert!(out.ends_with("3 passed, 0 failed, 1 unchanged"), "{out}");
    // A failure is not recorded: the file runs again until it passes, and the files that import it do not need to.
    write_file(&app, "src/alone.sq", "pub fn zero() -> Int {\n    0\n}\n\ntest \"alone\" {\n    assert zero() == 1\n}\n");
    let (status, out) = run(&[]);
    assert_eq!((status, ran(&out)), (1, vec!["alone"]), "{out}");
    let (status, out) = run(&[]);
    assert_eq!((status, ran(&out)), (1, vec!["alone"]), "{out}");
    write_file(&app, "src/alone.sq", "pub fn zero() -> Int {\n    0\n}\n\ntest \"alone\" {\n    assert zero() == 0\n}\n");
    let (status, out) = run(&[]);
    assert_eq!((status, ran(&out)), (0, vec!["alone"]), "{out}");
    // A filter runs what it names and records nothing; `--jobs` and `--json` go with it.
    write_file(&app, "src/top.sq", "use pkg.base\n\npub fn value() -> Int {\n    base.one() + 2\n}\n\ntest \"top\" {\n    assert value() == 3\n}\n\nconst EDITED: Int = 1\n");
    let (status, out) = run(&["--filter", "top"]);
    assert_eq!((status, ran(&out)), (0, vec!["top"]), "{out}");
    let (status, out) = run(&["--jobs", "2", "--json"]);
    assert_eq!(status, 0);
    assert!(out.contains("\"skipped\":2") && out.contains("\"passed\":2,") && ran(&out) == ["main", "top"], "{out}");
    // A file of the package is as good as the package; of a file only the tests that it runs are recorded.
    let (status, out) = run(&["src/top.sq"]);
    assert_eq!((status, out.trim()), (0, "0 passed, 0 failed, nothing changed since the last green run (4 files)"));
    write_file(&app, "src/alone.sq", "pub fn zero() -> Int {\n    0\n}\n\ntest \"alone\" {\n    assert zero() == 0\n}\n\nconst EDITED: Int = 1\n");
    write_file(&app, "src/base.sq", "pub fn one() -> Int {\n    1\n}\n\ntest \"base\" {\n    assert one() == 1\n}\n\nconst EDITED_AGAIN: Int = 2\n");
    let (status, out) = run(&["src/top.sq"]);
    assert_eq!((status, ran(&out)), (0, vec!["top", "base"]), "{out}");
    let (status, out) = run(&[]);
    assert_eq!((status, ran(&out)), (0, vec!["main", "alone"]), "{out}");
    // A file that is not in a package has no cache to keep.
    let one = common::program("lone.sq", "test \"x\" {\n    assert 1 == 1\n}\n");
    let o = common::siq_in(&one, &["test", "--changed", "lone.sq"]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("`--changed` needs a package"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&one);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A comment or a blank line is no change (`--changed` compares the code of a file); a doc comment, a text that holds `//` and `siq.toml` are.
#[test]
fn changed_passes_over_comments() {
    let dir = common::scratch("shipped-changed-comments");
    write_file(&dir, "app/siq.toml", &manifest("app", ""));
    let code = |comment: &str, text: &str| format!("{comment}pub fn url() -> Str {{\n    \"http://{text}\"\n}}\n\ntest \"url\" {{\n    assert url().starts_with(\"http\")\n}}\n");
    let app = dir.join("app");
    let run = |src: &str| {
        write_file(&app, "src/main.sq", src);
        let o = common::siq_in(&app, &["test", "--changed"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        o.stdout.contains("nothing changed")
    };
    assert!(!run(&code("", "a")));
    assert!(run(&code("// a note\n\n// another\n", "a")));
    assert!(run(&code("", "a").replace("\"\n}", "\" // after the value\n\n}")));
    assert!(!run(&code("", "b")));
    assert!(!run(&code("/// The address.\n", "b")));
    write_file(&app, "siq.toml", &format!("{}# edited\n", manifest("app", "")));
    assert!(!run(&code("/// The address.\n", "b")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The record of `siq test --changed` for the package with `src/alone.sq` in the cache of the tests.
fn record_of_green() -> std::path::PathBuf {
    std::fs::read_dir(common::cache_dir().join("test-cache"))
        .unwrap()
        .map(|e| e.unwrap().path().join("test-cache"))
        .find(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("src/alone.sq")))
        .expect("no record of green tests")
}
