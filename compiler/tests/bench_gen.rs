//! The generation benchmark (`bench/gen`): every task has cases, and the
//! reference Siqod solution passes all of them on the interpreter.

mod common;

/// `siq run` of the reference with the arguments: what it printed, or why it failed.
fn run(src: String, args: Vec<String>) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let dir = common::program("t.sq", &src);
    let mut all = vec!["run", "t.sq"];
    if !args.is_empty() {
        all.push("--");
        all.extend_from_slice(&args);
    }
    let o = common::siq_in(&dir, &all);
    let _ = std::fs::remove_dir_all(&dir);
    if o.status == 0 { Ok(o.stdout) } else { Err(format!("status {}\n{}", o.status, o.stderr)) }
}

#[test]
fn reference_solutions_pass_every_case() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../bench/gen");
    let mut tasks: Vec<_> = std::fs::read_dir(format!("{root}/tasks")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    tasks.sort();
    assert!(tasks.len() >= 20);
    // The tasks are independent: eight at a time.
    common::parallel(&tasks, |task| {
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
    });
}

/// The same references compiled to native executables (with leak checks)
/// give the same output on every case.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn reference_solutions_run_natively() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../bench/gen");
    let mut tasks: Vec<_> = std::fs::read_dir(format!("{root}/tasks")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    tasks.sort();
    // The tasks are independent (each builds in a directory of its own): eight at a time.
    common::parallel(&tasks, |task| {
        let src = std::fs::read_to_string(format!("{root}/reference/siqod/{task}.sq")).unwrap();
        let exe = common::build_exe(task, &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{task}: {e}"));
        let cases = std::fs::read_to_string(format!("{root}/tasks/{task}/cases.txt")).unwrap();
        for line in cases.lines() {
            let (args, want) = line.split_once("=>").unwrap();
            let args: Vec<&str> = args.split_whitespace().collect();
            let out = common::run_exe(&exe, &args);
            assert_eq!(out.status.code(), Some(0), "{task} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            assert_eq!(got.trim_end(), want.trim(), "{task} {args:?}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    });
}

#[test]
fn token_model_reports_both_languages() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/gen");
    let run = |python: &str| std::process::Command::new(python).current_dir(&dir).args(["tokens.py", "reference/siqod", "reference/python"]).output().ok();
    let Some(out) = ["python3", "python"].into_iter().filter_map(run).find(|o| o.status.success()) else {
        eprintln!("skipped: no Python that runs tokens.py");
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("tokens per task over 25 tasks").count(), 2, "{text}");
}

/// 6.1r: the reference solutions of the large set (`bench/gen/eval61_large/*/ref/siqod`, packages of several modules) check with no
/// diagnostic and build natively: what the checker accepts, the compiler builds.
#[test]
fn large_references_check_and_build_natively() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/gen/eval61_large");
    // A package (`siq.toml`, `src/`) or one `main.sq`.
    let mut tasks: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().path().join("ref/siqod")).filter(|p| p.join("siq.toml").is_file() || p.join("main.sq").is_file()).collect();
    tasks.sort();
    assert!(tasks.len() >= 30, "{}", tasks.len());
    let work = common::scratch("large-refs");
    for dir in tasks {
        let name = dir.parent().unwrap().parent().unwrap().file_name().unwrap().to_string_lossy().to_string();
        let file = if dir.join("siq.toml").is_file() { None } else { Some("main.sq") };
        let with = |mut args: Vec<String>| {
            args.extend(file.map(str::to_string));
            args
        };
        let o = common::siq_in(&dir, &with(vec!["check".to_string()]).iter().map(String::as_str).collect::<Vec<_>>());
        assert!(o.status == 0 && !o.stderr.contains("warning"), "{name}: {}{}", o.stdout, o.stderr);
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        {
            let exe = work.join(format!("{name}{}", if cfg!(windows) { ".exe" } else { "" }));
            let o = common::siq_in(&dir, &with(vec!["build".to_string()]).iter().map(String::as_str).chain(["-o", &exe.to_string_lossy()]).collect::<Vec<_>>());
            assert!(o.status == 0, "{name}: {}{}", o.stdout, o.stderr);
            assert!(exe.is_file(), "{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}
