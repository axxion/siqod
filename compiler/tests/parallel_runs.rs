//! Several runs of `siq` in one directory at once (agents and CI run commands side by side): no run reads, rewrites or removes what another
//! one made. `siq font bake` and `siq profile` keep what they make in a directory of their run; `siq run --watch`, whose marker and state
//! have names the program looks for, holds a lock that the system takes away with its process; `siq add` waits for the one before it.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NATIVE: bool = cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))));

fn siq_at(dir: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(common::siq());
    c.current_dir(dir).args(args).env("SIQ_CACHE_DIR", common::cache_dir());
    c
}

fn package(dir: &Path, name: &str) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n")).unwrap();
}

/// Runs the commands at the same time and gives their outputs in the order given.
fn together(commands: Vec<Command>) -> Vec<common::Out> {
    let threads: Vec<_> = commands.into_iter().map(|mut c| std::thread::spawn(move || common::out_of(common::output_within(&mut c).unwrap()))).collect();
    threads.into_iter().map(|t| t.join().unwrap()).collect()
}

/// Each bake writes its own program and arguments: all the atlases asked for are written, none with the arguments of another.
#[test]
fn font_bakes_side_by_side_each_bake_what_they_were_asked() {
    if !NATIVE {
        return;
    }
    let dir = common::scratch("parallel-font");
    let sizes = ["9", "17", "25"];
    let out = together(sizes.iter().map(|s| siq_at(&dir, &["font", "bake", "default", "-o", &format!("f{s}.sqa"), "--size", s, "--chars", "abc"])).collect());
    for (s, o) in sizes.iter().zip(&out) {
        assert_eq!(o.status, 0, "{s}: {}{}", o.stdout, o.stderr);
        assert!(dir.join(format!("f{s}.sqa")).exists(), "{s}: {}{}", o.stdout, o.stderr);
    }
    let len = |s: &str| std::fs::metadata(dir.join(format!("f{s}.sqa"))).unwrap().len();
    assert!(len("9") < len("17") && len("17") < len("25"), "{} {} {}", len("9"), len("17"), len("25"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The profiled program writes its samples into the directory of its run; `target/profile/last.profile` is a copy of the last one.
#[test]
fn profiles_side_by_side_write_and_report_their_own() {
    if !NATIVE {
        return;
    }
    let dir = common::scratch("parallel-profile");
    for name in ["alpha", "beta"] {
        std::fs::write(
            dir.join(format!("{name}.sq")),
            format!("use std.env\nuse std.io\n\nfn {name}_work(n: Int) -> Int {{\n    var x = 0\n    for i in 0..n {{\n        x = (x + i * 7) % 1000003\n    }}\n    x\n}}\n\nfn main() {{\n    io.eprint(env.get(\"SIQ_PROFILE_OUT\").unwrap_or(\"\"))\n    print({name}_work(150000000))\n}}\n"),
        )
        .unwrap();
    }
    let out = together(vec![siq_at(&dir, &["profile", "alpha.sq"]), siq_at(&dir, &["profile", "beta.sq"])]);
    let mut wrote = Vec::new();
    for (name, other, o) in [("alpha", "beta", &out[0]), ("beta", "alpha", &out[1])] {
        assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains(&format!("{name}_work")) && !o.stdout.contains(&format!("{other}_work")), "{name}: {}", o.stdout);
        wrote.push(o.stderr.lines().find(|l| l.contains("siq-exe")).unwrap_or_else(|| panic!("{name} wrote to a shared file: {}", o.stderr)).to_string());
    }
    assert_ne!(wrote[0], wrote[1]);
    let last = std::fs::read_to_string(dir.join("target/profile/last.profile")).expect("the documented file is there");
    assert!(last.contains("alpha_work") != last.contains("beta_work"), "{last}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn wait_for(path: &Path) {
    let start = Instant::now();
    while !path.exists() {
        assert!(start.elapsed() < Duration::from_secs(120), "{} did not appear", path.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// One watch at a time in a directory, said with a message; a watch that was killed leaves nothing that stops the next one.
#[test]
fn a_second_watch_in_one_directory_is_refused_and_a_killed_one_leaves_no_lock() {
    if !NATIVE {
        return;
    }
    let dir = common::scratch("parallel-watch");
    // The first run of the program says it is running and stays until the file `go` is there (a minute at most).
    std::fs::write(dir.join("stay.sq"), "use std.fs\nuse std.time\n\nfn main() {\n    let _w = fs.write_text(\"running\", \"\")\n    for _i in 0..3000 {\n        if fs.exists(\"go\") {\n            break\n        }\n        time.sleep(time.Duration.from_millis(20))\n    }\n    print(\"ended\")\n}\n").unwrap();
    std::fs::write(dir.join("quick.sq"), "print(\"quick\")\n").unwrap();
    let watch = |file: &str| siq_at(&dir, &["run", file, "--watch", "--max-runs", "1"]);
    let mut first = watch("stay.sq").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    wait_for(&dir.join("running"));
    let second = common::out_of(common::output_within(&mut watch("quick.sq")).unwrap());
    assert_eq!(second.status, 2, "{}{}", second.stdout, second.stderr);
    assert!(second.stderr.contains("another `siq run --watch` is running in this directory"), "{}", second.stderr);
    assert!(!second.stdout.contains("quick\n"), "{}", second.stdout);
    std::fs::write(dir.join("go"), "").unwrap();
    let ended = common::out_of(first.wait_with_output().unwrap());
    assert!(ended.status == 0 && ended.stdout.contains("watch: run 1: status 0"), "{}{}", ended.stdout, ended.stderr);

    std::fs::remove_file(dir.join("go")).unwrap();
    std::fs::remove_file(dir.join("running")).unwrap();
    first = watch("stay.sq").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    wait_for(&dir.join("running"));
    first.kill().unwrap();
    first.wait().unwrap();
    // The program of the killed watch is still there: it ends by itself once told.
    std::fs::write(dir.join("go"), "").unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let after = common::out_of(common::output_within(&mut watch("quick.sq")).unwrap());
    assert!(after.status == 0 && after.stdout.contains("quick\n"), "{}{}", after.stdout, after.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq add` waits for the one before it: every dependency added side by side is in the manifest, the lock and `.siq`.
#[test]
fn adds_side_by_side_keep_every_dependency() {
    let dir = common::scratch("parallel-add");
    let reg: PathBuf = dir.join("reg");
    let names = ["aaa", "bbb", "ccc", "ddd"];
    for name in names {
        let p = dir.join(name);
        package(&p, name);
        std::fs::write(p.join("src/lib.sq"), "pub fn one() -> Int {\n    1\n}\n").unwrap();
        let o = common::siq_in(&p, &["pkg", "publish", "--registry", reg.to_str().unwrap()]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    }
    let app = dir.join("app");
    package(&app, "app");
    std::fs::write(app.join("src/main.sq"), "print(\"hi\")\n").unwrap();
    for _round in 0..3 {
        let _ = std::fs::remove_dir_all(app.join(".siq"));
        let _ = std::fs::remove_file(app.join("siq.lock"));
        package(&app, "app");
        let out = together(names.iter().map(|n| siq_at(&app, &["add", n, "--registry", reg.to_str().unwrap()])).collect());
        for (n, o) in names.iter().zip(&out) {
            assert_eq!(o.status, 0, "{n}: {}{}", o.stdout, o.stderr);
        }
        let manifest = std::fs::read_to_string(app.join("siq.toml")).unwrap();
        let lock = std::fs::read_to_string(app.join("siq.lock")).unwrap();
        for n in names {
            assert!(manifest.contains(&format!("\n{n} = ")), "{n} is lost from siq.toml:\n{manifest}");
            assert!(lock.contains(n), "{n} is lost from siq.lock:\n{lock}");
            assert!(app.join(".siq/pkg").join(n).join("siq.toml").exists(), "{n} is not in .siq/pkg");
        }
        let o = common::siq_in(&app, &["check"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq run` of a program that uses files builds it in `target/`, which goes again when the run made it: but only when it is empty. (It took away the program that a
/// `siq test --native` of the same folder was about to run.)
#[test]
fn a_run_that_ends_takes_nothing_of_another_away() {
    if !NATIVE {
        return;
    }
    let dir = common::scratch("parallel-target");
    std::fs::write(dir.join("p.sq"), "fn main() {\n    let _f = fs.open(\"p.sq\")\n    let _w = fs.write_text(\"started\", \"\")\n    while not fs.exists(\"go\") {\n        time.sleep(time.Duration.from_millis(5))\n    }\n}\n").unwrap();
    let mut child = siq_at(&dir, &["run", "p.sq"]).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    wait_for(&dir.join("started"));
    let other = dir.join("target/siq-exe/run-other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("program"), "x").unwrap();
    std::fs::write(dir.join("go"), "").unwrap();
    assert!(child.wait().unwrap().success());
    assert!(other.join("program").exists(), "the run removed what another one made");
    std::fs::remove_dir_all(dir.join("target")).unwrap();
    // Alone it leaves nothing.
    let o = common::out_of(common::output_within(&mut siq_at(&dir, &["run", "p.sq"])).unwrap());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(!dir.join("target").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
