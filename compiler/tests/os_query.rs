//! A question about the system the program runs on (`Int.os_windows()`, `cheader.host_os`, `reload.plugin_file`, the limit of a
//! name in `fs.memory()`, the temporary directory, the kind and words of a failure of the disk) has one answer: natively, under
//! `siq run` on the interpreter and in `siq test`, also with `--sim`. The interpreter lowered every program as for no system, so on Windows it said
//! "Linux" to the library (`std.fs` read Windows's error numbers as `errno` values and limited a name of the memory file system
//! by bytes) and `false` to the program.

mod common;

use std::ffi::OsStr;

const PROGRAM: &str = r#"use std.cheader
use std.env
use std.fs
use std.reload

fn say(r: Res[(), fs.Err]) {
    match r {
        ok(_) => print("ok")
        err(e) => print("{e.kind()} {e}".replace("z".repeat(300), "Z"))
    }
}

fn system() -> Str {
    if Int.os_windows() {
        return "windows"
    }
    if Int.os_macos() {
        return "macos"
    }
    if Int.os_linux() {
        return "linux"
    }
    "none"
}

fn answers() -> List[Str] {
    var o = ["system {system()}", "host {cheader.host_os()}", "plugin {reload.plugin_file("logic")}"]
    with fs = fs.memory() {
        o.push("wide name refused {fs.write_text("é".repeat(200), "x").is_err()}")
    }
    o
}

fn disk(dir: Str) !fs !env !stdio {
    let _d = fs.create_dir("{dir}/d")
    let _f = fs.write_text("{dir}/d/f", "x")
    say(fs.write_text("{dir}/d", "x"))
    say(fs.append_text("{dir}/d", "x"))
    say(fs.read_bytes("{dir}/d").map(|_b| ()))
    say(fs.read_bytes("{dir}/nothing").map(|_b| ()))
    say(fs.write_text("z".repeat(300), "x"))
    match fs.temp_dir() {
        ok(t0) => {
            var t = t0
            print("temp under /tmp {t.path().starts_with("/tmp/")}")
            t.exit()
        }
        err(e) => print("{e}")
    }
}

fn main() !fs !env !stdio {
    for line in answers() {
        print(line)
    }
    disk(env.args()[0])
}

// (The simulation injects no faults: the question is what the system says, not what a failing disk does.)
@sim(clean)
test "the answers" {
    assert answers().join("|") == "EXPECTED"
}
"#;

fn expected() -> String {
    // `wide`: whether a name of 200 two-byte letters is refused. Windows and macOS (APFS) count 255 UTF-16 units, Linux 255 bytes.
    let (system, library, wide) = if cfg!(windows) {
        ("windows", "logic.dll", false)
    } else if cfg!(target_os = "macos") {
        ("macos", "liblogic.dylib", false)
    } else {
        ("linux", "liblogic.so", true)
    };
    format!("system {system}\nhost {system}\nplugin {library}\nwide name refused {wide}\n")
}

#[test]
fn the_interpreter_and_the_native_program_say_the_same_about_the_system() {
    let program = PROGRAM.replace("EXPECTED", &expected().trim_end().replace('\n', "|"));
    let dir = common::program("os.sq", &program);
    let work = |name: &str| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d.to_string_lossy().replace('\\', "/")
    };

    let exe = common::build_exe("os", &program, &[]).unwrap();
    let native = common::run_exe(&exe, &[&work("native")]);
    let native = common::text(&native.stdout).replace(&work("native"), "DIR");
    assert!(native.starts_with(&expected()), "the native program:\n{native}");

    let o = common::siq_in_env(&dir, &["run", "os.sq", "--", &work("interp")], "SIQ_RUN_INTERPRETER", OsStr::new("1"));
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace(&work("interp"), "DIR"), native);

    for args in [&["test", "os.sq"][..], &["test", "--sim", "os.sq"]] {
        let t = common::siq_in(&dir, args);
        assert_eq!(t.status, 0, "{args:?}: {}{}", t.stdout, t.stderr);
        assert!(t.stdout.contains("1 passed, 0 failed"), "{args:?}: {}{}", t.stdout, t.stderr);
    }
}
