//! `--target wasm`: WebAssembly modules for WASI preview 1. Every program of the repository's test
//! corpus that the module can hold is built; when a WASI runtime is installed (`wasmtime` or `node` on the path,
//! or the command in `SIQOD_WASMTIME`) each module runs and must print what the interpreter prints
//! (and trap where it traps, with status 101), without leaks. Without a runtime that part is skipped.
//! Programs that need what the module does not have (sockets, files, C functions, raw memory) are
//! refused with E0218.

use std::path::{Path, PathBuf};
use std::process::Command;

use siqod::codegen::Target;
use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = vec![];
    for dir in ["lib", "heap", "opt", "opt_traps", "cli/run", "comptime"] {
        let mut here: Vec<PathBuf> = std::fs::read_dir(root.join(dir)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
        here.sort();
        files.extend(here);
    }
    files
}

fn module(name: &str, src: &str) -> Option<Result<Vec<u8>, Vec<String>>> {
    let file = SourceFile::new(name, src);
    let mut diags = vec![];
    let (prog, mut cx) = driver::build(&file, &mut diags, Options::default())?;
    prog.main?;
    Some(siqod::codegen::executable(&prog, &mut cx, Target::Wasm, siqod::runtime::RuntimeOptions { check_leaks: true, debug: false }))
}

/// The interpreter's output and its error, if the program failed.
fn interpret(name: String, src: String) -> (String, Option<String>) {
    driver::with_big_stack(move || {
        let file = SourceFile::new(name, &src);
        let mut diags = vec![];
        let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
        let mut it = Interp::new(&prog, &cx);
        let r = it.call(prog.main.unwrap(), vec![]);
        let out = it.out.borrow().clone();
        (out, r.err().map(|e| format!("{e:?}")))
    })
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
    let text = siqod::diag::explain("E0218").unwrap();
    assert!(text.contains("--target wasm") && text.contains("std.net"), "{text}");
}

#[test]
fn modules_run_like_the_interpreter() {
    let Some(cmd) = runtime() else {
        eprintln!("skipped: no WASI runtime (install wasmtime or set SIQOD_WASMTIME)");
        return;
    };
    let dir = std::env::temp_dir().join(format!("siqod-wasm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut ran = 0;
    let mut failures = vec![];
    for path in corpus() {
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(Ok(bytes)) = module(&name, &src) else { continue };
        let file = dir.join(name.replace(".sq", ".wasm"));
        std::fs::write(&file, &bytes).unwrap();
        let (want, failed) = interpret(name.clone(), src.clone());
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&file).output().unwrap();
        let (code, got, err) = (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&out.stderr).into_owned());
        ran += 1;
        let ok = match &failed {
            None => code == 0 && got == want,
            // The runtime stops a recursion that is too deep with its own trap.
            Some(e) if e.contains("stack overflow") => code != 0,
            // Natively and here a failing task ends the program, where the interpreter may print more.
            Some(_) => code == 101 && want.starts_with(&got) && err.starts_with("error: "),
        };
        if !ok {
            failures.push(format!("{name}: status {code}, interpreter {failed:?}\n--- want\n{want}--- got\n{got}--- stderr\n{err}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{} of {ran} differ:\n{}", failures.len(), failures.join("\n"));
    assert!(ran >= 140, "{ran} modules ran");
}
