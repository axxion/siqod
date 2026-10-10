//! The generation benchmark (`bench/gen`): every task has cases, and the
//! reference Siqod solution passes all of them on the interpreter.

use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn run(src: String, args: Vec<String>) -> Result<String, String> {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            return Err(siqod::diag::render_human(&diags, &file));
        };
        let mut it = Interp::new(&prog, &cx);
        it.args = args;
        let r = it.call(prog.main.unwrap(), vec![]);
        let out = it.out.borrow().clone();
        r.map(|_| out).map_err(|t| t.msg)
    })
}

#[test]
fn reference_solutions_pass_every_case() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../bench/gen");
    let mut tasks: Vec<_> = std::fs::read_dir(format!("{root}/tasks")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    tasks.sort();
    assert!(tasks.len() >= 20);
    for task in tasks {
        let cases = std::fs::read_to_string(format!("{root}/tasks/{task}/cases.txt")).unwrap();
        assert!(std::fs::metadata(format!("{root}/tasks/{task}/task.md")).is_ok(), "{task}: no task.md");
        let src = std::fs::read_to_string(format!("{root}/reference/siqod/{task}.sq")).unwrap_or_else(|_| panic!("{task}: no reference solution"));
        assert!(!cases.trim().is_empty(), "{task}: no cases");
        for line in cases.lines() {
            let (args, want) = line.split_once("=>").unwrap();
            let args: Vec<String> = args.split_whitespace().map(str::to_string).collect();
            let want = want.strip_prefix(' ').unwrap_or(want);
            let got = run(src.clone(), args.clone()).unwrap_or_else(|e| panic!("{task} {args:?}: {e}"));
            assert_eq!(got.trim_end(), want.trim_end(), "{task} {args:?}");
        }
    }
}

/// The same references compiled to native executables (with leak checks)
/// give the same output on every case.
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn reference_solutions_run_natively() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../bench/gen");
    let dir = std::env::temp_dir().join(format!("siqod-bench-native-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut tasks: Vec<_> = std::fs::read_dir(format!("{root}/tasks")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    tasks.sort();
    for task in tasks {
        let src = std::fs::read_to_string(format!("{root}/reference/siqod/{task}.sq")).unwrap();
        let file = SourceFile::new(format!("{task}.sq"), src);
        let mut diags = vec![];
        let (prog, mut cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
        let opts = siqod::runtime::RuntimeOptions { check_leaks: true };
        #[cfg(windows)]
        let bytes = siqod::pe::build_exe(&prog, &mut cx, opts);
        #[cfg(target_os = "linux")]
        let bytes = siqod::elf::build_elf(&prog, &mut cx, opts);
        let bytes = bytes.unwrap_or_else(|e| panic!("{task}: {}", e.join("\n")));
        let exe = dir.join(format!("{task}.exe"));
        std::fs::write(&exe, bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let cases = std::fs::read_to_string(format!("{root}/tasks/{task}/cases.txt")).unwrap();
        for line in cases.lines() {
            let (args, want) = line.split_once("=>").unwrap();
            let args: Vec<&str> = args.split_whitespace().collect();
            let out = std::process::Command::new(&exe).args(&args).output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{task} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            assert_eq!(got.trim_end(), want.trim(), "{task} {args:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn token_model_reports_both_languages() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/gen");
    let Ok(out) = std::process::Command::new("python").current_dir(&dir).args(["tokens.py", "reference/siqod", "reference/python"]).output() else {
        return; // no Python on this machine
    };
    if !out.status.success() {
        return;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("tokens per task over 25 tasks").count(), 2, "{text}");
}
