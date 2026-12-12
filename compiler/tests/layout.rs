//! 9.192 and 9.314: the hidden layout switches `SIQ_LAYOUT_SEED`, `SIQ_STACK_SEED` and `SIQ_HEAP_SEED` of `siq build` (measurement only,
//! `bench/perf/layout.py`). Without them the executable is what it was; with a seed it has other bytes and prints what it printed;
//! the same seed gives the same bytes; the tools that build a program of their own and the targets without the switch refuse it.

mod common;

use std::ffi::OsStr;

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
const SRC: &str = "fn f(n: Int) -> Int {\n    var t = 0\n    for i in 0..n {\n        t += i % 7\n    }\n    t\n}\n\nfn g(xs: List[Int]) -> Int {\n    var t = 0\n    for x in xs {\n        t += x * 2\n    }\n    t\n}\n\nfn h(s: Str) -> Int {\n    s.len() + f(10)\n}\n\nfn k(a: Int, b: Int) -> Int {\n    if a > b { a - b } else { b - a }\n}\n\nfn main() {\n    var xs: List[Int] = []\n    for i in 0..2000 {\n        xs.push(i)\n    }\n    var names: List[Str] = []\n    for i in 0..300 {\n        names.push(\"name{i}\")\n    }\n    var t = 0\n    for s in names {\n        t += h(s)\n    }\n    print(\"{f(50000)} {g(xs)} {t} {k(3, 9)}\")\n}\n";

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
fn build(dir: &std::path::Path, out: &str, env: &[(&str, &str)]) -> (Vec<u8>, String) {
    let exe = dir.join(out);
    let mut cmd = std::process::Command::new(common::siq());
    cmd.current_dir(dir).args(["build", "p.sq", "-o", exe.to_str().unwrap()]);
    for k in ["SIQ_LAYOUT_SEED", "SIQ_STACK_SEED", "SIQ_HEAP_SEED"] {
        cmd.env_remove(k);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = common::output_within(&mut cmd).unwrap();
    assert!(o.status.success(), "{env:?}: {}", String::from_utf8_lossy(&o.stderr));
    let ran = common::run_exe(&exe, &[]);
    assert!(ran.status.success(), "{env:?}: {}", String::from_utf8_lossy(&ran.stderr));
    (std::fs::read(&exe).unwrap(), common::text(&ran.stdout))
}

#[test]
fn a_seed_moves_the_bytes_and_leaves_the_output_alone() {
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    {
        let dir = common::scratch("layout");
        std::fs::write(dir.join("p.sq"), SRC).unwrap();
        let (plain, want) = build(&dir, "plain", &[]);
        assert!(want.starts_with("1"), "{want}");
        let (again, _) = build(&dir, "again", &[]);
        assert_eq!(plain, again, "a build without a seed must be deterministic");
        for (name, vars) in [
            ("code", vec!["SIQ_LAYOUT_SEED"]),
            ("stack", vec!["SIQ_STACK_SEED"]),
            ("heap", vec!["SIQ_HEAP_SEED"]),
            ("all", vec!["SIQ_LAYOUT_SEED", "SIQ_STACK_SEED", "SIQ_HEAP_SEED"]),
        ] {
            let mut seen: Vec<Vec<u8>> = vec![plain.clone()];
            for seed in ["1", "2", "7"] {
                let env: Vec<(&str, &str)> = vars.iter().map(|v| (*v, seed)).collect();
                let (bytes, out) = build(&dir, &format!("{name}{seed}"), &env);
                assert_eq!(out, want, "{name} seed {seed}: the program must print the same");
                let (twice, _) = build(&dir, &format!("{name}{seed}b"), &env);
                assert_eq!(bytes, twice, "{name} seed {seed}: one seed, one layout");
                assert!(!seen.contains(&bytes), "{name} seed {seed}: the layout must differ from the others");
                seen.push(bytes);
            }
        }
        // 9.245: named functions get named padding
        let (m1, o1) = build(&dir, "m1", &[("SIQ_LAYOUT_FN", "main=1")]);
        let (m2, o2) = build(&dir, "m2", &[("SIQ_LAYOUT_FN", "main=2,f=1")]);
        assert!(o1 == want && o2 == want && m1 != plain && m2 != plain && m1 != m2, "named padding moves the code and nothing else");
        // 9.54 and 9.247: the alignment of the loop headers (the default is 16 with long no-ops, which is the build with 2; 16 is the same alignment with
        // one-byte no-ops, so the same size and other bytes)
        let (h2, o2b) = build(&dir, "h2", &[("SIQ_LAYOUT_HDR", "2")]);
        let (h16, o16) = build(&dir, "h16", &[("SIQ_LAYOUT_HDR", "16")]);
        let (h64, o64) = build(&dir, "h64", &[("SIQ_LAYOUT_HDR", "64")]);
        let (h4, o4) = build(&dir, "h4", &[("SIQ_LAYOUT_HDR", "4")]);
        let (h1, o1b) = build(&dir, "h1", &[("SIQ_LAYOUT_HDR", "1")]);
        assert!(h2 == plain && o2b == want && o16 == want && o64 == want && o4 == want && o1b == want, "header alignment 16 with long no-ops is the default");
        assert!(h16.len() == plain.len() && h16 != plain, "one-byte no-ops fill the same bytes");
        assert!(h64 != plain && h4 != h64 && h1 != plain && h1 != h64, "the other alignments are other builds");
        // the code axis only inserts padding: the file grows by 0 to 48 bytes a function and no more
        let (c1, _) = build(&dir, "c1", &[("SIQ_LAYOUT_SEED", "1")]);
        assert!(c1.len() >= plain.len() && c1.len() - plain.len() <= 48 * 40, "{} against {}", c1.len(), plain.len());
    }
}

#[test]
fn the_layout_switches_are_refused_where_they_cannot_work() {
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    {
        let dir = common::scratch("layout-refuse");
        std::fs::write(dir.join("p.sq"), SRC).unwrap();
        let exe = dir.join("r");
        let ex = exe.to_str().unwrap();
        for var in ["SIQ_LAYOUT_SEED", "SIQ_STACK_SEED", "SIQ_HEAP_SEED", "SIQ_LAYOUT_FN", "SIQ_LAYOUT_HDR"] {
            let value = match var {
                "SIQ_LAYOUT_FN" => "main=3",
                "SIQ_LAYOUT_HDR" => "32",
                _ => "3",
            };
            let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex, "--verify"], var, OsStr::new(value));
            assert_ne!(o.status, 0, "{var}: {}", o.stderr);
            assert!(o.stderr.contains(var), "{var}: {}", o.stderr);
            let o = common::siq_in_env(&dir, &["test", "p.sq"], var, OsStr::new(value));
            assert_ne!(o.status, 0, "{var}: {}", o.stderr);
            assert!(o.stderr.contains(var), "{var}: {}", o.stderr);
            let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex], var, OsStr::new("many"));
            assert_ne!(o.status, 0, "{var}: {}", o.stderr);
            assert!(o.stderr.contains(var), "{var}: {}", o.stderr);
            let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex], var, OsStr::new("-1"));
            assert_ne!(o.status, 0, "{var}: {}", o.stderr);
            let wasm = dir.join("p.wasm");
            let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", wasm.to_str().unwrap(), "--target", "wasm"], var, OsStr::new(value));
            assert_ne!(o.status, 0, "{var}: a target without the switch must refuse it, not ignore it: {}", o.stderr);
            assert!(!wasm.exists());
        }
        let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex], "SIQ_LAYOUT_FN", OsStr::new("main=9"));
        assert_ne!(o.status, 0, "{}", o.stderr);
        let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex], "SIQ_LAYOUT_HDR", OsStr::new("24"));
        assert_ne!(o.status, 0, "{}", o.stderr);
        let help = common::siq_in(&dir, &["help"]);
        for var in ["SIQ_LAYOUT_SEED", "SIQ_STACK_SEED", "SIQ_HEAP_SEED", "SIQ_LAYOUT_FN", "SIQ_LAYOUT_HDR"] {
            assert!(!help.stdout.contains(var) && !help.stderr.contains(var), "{var} is hidden");
        }
    }
}

fn python() -> Option<&'static str> {
    ["python", "python3"].into_iter().find(|p| std::process::Command::new(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false))
}

/// `bench/perf/layout.py`: one smoke round on the program of the `layout` suite (3 seeds, one small program) with one compiler, on the stack
/// axis, as A/B with the same compiler on both sides (the ratio must come out near 1), and `--agree` on two runs. Without Python the test does nothing.
#[test]
fn the_harness_runs_a_smoke_round_alone_and_as_a_comparison() {
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    {
        let Some(py) = python() else { return };
        let dir = common::root().join("bench/perf");
        let tmp = common::tmp_base();
        let run = |extra: &[&str]| {
            let out = std::process::Command::new(py)
                .current_dir(&dir)
                .arg("layout.py")
                .args(["--smoke", "--suite", "layout", "--no-pin", "--siq"])
                .arg(common::siq())
                .args(extra)
                .env("TMPDIR", &tmp)
                .env("TMP", &tmp)
                .env("TEMP", &tmp)
                .output()
                .expect("the harness starts");
            (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
        };
        let md1 = tmp.join(format!("layout-run1-{}.md", std::process::id()));
        let md2 = tmp.join(format!("layout-run2-{}.md", std::process::id()));
        let (ok, text) = run(&["--per-seed", "--md", md1.to_str().unwrap()]);
        assert!(ok, "{text}");
        assert!(text.contains("| layout/find_period |") && !text.contains("OUTPUT DIFFERS") && !text.contains("does not build"), "{text}");
        let (ok, text) = run(&["--per-seed", "--md", md2.to_str().unwrap(), "--axes", "stack"]);
        assert!(ok, "{text}");
        assert!(text.contains("| layout/find_period |") && !text.contains("OUTPUT DIFFERS"), "{text}");
        let (ok, text) = run(&["--siq-b", common::siq().to_str().unwrap()]);
        assert!(ok, "{text}");
        let row = text.lines().find(|l| l.starts_with("| layout/find_period |")).unwrap_or_else(|| panic!("{text}"));
        let ratio: f64 = row.split('|').nth(4).unwrap().trim().parse().expect("the median ratio");
        // the figure is not asserted to be near 1: three seeds on a shared machine can say anything; the A/A of 12 seeds is in docs/performance.md
        assert!(ratio.is_finite() && ratio > 0.0, "the median ratio of B / A: {row}");
        let out = std::process::Command::new(py)
            .current_dir(&dir)
            .args(["layout.py", "--agree", md1.to_str().unwrap(), md2.to_str().unwrap()])
            .output()
            .expect("the harness starts");
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(out.status.success() && text.contains("| layout/find_period |"), "{text}");
        let _ = std::fs::remove_file(md1);
        let _ = std::fs::remove_file(md2);
    }
}
