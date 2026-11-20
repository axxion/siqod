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
    // A filter that matches nothing runs nothing; the failing test is skipped, so the status is 0.
    let (status, out, _) = siq_test("test_filter.sq", src, &["--filter", "no such test"]);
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
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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

/// The native executable only (a program that needs sockets of the system: the interpreter has none yet, and the wasm module none ever).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
fn on_native(name: &str, src: &str, want: &str) {
    let src = lf(src);
    let exe = common::build_exe(name, &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name}: native");
    let got = lf(&String::from_utf8_lossy(&out.stdout));
    if got.contains(": skipped") {
        eprintln!("{name}: skipped: no sockets here ({})", got.trim());
        return;
    }
    assert_eq!(got, lf(want), "{name}: native");
}

/// 5.12e: `std.netplay` over the simulated network, 10,000 messages at 10% loss and 100 ms of jitter, fragments of 100 KB, spoofed and
/// damaged datagrams, timeouts, encryption, tokens, bad networks: the same lines on the interpreter, natively and in wasm.
#[test]
fn netplay_over_the_simulator_is_the_same_on_every_target() {
    on_all("netplay_sim", include_str!("shipped/netplay_sim.sq"), include_str!("shipped/netplay_sim.out"));
}

/// 5.12e: public UDP: echo, timeouts, many datagrams, addresses, broadcast and multicast where the system lets them through, under tasks.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn udp_sockets_on_the_loopback_interface() {
    on_native("udp_loopback", include_str!("shipped/udp_loopback.sq"), include_str!("shipped/udp_loopback.out"));
}

/// 5.12e: the same netplay exchange over real UDP sockets, plain and encrypted.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn netplay_over_real_udp_on_the_loopback_interface() {
    on_native("netplay_udp", include_str!("shipped/netplay_udp.sq"), include_str!("shipped/netplay_udp.out"));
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
