//! Every example program (except `errors.sq`) must check without diagnostics;
//! `errors.sq` must produce errors, each carrying a stable code. Checked by the compiler under test.

mod common;

use std::path::Path;

#[test]
fn examples_check() {
    let dir = common::root().join("examples");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "sq") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let o = common::siq_in(&dir, &["check", "--json", &name]);
        let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("{name}: no JSON\n{}{}", o.stdout, o.stderr));
        let diags = v.as_array().unwrap()[0].get("diagnostics").and_then(|d| d.as_array()).unwrap().to_vec();
        if path.file_stem().unwrap() == "errors" {
            assert!(o.status == 1 && !diags.is_empty(), "{name}: {}", o.stdout);
            for d in &diags {
                let code = d.get("code").and_then(|c| c.as_str()).unwrap();
                assert!(code.len() == 5 && (code.starts_with('E') || code.starts_with('W')), "{name}: {code}");
            }
        } else {
            let (ok, human) = (o.status == 0, common::siq_in(&dir, &["check", &name]).stderr);
            assert!(ok && diags.is_empty(), "{name}: {human}");
        }
        count += 1;
    }
    assert!(count >= 6);
}

/// 6.1r: every example that is a program of its own (a `fn main`, not `errors.sq`) builds natively, not only checks.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn examples_build_natively() {
    let dir = common::root().join("examples");
    let work = common::scratch("examples-native");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "sq") || path.file_stem().unwrap() == "errors" {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        if !src.contains("fn main") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let exe = work.join(format!("{}{}", path.file_stem().unwrap().to_string_lossy(), if cfg!(windows) { ".exe" } else { "" }));
        let o = common::siq_in(&dir, &["build", &name, "-o", &exe.to_string_lossy()]);
        assert!(o.status == 0 && exe.is_file(), "{name}: {}{}", o.stdout, o.stderr);
        count += 1;
    }
    assert!(count >= 3, "{count}");
    let _ = std::fs::remove_dir_all(&work);
}

/// The programs of `examples/` that are packages, with the number of tests of each.
const PACKAGES: [(&str, usize); 9] = [("chat", 4), ("forge", 31), ("ledger", 5), ("log_stats", 3), ("sheet", 22), ("shop", 40), ("sprig", 8), ("static_site", 4), ("txstore", 36)];

fn copy_package(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap();
        // what a run by hand leaves behind is not part of the program
        if p.is_dir() && (name == "target" || name == "out" || name == "testdata") {
            continue;
        }
        if p.is_dir() {
            copy_package(&p, &to.join(name));
        } else {
            std::fs::copy(&p, to.join(name)).unwrap();
        }
    }
}

/// Every package checks without a diagnostic, and all of its tests run and pass.
#[test]
fn example_packages_check_and_pass_their_tests() {
    for (name, tests) in PACKAGES {
        let work = common::scratch("examples-package");
        copy_package(&common::root().join("examples").join(name), &work);
        let o = common::siq_in(&work, &["check"]);
        assert!(o.status == 0 && !o.stdout.contains("warning[") && !o.stderr.contains("warning["), "{name}: {}{}", o.stdout, o.stderr);
        let o = common::siq_in(&work, &["test"]);
        assert!(o.status == 0 && o.stdout.contains(&format!("\n{tests} passed, 0 failed")), "{name}: {}{}", o.stdout, o.stderr);
    }
}

/// Every package builds natively, and the ones that need no network do their work: the commands of their READMEs.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn example_packages_run_natively() {
    let exe = if cfg!(windows) { "app.exe" } else { "app" };
    for (name, _) in PACKAGES {
        let work = common::scratch("examples-package-native");
        copy_package(&common::root().join("examples").join(name), &work);
        let o = common::siq_in(&work, &["build", "-o", exe]);
        assert!(o.status == 0 && work.join(exe).is_file(), "{name}: {}{}", o.stdout, o.stderr);
        let run = |args: &[&str], input: &str| {
            let out = common::output_within_input(std::process::Command::new(work.join(exe)).current_dir(&work).args(args), Some(input.as_bytes())).unwrap();
            common::out_of(out)
        };
        let expect = |o: common::Out, text: &str| assert!(o.status == 0 && o.stdout.contains(text), "{name}: {}{}", o.stdout, o.stderr);
        match name {
            "forge" => {
                // `Forgefile` runs the helper by this name on every system
                let o = common::siq_in(&work, &["build", "tools/concat.sq", "-o", "concat.exe"]);
                assert!(o.status == 0, "{name}: {}{}", o.stdout, o.stderr);
                expect(run(&["-j", "2", "bundle"], ""), "3 built, 0 current");
                expect(run(&["-j", "2", "bundle"], ""), "0 built, 3 current");
                let late = run(&["-f", "timeout.forge"], "");
                assert!(late.status == 1 && late.stderr.contains("timeout after 50 ms"), "{name}: {}{}", late.stdout, late.stderr);
            }
            "ledger" => {
                let input = std::fs::read_to_string(work.join("transfers.txt")).unwrap();
                expect(run(&["10", "2.50"], &input), "3 from A 0.75 A=6.00 B=6.50");
            }
            "log_stats" => {
                expect(run(&["sample.txt", "counts.csv"], ""), "");
                let csv = std::fs::read_to_string(work.join("counts.csv")).unwrap();
                assert_eq!(csv, "level,count\nERROR,1\nWARN,1\nINFO,2\nOTHER,1\n", "{name}");
            }
            "sheet" => {
                let input = std::fs::read_to_string(work.join("demo.txt")).unwrap();
                expect(run(&[], &input), "10 38 60");
            }
            "shop" => {
                expect(run(&["migrate"], ""), "schema 2 ready");
                expect(run(&["migrate"], ""), "schema 2 ready");
            }
            "sprig" => expect(run(&["demo.sp"], ""), "factorial = 720"),
            "static_site" => {
                expect(run(&[], ""), "Updated 2 pages");
                expect(run(&[], ""), "Updated 0 pages");
            }
            "txstore" => {
                let input = std::fs::read_to_string(work.join("demo.txt")).unwrap();
                expect(run(&["data.json"], &input), "fruit/apple=12; fruit/pear=15");
                // the second run reads what the first one saved
                expect(run(&["data.json"], "GET fruit/pear\n"), "15");
            }
            // `chat` is all network: its tests run it over a fake one
            _ => {}
        }
    }
}
