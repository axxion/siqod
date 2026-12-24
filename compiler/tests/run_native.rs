//! `siq run` of a program that opens a file or starts a program (9.541): the tool builds it natively and runs it, and what it prints, the status and the trap are what
//! `siq build` and a run give. A program that does neither stays on the interpreter, so do `fs.memory()` and the tools that hold a program to directories.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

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

fn package(tag: &str, name: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests").join(name), &dir);
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// The program built with `siq build` and started in `cwd`: (status, standard output, standard error).
fn native(pkg: &Path, cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let exe = pkg.join(format!("rn{EXE}"));
    if !exe.exists() {
        let o = common::siq_in(pkg, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
    }
    let mut cmd = Command::new(&exe);
    cmd.current_dir(cwd).args(args);
    let o = common::output_within(&mut cmd).unwrap();
    (o.status.code().unwrap_or(-1), common::text(&o.stdout), common::text(&o.stderr))
}

/// `siq run src/main.sq -- ARGS` started in `cwd`.
fn interp(pkg: &Path, cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let main = pkg.join("src/main.sq");
    let mut all = vec!["run".to_string(), main.to_string_lossy().into_owned(), "--".to_string()];
    all.extend(args.iter().map(|a| a.to_string()));
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(cwd).args(&all);
    let o = common::output_within(&mut cmd).unwrap();
    (o.status.code().unwrap_or(-1), common::text(&o.stdout), common::text(&o.stderr))
}

/// Opens (read, write, append, seek, truncate, lock, rename), lists directories and runs a child (captured output, status, a timeout): the same through `siq run` and
/// through `siq build`, for a plain run, a trap and `proc.exit`, with arguments a shell would take apart.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn siq_run_gives_what_siq_build_gives() {
    let pkg = package("run-native", "run_native");
    for (k, extra) in [&[][..], &["trap"][..], &["exit"][..], &["x y", "\"q\"", "$HOME", "%PATH%", "a&b"][..]].iter().enumerate() {
        let a = pkg.join(format!("a{k}"));
        let b = pkg.join(format!("b{k}"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut args = vec!["."];
        if extra.len() == 1 {
            args.push(extra[0]);
        } else {
            args.extend(extra.iter());
        }
        let want = native(&pkg, &a, &args);
        let got = interp(&pkg, &b, &args);
        assert_eq!(got, want, "arguments {args:?}");
        assert_eq!(names(&a), names(&b), "the files a run leaves");
        assert!(want.1.contains("child status 3"), "{}", want.1);
        let code = match extra.first() {
            Some(&"trap") => 101,
            Some(&"exit") => 7,
            _ => 0,
        };
        assert_eq!(got.0, code, "{args:?}");
    }
    // The executable was removed and `target` with it (this run made it).
    assert!(!pkg.join("target").exists(), "{:?}", names(&pkg));
}

/// A Windows program that ends with a status whose high bit is set (the exit status of an access violation):
/// `siq run` must end with that same status, not panic while converting it to I32.
#[cfg(windows)]
#[test]
fn siq_run_keeps_a_large_windows_exit_status() {
    let dir = common::scratch("run-native-large-status");
    std::fs::write(
        dir.join("big.sq"),
        r#"use std.proc
use std.fs

pub fn main() !fs !proc {
    let f = fs.open("nope")
    match f {
        ok(_) => {}
        err(_) => {}
    }
    proc.exit(-1073741819)
}
"#,
    )
    .unwrap();
    let o = common::siq_in(&dir, &["run", "big.sq"]);
    assert_eq!(o.status, -1073741819, "{}{}", o.stdout, o.stderr);
    assert_eq!((o.stdout.as_str(), o.stderr.as_str()), ("", ""), "siq run printed something of its own");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `target/` that was there is left, with what is in it, and holds no executable afterwards.
#[test]
fn an_existing_target_directory_is_kept() {
    let pkg = package("run-native-target", "run_native");
    std::fs::create_dir_all(pkg.join("target")).unwrap();
    std::fs::write(pkg.join("target/keep.txt"), "x").unwrap();
    let (st, out, err) = interp(&pkg, &pkg, &["."]);
    assert_eq!(st, 0, "{err}");
    assert!(out.contains("lock true"), "{out}");
    assert_eq!(names(&pkg.join("target")), ["keep.txt"]);
}

/// A `target/` that cannot be written is named, and so is what made the run a build.
#[test]
fn an_unwritable_target_says_why_the_program_is_built() {
    let dir = common::scratch("run-native-unwritable");
    std::fs::write(dir.join("p.sq"), "use std.proc\nfn main(){\n  match proc.run(\"definitely-not-a-program-xyz\", []){\n    ok(s)=>print(\"ok {s}\")\n    err(e)=>print(\"err {e}\")\n  }\n}\n").unwrap();
    // A file where the directory would be: nothing can be written below it, on every system.
    std::fs::write(dir.join("target"), "").unwrap();
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(&dir).args(["run", "p.sq"]).env_remove("SIQ_RUN_INTERPRETER").env_remove("SIQ_FS_ROOTS").env_remove("SIQ_EFFECT_TRACE");
    let o = common::output_within(&mut cmd).unwrap();
    let err = common::text(&o.stderr);
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(err.contains("this program starts a program, so `siq run` builds it, and the directory `./target` is not writable"), "{err}");
}

/// A program that installs `fs.memory()` and reads and writes text in it, and one that only reads text, run on the interpreter: no `target` is made. One that opens files in a memory file system is built (the memory file system is the same on both) and prints the same.
#[test]
fn memory_and_text_programs_stay_on_the_interpreter() {
    let dir = common::scratch("run-native-memory");
    std::fs::write(
        dir.join("mem.sq"),
        "use std.fs\nuse std.io\nfn main()!io!fs{\nwith fs=fs.memory(){\nlet _w=fs.write_bytes(\"m.bin\",Bytes.of([1,2]))\nprint(\"{fs.read_bytes(\"m.bin\").unwrap().to_list()}\")\n}\n}\n",
    )
    .unwrap();
    std::fs::write(dir.join("text.sq"), "use std.fs\nuse std.io\nfn main()!io!fs{\nlet _w=fs.write_atomic(\"t.txt\",\"hi\".to_bytes())\nlet _c=fs.copy(\"t.txt\",\"u.txt\")\nprint(\"{fs.read_text(\"u.txt\").unwrap()}\")\n}\n").unwrap();
    for f in ["mem.sq", "text.sq"] {
        let o = common::siq_in(&dir, &["run", f]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{f}");
        assert!(!dir.join("target").exists(), "{f} was built");
    }
    assert!(std::fs::read_to_string(dir.join("t.txt")).is_ok());
}

/// A tool that holds the program to directories (`SIQ_FS_ROOTS`, `siq mcp`) keeps the interpreter, which is the one that checks each path, and so keeps its plain refusal.
#[test]
fn a_held_program_keeps_the_interpreter_and_its_refusal() {
    let pkg = package("run-native-held", "run_native");
    let o = common::siq_in_env(&pkg, &["run", "src/main.sq", "--", "."], "SIQ_FS_ROOTS", pkg.as_os_str());
    assert!(!pkg.join("target").exists());
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains("refused (root)"), "{all}");
}

/// A held program changes no mode of a name it may not write, though `fs.set_mode` opens the file only to read it.
#[test]
fn a_held_program_changes_no_mode_of_a_trusted_name() {
    let dir = common::scratch("run-native-held-mode");
    std::fs::write(dir.join("siq.toml"), "# kept\n").unwrap();
    std::fs::write(dir.join("data.txt"), "x").unwrap();
    std::fs::write(
        dir.join("m.sq"),
        "use std.fs\nuse std.io\nfn main()!io!fs{\nprint(\"data {fs.set_mode(\"data.txt\",420).is_ok()}\")\nlet _m=fs.set_mode(\"siq.toml\",0)\nprint(\"changed\")\n}\n",
    )
    .unwrap();
    // `siq mcp` hands both over with `/`.
    let root = dir.to_string_lossy().replace('\\', "/");
    let o = common::out_of(
        common::output_within(Command::new(common::siq()).current_dir(&dir).args(["run", "m.sq"]).env("SIQ_FS_ROOTS", &root).env("SIQ_FS_CWD", &root)).unwrap(),
    );
    assert!(o.stdout.contains("data true") && !o.stdout.contains("changed"), "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("refused (trust boundary)"), "{}", o.stderr);
}

/// The example `kvstore` runs from a clean directory: the one command a person types first.
#[test]
fn the_kvstore_example_runs_under_siq_run() {
    let pkg = package("run-native-kv", "../../examples/kvstore");
    let put = common::siq_in(&pkg, &["run", "--", "put", "a", "1"]);
    assert_eq!((put.status, put.stdout.trim(), put.stderr.as_str()), (0, "ok", ""));
    let get = common::siq_in(&pkg, &["run", "--", "get", "a"]);
    assert_eq!((get.status, get.stdout.trim(), get.stderr.as_str()), (0, "a = 1", ""));
    assert!(!pkg.join("target").exists());
}

/// `--ceiling` is checked before anything is built: a program over it is refused and nothing runs; one inside it runs natively.
#[test]
fn the_ceiling_is_checked_before_the_build() {
    let dir = common::scratch("run-native-ceiling");
    std::fs::write(dir.join("f.sq"), "use std.fs\nuse std.io\nfn main()!io!fs{\nlet f=fs.create(\"c.bin\").unwrap()\nlet _w=f.write(Bytes.of([1,2]))\nprint(\"{f.len().unwrap()}\")\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run", "f.sq", "--ceiling", "stdio"]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("refused (effects)"), "{}", o.stderr);
    assert!(!dir.join("c.bin").exists() && !dir.join("target").exists());
    let o = common::siq_in(&dir, &["run", "f.sq", "--ceiling", "stdio,fs"]);
    assert_eq!((o.status, o.stdout.trim(), o.stderr.as_str()), (0, "2", ""));
}

/// A program that opens a file in `fs.memory()` is built too, and prints what the interpreter printed before.
#[test]
fn a_memory_file_system_with_handles_prints_the_same() {
    let dir = common::scratch("run-native-memory-handles");
    std::fs::write(
        dir.join("mh.sq"),
        "use std.fs\nuse std.io\nfn main()!io!fs{\nwith fs=fs.memory(){\nlet f=fs.create(\"m.bin\").unwrap()\nlet _w=f.write(Bytes.of([1,2]))\nlet _c=f.close()\nprint(\"{fs.read_bytes(\"m.bin\").unwrap().to_list()}\")\n}\n}\n",
    )
    .unwrap();
    let o = common::siq_in(&dir, &["run", "mh.sq"]);
    assert_eq!((o.status, o.stdout.trim(), o.stderr.as_str()), (0, "[1, 2]", ""));
    assert!(!dir.join("m.bin").exists() && !dir.join("target").exists());
}

/// 9.675 (F-018 of the third review): whether `siq run` builds the program is told from the program as it is lowered, before the passes, so a pass list that inlines `proc.run` (`--opt=all`) does not
/// send a program that starts a process to the interpreter (which cannot start one). Every setting gives the answer of the plain run.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_pass_list_does_not_change_whether_a_program_is_built() {
    let dir = common::scratch("run-opt");
    let f = dir.join("p.sq");
    std::fs::write(&f, "use std.proc\nfn main(){\n  match proc.run(\"definitely-not-a-program-xyz\", []){\n    ok(s)=>print(\"ok {s}\")\n    err(e)=>print(\"err {e}\")\n  }\n}\n").unwrap();
    let g = dir.join("q.sq");
    std::fs::write(&g, "use std.fs\nfn main(){\n  match fs.open(\"nothing-here.txt\"){\n    ok(_)=>print(\"opened\")\n    err(e)=>print(\"err {e}\")\n  }\n}\n").unwrap();
    for file in [&f, &g] {
        let name = file.to_str().unwrap();
        let plain = common::siq_in(&dir, &["run", name]);
        assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
        assert!(!plain.stdout.contains("needs a native build") && !plain.stderr.contains("needs a native build"), "{}{}", plain.stdout, plain.stderr);
        for opt in ["--no-opt", "--opt=all", "--opt=inline", "--opt=dce,inline", "--opt=fold,params,branch,cfg", "--opt=inline,sroa,loop,pure,memo", "--opt=fold", "--opt=params", "--opt=branch", "--opt=cfg", "--opt=dce", "--opt=sroa", "--opt=loop", "--opt=pure", "--opt=memo"] {
            let o = common::siq_in(&dir, &["run", opt, name]);
            assert_eq!((o.status, &o.stdout), (plain.status, &plain.stdout), "{opt} {name}: {}", o.stderr);
        }
    }
}
