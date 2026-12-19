//! `--target wasm`: WebAssembly modules for WASI preview 1. Every program of the repository's test
//! corpus that the module can hold is built; when a WASI runtime is installed (`wasmtime` or `node` on the path,
//! or the command in `SIQOD_WASMTIME`) each module runs and must print what the interpreter prints
//! (and trap where it traps, with status 101), without leaks. Without a runtime that part is skipped.
//! Programs that need what the module does not have (sockets, files, C functions, raw memory) are
//! refused with E0218. The modules are built by the compiler under test (`siq build --target wasm`).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = vec![];
    for dir in ["lib", "heap", "opt", "opt_traps", "cli/run", "comptime"] {
        let mut here: Vec<PathBuf> = std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
        here.sort();
        files.extend(here);
    }
    // `lib/regex_kernel.sq` prints whether the interpreter's regex kernel is on (`kernel 1` there, `kernel 0` on `wasm` and natively: they have none), so
    // it differs from the interpreter on that first line by design; `tests/regex_kernel.rs` (`the_same_digest_on_wasm`) runs it on `wasm` and compares the rest.
    files.retain(|p| p.file_name().is_none_or(|n| n != "regex_kernel.sq"));
    files
}

/// `siq build NAME --target wasm --check-leaks`: the module, or the errors of the backend (`error[E0218]: ...`);
/// `None` for a program that does not check or has no `main`.
fn module(name: &str, src: &str) -> Option<Result<Vec<u8>, Vec<String>>> {
    common::build_target(name, src, "wasm", true)
}

/// The interpreter's output (`siq run`) and the message of its trap, if the program failed.
fn interpret(name: String, src: String) -> (String, Option<String>) {
    let (out, failed, _) = interpret_status(name, src);
    (out, failed)
}

/// `interpret` with the exit status of the run as well: the value of a `fn main() -> Int` modulo 256 (9.531), 101 after a trap.
fn interpret_status(name: String, src: String) -> (String, Option<String>, i32) {
    let dir = common::program(&name, &src);
    let o = common::siq_in(&dir, &["run", &name]);
    let _ = std::fs::remove_dir_all(&dir);
    let failed = (o.status != 0).then(|| common::trap_message(&o.stderr));
    (o.stdout, failed, o.status)
}

/// Whether `main` of the source returns an `Int` (9.531: the value is the exit status, modulo 256).
fn main_returns_int(src: &str) -> bool {
    src.lines().any(|l| l.starts_with("fn main(") && l.contains("-> Int"))
}

/// The command that runs a module (the module's path follows it), if there is one: `SIQOD_WASMTIME`,
/// `wasmtime` (deep recursion needs more than its default 512 KiB of wasm stack), or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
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

/// Modules are what the format says: the header, then sections in order with their sizes.
fn well_formed(bytes: &[u8]) -> bool {
    if bytes.len() < 8 || bytes[..8] != [0, 0x61, 0x73, 0x6D, 1, 0, 0, 0] {
        return false;
    }
    let mut at = 8;
    let mut last = 0;
    while at < bytes.len() {
        let id = bytes[at];
        at += 1;
        let (mut size, mut shift) = (0usize, 0);
        loop {
            let b = bytes[at];
            at += 1;
            size |= ((b & 0x7F) as usize) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                break;
            }
        }
        if id != 0 && id <= last {
            return false;
        }
        if id != 0 {
            last = id;
        }
        at += size;
    }
    at == bytes.len()
}

#[test]
fn the_corpus_builds_or_is_refused_with_e0218() {
    let (mut built, mut refused) = (0, 0);
    for path in corpus() {
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        match module(&name, &src) {
            None => {}
            Some(Ok(bytes)) => {
                assert!(well_formed(&bytes), "{name}: a malformed module");
                built += 1;
            }
            Some(Err(e)) => {
                assert!(e.len() == 1 && e[0].starts_with("error[E0218]: "), "{name}: {e:?}");
                refused += 1;
            }
        }
    }
    assert!(built >= 140, "{built} modules built");
    assert!(refused >= 15, "{refused} programs refused");
}

/// `comptime embed` (5.6c3) in a module: the files are data of the module, which reads no file when it runs.
#[test]
fn embedded_files_are_in_the_module() {
    let dir = common::scratch("embed-wasm");
    let module = dir.join("embed.wasm");
    let o = common::siq_in(&common::root(), &["build", "compiler/tests/embed/main.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let bytes = std::fs::read(&module).unwrap();
    let data = std::fs::read(common::root().join("compiler/tests/embed/data/all.bin")).unwrap();
    assert!(bytes.windows(data.len()).any(|w| w == data.as_slice()), "the file is not in the module");
    if let Some(cmd) = runtime() {
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), include_str!("embed/main.out").replace("\r\n", "\n"), "{}", String::from_utf8_lossy(&out.stderr));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_the_module_cannot_have_is_e0218() {
    let cases = [
        ("use std.net\nlet c = net.connect(\"localhost\", 80)\nprint(c.is_ok())\n", "`std.net`"),
        ("use std.fs\nprint(fs.exists(\"x\"))\n", "`std.fs` (files)"),
        ("extern \"c\" {\n    fn abs(x: I32) -> I32\n}\nfn main() !unsafe !ffi !io {\n    print(unsafe { abs(-3) })\n}\n", "C functions"),
    ];
    for (src, what) in cases {
        let e = module("t.sq", src).unwrap().unwrap_err();
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].starts_with("error[E0218]: ") && e[0].contains(what) && e[0].contains("siq explain E0218"), "{e:?}");
    }
    let text = common::siq_in(&common::root(), &["explain", "E0218"]).stdout;
    assert!(text.contains("--target wasm") && text.contains("std.net"), "{text}");
}

#[test]
fn modules_run_like_the_interpreter() {
    let Some(cmd) = runtime() else {
        eprintln!("skipped: no WASI runtime (install wasmtime or set SIQOD_WASMTIME)");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-wasm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The programs are independent (a file each): eight at a time, the failures reported in the order of the programs.
    let results = common::parallel(&corpus(), |path| {
        let src = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(Ok(bytes)) = module(&name, &src) else { return None };
        let file = dir.join(name.replace(".sq", ".wasm"));
        std::fs::write(&file, &bytes).unwrap();
        let (want, failed, status) = interpret_status(name.clone(), src.clone());
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&file).output().unwrap();
        let (code, got, err) = (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&out.stderr).into_owned());
        let ok = match &failed {
            None => code == 0 && got == want,
            // `fn main() -> Int` (9.531): the status of the run is the value modulo 256, and the module ends with the same one (no trap message).
            // wasmtime 25 refuses `proc_exit` with 126 or more ("exit with invalid exit status outside of [0..126)", its own status 1): the host cannot show those, the module asked for the right one.
            Some(e) if e.is_empty() && main_returns_int(&src) && status >= 126 && err.contains("invalid exit status") => code == 1 && got == want,
            Some(e) if e.is_empty() && main_returns_int(&src) => code == status && (1..256).contains(&status) && got == want && err.is_empty(),
            // The runtime stops a recursion that is too deep with its own trap.
            Some(e) if e.contains("stack overflow") => code != 0,
            // Natively and here a failing task ends the program, where the interpreter may print more.
            Some(_) => code == 101 && want.starts_with(&got) && err.starts_with("error: "),
        };
        Some(if ok { None } else { Some(format!("{name}: status {code}, interpreter {failed:?}\n--- want\n{want}--- got\n{got}--- stderr\n{err}")) })
    });
    let ran = results.iter().flatten().count();
    let failures: Vec<String> = results.into_iter().flatten().flatten().collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{} of {ran} differ:\n{}", failures.len(), failures.join("\n"));
    assert!(ran >= 140, "{ran} modules ran");
}

/// 9.531: `fn main() -> Int` ends the module with the value as the exit status, modulo 256 (300 is 44, -1 is 255), as it does
/// on the interpreter: what the corpus test compares is not left to the interpreter alone.
#[test]
fn main_returning_an_int_is_the_exit_status_of_the_module() {
    let Some(cmd) = runtime() else {
        eprintln!("skipped: no WASI runtime (install wasmtime or set SIQOD_WASMTIME)");
        return;
    };
    let dir = common::scratch("main-int-wasm");
    for (value, status) in [("0", 0), ("7", 7), ("255", 255), ("256", 0), ("300", 44), ("-1", 255), ("1000 * 1000 + 5", 69)] {
        let src = format!("fn main() -> Int {{\n    print(\"ran\")\n    {value}\n}}\n");
        let bytes = module("main_int.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
        let file = dir.join("main_int.wasm");
        std::fs::write(&file, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&file).output().unwrap();
        let refused = status >= 126 && String::from_utf8_lossy(&out.stderr).contains("invalid exit status");
        assert_eq!(out.status.code(), Some(if refused { 1 } else { status }), "main returning {value}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "ran\n");
        let (_, _, interpreted) = interpret_status("main_int.sq".to_string(), src);
        assert_eq!(interpreted, status, "the interpreter, main returning {value}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Standard input in a module (WASI `fd_read`): the lines and the rest of the input, `io.write` without a newline, and
/// the status 1 of a `main` that returns an `err` (`proc_exit`).
#[test]
fn standard_input_in_a_module() {
    let Some(cmd) = runtime() else {
        eprintln!("skipped: no WASI runtime (install wasmtime or set SIQOD_WASMTIME)");
        return;
    };
    let src = include_str!("lib/io_stdin.sq").replace("\r\n", "\n");
    let bytes = module("io_stdin.sq", &src).unwrap().unwrap();
    let dir = common::tmp_base().join(format!("siqod-wasm-stdin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("io_stdin.wasm");
    std::fs::write(&file, &bytes).unwrap();
    for (input, status, out) in [
        (&b"Ada\r\n3\n1\n2\n4\nx\ny"[..], 1, "name? hello Ada\nsum 7\n2 more: [\"x\", \"y\"]\nend none 0\n"),
        (&b"Bob\n1\n2"[..], 0, "name? hello Bob\nsum 2\n0 more: []\nend none 0\n"),
        (&b""[..], 0, "name? hello nobody\nsum 0\n0 more: []\nend none 0\n"),
    ] {
        let o = common::output_within_input(Command::new(&cmd[0]).args(&cmd[1..]).arg(&file), Some(input)).unwrap();
        assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n").as_str()), (Some(status), out), "{}", String::from_utf8_lossy(&o.stderr));
        if status == 1 {
            assert!(String::from_utf8_lossy(&o.stderr).contains("error: total 7 is too big"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 6.1n: closures with many captures (packed in one tuple), the bare variants inside `ok(..)`, the escapes and a closure that
/// never ends: the first-try program of the item builds as a module and, with a runtime, prints what the interpreter prints.
#[test]
fn the_6_1n_first_try_program_runs_on_wasm() {
    let src = include_str!("first_try/guesses_6_1n.sq").replace("\r\n", "\n");
    let want = include_str!("first_try/guesses_6_1n.out").replace("\r\n", "\n");
    let bytes = module("guesses_6_1n.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("first-try-6-1n-wasm");
        let path = dir.join("guesses_6_1n.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1o: a `Char` and a one-character text, names bound again, `Map` and `OrdMap` fields of a `Json` struct, `Bool`
/// comparators and the data-parallel methods of `List`: the first-try program of the item builds as a module and, with a
/// runtime, prints what the interpreter prints.
#[test]
fn the_6_1o_first_try_program_runs_on_wasm() {
    let src = include_str!("first_try/guesses_6_1o.sq").replace("
", "
");
    let want = include_str!("first_try/guesses_6_1o.out").replace("
", "
");
    let bytes = module("guesses_6_1o.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("first-try-6-1o-wasm");
        let path = dir.join("guesses_6_1o.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("
", "
"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1p: the combinators of `Opt` and `Res`, `sorted_by`, a function named `asm` and types named like traits of the
/// prelude: the first-try program of the item builds as a module and, with a runtime, prints what the interpreter prints.
#[test]
fn the_6_1p_first_try_program_runs_on_wasm() {
    let src = include_str!("first_try/guesses_6_1p.sq").replace("\r\n", "\n");
    let want = include_str!("first_try/guesses_6_1p.out").replace("\r\n", "\n");
    let bytes = module("guesses_6_1p.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("first-try-6-1p-wasm");
        let path = dir.join("guesses_6_1p.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1q: `lines()` and the escapes of a writer of its own: the first-try program of the item builds as a module and, with a
/// runtime, prints what the interpreter prints.
#[test]
fn the_6_1q_first_try_program_runs_on_wasm() {
    let src = include_str!("first_try/guesses_6_1q.sq").replace("\r\n", "\n");
    let want = include_str!("first_try/guesses_6_1q.out").replace("\r\n", "\n");
    let bytes = module("guesses_6_1q.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("first-try-6-1q-wasm");
        let path = dir.join("guesses_6_1q.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1r: integer literals as floats, locals named `todo` and functions named like the helpers of the library: the first-try program of the item builds as a module and, with a
/// runtime, prints what the interpreter prints.
#[test]
fn the_6_1r_first_try_program_runs_on_wasm() {
    let src = include_str!("first_try/guesses_6_1r.sq").replace("\r\n", "\n");
    let want = include_str!("first_try/guesses_6_1r.out").replace("\r\n", "\n");
    let bytes = module("guesses_6_1r.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("first-try-6-1r-wasm");
        let path = dir.join("guesses_6_1r.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1s: statements that sort the variable, `keys().sort()`, variants named `Neg` and `Show`, `?` into a `Str`, `Json` without `@derive` and `n.to[Str]()`: the first-try
/// program of the item builds as a module and, with a runtime, prints what the interpreter prints.
#[test]
fn the_6_1s_first_try_program_runs_on_wasm() {
    let src = include_str!("first_try/guesses_6_1s.sq").replace("\r\n", "\n");
    let want = include_str!("first_try/guesses_6_1s.out").replace("\r\n", "\n");
    let bytes = module("guesses_6_1s.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("first-try-6-1s-wasm");
        let path = dir.join("guesses_6_1s.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1r: integer literals as floats in constants, `requires`, patterns and `comptime`: the first-try program of the item builds as a module and, with a
/// runtime, prints what the interpreter prints.
#[test]
fn the_6_1r_float_literals_run_on_wasm() {
    let src = include_str!("first_try/floats_6_1r.sq").replace("\r\n", "\n");
    let want = include_str!("first_try/floats_6_1r.out").replace("\r\n", "\n");
    let bytes = module("floats_6_1r.sq", &src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    if let Some(cmd) = runtime() {
        let dir = common::scratch("floats-6-1r-wasm");
        let path = dir.join("floats_6_1r.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.8d: `split`, `find`, `contains` and `replace` (and `Bytes.find`) use SIMD vectors of 16 bytes natively; a module has
/// none, so the library's loop of bytes is compiled for it. Both give the same results, on texts longer than 16 bytes with
/// the part at the start, in the middle, across a block of 16 and at the very end, and on what is absent.
#[test]
fn text_search_builds_for_wasm_and_agrees_with_the_interpreter() {
    let src = r#"fn main() {
    let text = "the quick brown fox jumps over the lazy dog; the end of the line, the end"
    print("{text.find("the").unwrap_or(-1)} {text.find("end").unwrap_or(-1)} {text.find("dog").unwrap_or(-1)} {text.find("cat").unwrap_or(-1)}")
    print("{text.find("end of the line").unwrap_or(-1)} {text.find("the end").unwrap_or(-1)} {text.find("e").unwrap_or(-1)} {text.find("").unwrap_or(-1)}")
    print("{text.contains("lazy")} {text.contains("lazy cat")} {text.contains("t")} {text.contains("end")}")
    print("{text.split("the").len()} {text.split("; ").len()} {text.split("zzz").len()} {text.split(" ").len()}")
    print("{text.split("the").join("|")}")
    print(text.replace("the", "THE"))
    print(text.replace("o", "00"))
    print("{"".find("a").is_none()} {"a".find("a").unwrap_or(-1)} {"ab".split("b").len()} {"aaaa".replace("aa", "b")}")
    let long = "0123456789".repeat(40) + "needle" + "0123456789".repeat(3)
    print("{long.find("needle").unwrap_or(-1)} {long.find("9012").unwrap_or(-1)} {long.contains("89needle01")} {long.split("needle").len()}")
    let bytes = long.to_bytes()
    print("{bytes.find(Bytes.of([110, 101, 101]), 0).unwrap_or(-1)} {bytes.find(Bytes.of([57, 48]), 100).unwrap_or(-1)} {bytes.find(Bytes.of([1, 2]), 0).is_none()}")
    print("{text.find("é").is_none()} {"héllo wörld, héllo again, wörld".split("wörld").len()} {"héllo wörld, héllo again".replace("héllo", "x")}")
}
"#;
    let bytes = module("search.sq", src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&bytes));
    let (want, failed) = interpret("search.sq".to_string(), src.to_string());
    assert!(failed.is_none(), "{failed:?}");
    assert!(want.lines().count() >= 10, "{want}");
    // natively as well: the same text
    let exe = common::build_exe("search_native", src, &[]).unwrap();
    let native = common::run_exe(&exe, &[]);
    assert_eq!(String::from_utf8_lossy(&native.stdout).replace("\r\n", "\n"), want, "native differs from the interpreter");
    if let Some(cmd) = runtime() {
        let dir = common::scratch("search-wasm");
        let path = dir.join("search.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// The most locals any function body of a module declares (the code section: for each body its size, then groups of `count type`).
fn most_locals(bytes: &[u8]) -> usize {
    fn leb(bytes: &[u8], at: &mut usize) -> usize {
        let (mut v, mut shift) = (0usize, 0);
        loop {
            let b = bytes[*at];
            *at += 1;
            v |= ((b & 0x7F) as usize) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                return v;
            }
        }
    }
    let mut at = 8;
    let mut most = 0;
    while at < bytes.len() {
        let id = bytes[at];
        at += 1;
        let size = leb(bytes, &mut at);
        if id == 10 {
            let end = at + size;
            let n = leb(bytes, &mut at);
            for _ in 0..n {
                let body = leb(bytes, &mut at);
                let next = at + body;
                let groups = leb(bytes, &mut at);
                let mut total = 0;
                for _ in 0..groups {
                    total += leb(bytes, &mut at);
                    at += 1;
                }
                most = most.max(total);
                at = next;
            }
            at = end;
        } else {
            at += size;
        }
    }
    most
}

/// 9.419: a local for every value made the `main` of `compound_once.sq` (639 lines, the calls inlined) a function of 20,260 locals, and the
/// compiler of a browser pays for each local at every join of the code (the page of the web suite never finished; node took 4.4 seconds to run
/// the module and 0.5 now). Values whose live ranges do not touch share a local: the module has to stay under 3,000 (886 when this was
/// written) and run like the interpreter, and so does a loop that swaps what it carries and passes floats and integers through the same joins.
#[test]
fn values_that_are_not_live_together_share_a_local() {
    let src = include_str!("lib/compound_once.sq");
    let big = module("compound_once.sq", src).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&big));
    let most = most_locals(&big);
    assert!(most < 3000, "{most} locals in one function");
    let swaps = r#"fn mix(n: Int) -> (Int, Float, Int, Float) {
    var a = 1
    var b = 2
    var x = 0.5
    var y = 1.5
    for i in 0..n {
        let t = a
        a = b + i
        b = t * 3 % 1000003
        let u = x
        x = y + 0.25
        y = u * 1.5
        if i % 3 == 0 {
            let s = a
            a = b
            b = s
        }
    }
    (a, x, b, y)
}

fn main() {
    let r = mix(40)
    print("{r.0} {r.1} {r.2} {r.3}")
    let q = mix(7)
    print("{q.0} {q.1} {q.2} {q.3}")
}
"#;
    let small = module("swaps.sq", swaps).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(well_formed(&small));
    let (want_small, failed) = interpret("swaps.sq".to_string(), swaps.to_string());
    assert!(failed.is_none(), "{failed:?}");
    assert_eq!(want_small.lines().count(), 2, "{want_small}");
    if let Some(cmd) = runtime() {
        let want_big = interpret("compound_once.sq".to_string(), src.to_string()).0;
        for (name, wasm, want) in [("share-compound", &big, want_big), ("share-swaps", &small, want_small)] {
            let dir = common::scratch(name);
            let path = dir.join("m.wasm");
            std::fs::write(&path, wasm).unwrap();
            let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{name}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

/// The names a module exports (section 7 of the binary format).
fn export_names(bytes: &[u8]) -> Vec<String> {
    fn leb(b: &[u8], at: &mut usize) -> usize {
        let (mut n, mut shift) = (0usize, 0);
        loop {
            let x = b[*at];
            *at += 1;
            n |= ((x & 0x7F) as usize) << shift;
            shift += 7;
            if x & 0x80 == 0 {
                return n;
            }
        }
    }
    let mut at = 8;
    while at < bytes.len() {
        let id = bytes[at];
        at += 1;
        let size = leb(bytes, &mut at);
        if id == 7 {
            let mut p = at;
            let count = leb(bytes, &mut p);
            let mut names = vec![];
            for _ in 0..count {
                let n = leb(bytes, &mut p);
                names.push(String::from_utf8_lossy(&bytes[p..p + n]).into_owned());
                p += n + 1;
                leb(bytes, &mut p);
            }
            return names;
        }
        at += size;
    }
    vec![]
}

/// 9.565: a function with `@export(host)` (or `@export(c)`) is an export of the module, for any host: integers, `Float`, `Bool`, `Char`
/// and, through `siq_alloc` and `siq_release`, `Str` and `Bytes`. The module of `tests/wasm_export/kit.sq` is called from a host with no
/// Siqod library (`tests/wasm_export.mjs`: stubs for WASI, the calls a page would make); the heap is the same after 2,000 calls.
#[test]
fn exported_functions_are_called_by_a_host() {
    let dir = common::scratch("wasm-export");
    let file = dir.join("kit.wasm");
    let o = common::siq_in(&common::root(), &["build", "compiler/tests/wasm_export/kit.sq", "--target", "wasm", "-o", &file.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let bytes = std::fs::read(&file).unwrap();
    assert!(well_formed(&bytes));
    let mut names = export_names(&bytes);
    names.sort();
    let want = ["_start", "add3", "echo_len", "halve_checked", "is_big", "kit_version", "memory", "mix", "next_char", "reverse", "shout", "siq_alloc", "siq_release", "total"];
    assert_eq!(names, want);
    // A program that exports nothing keeps `memory` and `_start` only, and one without text has no `siq_alloc`.
    let plain = module("plain.sq", "fn main() {}\n").unwrap().unwrap();
    assert_eq!(export_names(&plain), ["memory", "_start"]);
    let nums = module("nums.sq", "@export(host)\npub fn twice(x: Int) -> Int {\n    x * 2\n}\nfn main() {}\n").unwrap().unwrap();
    assert_eq!(export_names(&nums), ["memory", "_start", "twice"]);
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_export.mjs");
        let out = Command::new("node").arg("--no-warnings").arg(script).arg(&file).output().unwrap();
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
        assert!(out.status.success(), "{stdout}{stderr}");
        let line = stdout.lines().last().unwrap_or("");
        for part in [
            "\"version\":\"b1\"",
            "\"add3\":[\"b6\",\"b0\",\"b9223372036854775807\",\"b-9223372036854775808\"]",
            "\"mix\":[8.5,1.5,254.5]",
            "\"big\":[\"b0\",\"b1\",\"b0\"]",
            "\"next\":[\"b98\",\"b128513\"]",
            "\"len\":[\"b0\",\"b5\",\"b7\"]",
            "\"shout\":[\"!\",\"HELLO!\",\"H\u{e9}LLO \u{1F600}!\"]",
            "\"total\":\"b256\"",
            "\"reverse\":[250,3,2,1]",
            "\"leaked_blocks\":0",
            "\"trap\":\"trap 101\"",
            "\"half\":\"b4\"",
        ] {
            assert!(line.contains(part), "missing {part} in {line}");
        }
    } else {
        eprintln!("node part skipped: no node on the path");
    }
}

/// 9.565: what a module cannot export is refused, never dropped (`E0527`): at `check` for the declaration (a list, a `mut` parameter,
/// a generic function; recorded in `tests/diag/e0527_export_types.sq`), at the build of the module for what only the target knows (an
/// `@export(c)` function with a `Ptr`, a name the module already has, two exports of one name).
#[test]
fn what_a_module_cannot_export_is_e0527() {
    let cases = [
        ("@export(c)\npub fn cmp(a: Ptr[U8], n: Int) -> Int {\n    n\n}\nfn main() {}\n", "parameter of type `Ptr[U8]`"),
        ("@export(host)\npub fn memory(a: Int) -> Int {\n    a\n}\nfn main() {}\n", "the export name `memory` is taken"),
        ("@export(host)\npub fn siq_alloc(a: Int) -> Int {\n    a\n}\n@export(host)\npub fn shout(s: Str) -> Str {\n    s\n}\nfn main() {}\n", "the export name `siq_alloc` is taken"),
    ];
    for (src, what) in cases {
        let e = module("t.sq", src).expect("it checks").unwrap_err();
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].starts_with("error[E0527]: ") && e[0].contains(what) && e[0].contains("siq explain E0527"), "{e:?}");
    }
    let text = common::siq_in(&common::root(), &["explain", "E0527"]).stdout;
    assert!(text.contains("siq_alloc") && text.contains("Fix:"), "{text}");
    // The same declaration is checked by `siq check` with no target.
    let dir = common::program("bad.sq", "@export(host)\npub fn f(xs: List[Int]) -> Int {\n    xs.len()\n}\nfn main() {}\n");
    let o = common::siq_in(&dir, &["check", "bad.sq"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("error[E0527]") && o.stderr.contains("`List[Int]`"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.565: an exported function keeps its effect rules: `!noalloc` still refuses an allocation, and a program the module cannot hold
/// (`std.fs`) is still `E0218` when the export reaches it.
#[test]
fn exports_keep_the_effect_rules() {
    let dir = common::program("n.sq", "@export(host)\npub fn f(x: Int) -> Int !noalloc {\n    [x].len()\n}\nfn main() {}\n");
    let o = common::siq_in(&dir, &["build", "n.sq", "--target", "wasm", "-o", "n.wasm"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("E0511"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let e = module("t.sq", "use std.fs\n@export(host)\npub fn has(p: Str) -> Bool !fs {\n    fs.exists(p)\n}\nfn main() {}\n").expect("it checks").unwrap_err();
    assert!(e.len() == 1 && e[0].starts_with("error[E0218]: "), "{e:?}");
}

/// 9.791: a module carries what its program reaches. `task.host_drive` (the page's entry into the scheduler) is a root only
/// for a program that starts `main` through the page's scheduler; it was a root of every program that links `std.task`, and
/// the whole scheduler (about 200 KB) joined as soon as a program read its arguments. The ceilings sit a little above the
/// sizes measured (8.5 KB and 13.7 KB); a program that has no use for the scheduler must not export `host_drive`.
#[test]
fn a_module_does_not_carry_the_scheduler_it_never_starts() {
    let hello = "fn main() !stdio {\n    print(\"hi\")\n}\n";
    let bytes = common::build_target("hello.sq", hello, "wasm", false).expect("it checks").expect("it builds");
    assert!(bytes.len() < 10_000, "hello is {} bytes", bytes.len());
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/ai-written/reverse_complement.sq")).unwrap().replace("\r\n", "\n");
    let bytes = common::build_target("reverse_complement.sq", &src, "wasm", false).expect("it checks").expect("it builds");
    assert!(bytes.len() < 20_000, "reverse_complement is {} bytes (it was 219,815 with the scheduler)", bytes.len());
    assert!(!export_names(&bytes).iter().any(|n| n == "host_drive"), "{:?}", export_names(&bytes));
}
