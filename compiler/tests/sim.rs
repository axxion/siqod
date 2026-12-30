//! `siq test --sim` (7.8): one seed decides the scheduler, the clock, the randomness and the faults of the memory file system and the
//! fake network of a test; a failing seed is printed and replays the same run bit for bit.

mod common;

use common::{Out, root, siq_in};
use std::path::PathBuf;

fn examples() -> PathBuf {
    root().join("examples").join("sim")
}

fn trace_dir() -> PathBuf {
    root().join("compiler").join("tests").join("sim")
}

fn sim(dir: &PathBuf, file: &str, args: &[&str]) -> Out {
    let mut a = vec!["test", file, "--sim"];
    a.extend_from_slice(args);
    siq_in(dir, &a)
}

/// The line of `trace.sq`'s message: what one seed made of the order of three tasks, the clock, the faults and the numbers.
fn trace(seed: u32) -> String {
    let o = sim(&trace_dir(), "trace.sq", &["--seed", &seed.to_string()]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    let line = o.stdout.lines().find(|l| l.contains("assertion failed: trace ")).unwrap_or_else(|| panic!("no trace:\n{}{}", o.stdout, o.stderr)).to_string();
    assert!(line.contains("active true"), "{line}");
    assert!(o.stdout.contains(&format!("simulated with seed {seed}:")), "{}", o.stdout);
    line
}

#[test]
fn the_same_seed_gives_the_same_trace_and_other_seeds_other_ones() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in [1, 2, 3, 4, 5, 6, 7, 8] {
        let first = trace(seed);
        assert_eq!(first, trace(seed), "seed {seed} replayed differently");
        seen.insert(first);
    }
    assert!(seen.len() >= 6, "eight seeds made {} different traces:\n{seen:#?}", seen.len());
    // The virtual clock: the three tasks each wait 3 ms three times (and a little more: latency), then the program has waited a
    // time the seed made and no real time passed.
    let line = trace(3);
    assert!(line.contains(" ms"), "{line}");
}

#[test]
fn without_sim_nothing_is_simulated() {
    let o = siq_in(&trace_dir(), &["test", "trace.sq"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("active false"), "{}", o.stdout);
    assert!(o.stdout.contains("[0, 0, 0]"), "{}", o.stdout);
    assert!(!o.stdout.contains("simulated with seed"), "{}", o.stdout);
}

#[test]
fn a_sweep_finds_the_race_and_the_seed_replays_it() {
    let dir = examples();
    let race = "one worker gets the job (look, then write)";
    let o = sim(&dir, "race.sq", &["--filter", race]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    let marker = "simulated with seed ";
    let at = o.stdout.find(marker).unwrap_or_else(|| panic!("no seed:\n{}{}", o.stdout, o.stderr));
    let seed: u32 = o.stdout[at + marker.len()..].split(':').next().unwrap().parse().unwrap();
    assert!(o.stdout.contains(&format!("siq test --sim --seed {seed}")), "{}", o.stdout);
    assert!(o.stdout.contains("left: 2"), "{}", o.stdout);
    // The sweep goes up from 1: every seed before it passes, and it fails again alone, with the same message.
    assert!(seed > 1, "seed {seed}");
    let again = sim(&dir, "race.sq", &["--filter", race, "--seed", &seed.to_string()]);
    assert_eq!(again.status, 1, "{}{}", again.stdout, again.stderr);
    assert_eq!(again.stdout, o.stdout);
    for before in 1..seed {
        let ok = sim(&dir, "race.sq", &["--filter", race, "--seed", &before.to_string()]);
        assert_eq!(ok.status, 0, "seed {before} < {seed}:\n{}{}", ok.stdout, ok.stderr);
        assert!(ok.stdout.contains("(1 seeds,"), "{}", ok.stdout);
    }
    // `--sim-runs` bounds the sweep: stopping before the seed passes.
    let short = sim(&dir, "race.sq", &["--filter", race, "--sim-runs", &(seed - 1).to_string()]);
    assert_eq!(short.status, 0, "{}{}", short.stdout, short.stderr);
}

#[test]
fn the_fixed_versions_pass_every_seed_and_the_trusting_one_fails() {
    let dir = examples();
    for name in ["one worker gets the job (one step)", "save keeps trying"] {
        let o = sim(&dir, "race.sq", &["--filter", name, "--sim-runs", "300"]);
        assert_eq!(o.status, 0, "{name}:\n{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("(300 seeds,"), "{}", o.stdout);
    }
    let o = sim(&dir, "race.sq", &["--filter", "save once trusts the disk"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("simulated with seed"), "{}", o.stdout);
    // The plain run is not simulated: the disk never fails.
    let plain = siq_in(&dir, &["test", "race.sq", "--filter", "save once trusts the disk"]);
    assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
}

#[test]
fn json_names_the_seed_and_flags_are_checked() {
    let dir = examples();
    let o = sim(&dir, "race.sq", &["--json", "--filter", "save once trusts the disk"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"sim\":") && o.stdout.contains("\"seed\":"), "{}", o.stdout);
    let o = siq_in(&dir, &["test", "race.sq", "--seed", "3"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--seed needs --sim"), "{}", o.stderr);
    let o = sim(&dir, "race.sq", &["--coverage"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    let o = sim(&dir, "race.sq", &["--sim-runs", "0"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
}

/// The line of a failing test's message that starts with `marker`, for one seed.
fn line_of(file: &str, marker: &str, seed: u32, env: Option<(&str, &str)>) -> String {
    let s = seed.to_string();
    let args = ["test", file, "--sim", "--seed", s.as_str(), "--jobs", "4"];
    let o = match env {
        Some((k, v)) => common::siq_in_env(&trace_dir(), &args, k, std::ffi::OsStr::new(v)),
        None => siq_in(&trace_dir(), &args),
    };
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    o.stdout.lines().find(|l| l.contains(marker)).unwrap_or_else(|| panic!("no {marker}:\n{}{}", o.stdout, o.stderr)).to_string()
}

#[test]
fn threads_run_in_the_order_of_the_seed_whatever_the_environment_asks_for() {
    // 7.8b: `par_map`, `par_filter`, `par_reduce` and a pool (`task.pool(4)`) run on the one thread of the simulation: the same seed gives the
    // same order of the parts, other seeds other orders, and `SIQ_THREADS` and `--jobs` change nothing.
    let mut seen = std::collections::BTreeSet::new();
    for seed in [1, 2, 3, 4, 5, 6] {
        let first = line_of("threads.sq", "assertion failed: threads ", seed, None);
        assert!(first.contains("active true"), "{first}");
        assert_eq!(first, line_of("threads.sq", "assertion failed: threads ", seed, None), "seed {seed} replayed differently");
        assert_eq!(first, line_of("threads.sq", "assertion failed: threads ", seed, Some(("SIQ_THREADS", "4"))), "SIQ_THREADS changed seed {seed}");
        seen.insert(first);
    }
    assert!(seen.len() >= 5, "six seeds made {} different orders:\n{seen:#?}", seen.len());
    // Each half of the line by itself: the tasks of the pool alone would make the lines differ.
    for half in ["par_map [", "pool ["] {
        let orders: std::collections::BTreeSet<&str> = seen.iter().map(|l| l.split(half).nth(1).unwrap().split(']').next().unwrap()).collect();
        assert!(orders.len() >= 5, "six seeds made {} different orders of {half}..]:\n{seen:#?}", orders.len());
    }
}

/// The parts of every data-parallel helper are taken in the order of the seed though no element waits (`par_order.sq`; from 8.6 on they ran in the order of
/// their numbers whatever the seed was), natively in the same order, and tasks beside a call run among its parts. `--sim-race` lets the parts overlap.
#[test]
fn the_parts_of_the_data_parallel_helpers_run_in_the_order_of_the_seed() {
    let helpers = ["par_map", "par_filter", "par_reduce", "parallel_for", "parallel_map_range", "parallel_reduce_range", "parallel_find_first", "beside"];
    let lines = |seed: u32, native: bool, threads: &str| -> Vec<String> {
        let s = seed.to_string();
        let mut args = vec!["test", "par_order.sq", "--sim", "--seed", &s, "--show-output"];
        if native {
            args.push("--native");
        }
        let o = common::siq_in_env(&trace_dir(), &args, "SIQ_THREADS", std::ffi::OsStr::new(threads));
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let line = |h: &str| o.stdout.lines().map(str::trim).find(|l| l.starts_with(&format!("{h} "))).unwrap_or_else(|| panic!("no {h}:\n{}", o.stdout)).to_string();
        helpers.iter().map(|h| line(h)).collect()
    };
    let runs: Vec<Vec<String>> = (1..=6).map(|seed| lines(seed, false, "1")).collect();
    for (k, h) in helpers.iter().enumerate() {
        let orders: std::collections::BTreeSet<&String> = runs.iter().map(|r| &r[k]).collect();
        assert!(orders.len() >= 5, "six seeds made {} different orders of {h}:\n{orders:#?}", orders.len());
    }
    assert_eq!(lines(3, false, "8"), runs[2], "SIQ_THREADS changed seed 3");
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        assert_eq!(lines(3, true, "8"), runs[2], "native seed 3 is not the interpreter's");
    }
    let o = sim(&trace_dir(), "par_order.sq", &["--sim-runs", "50", "--verify"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = sim(&trace_dir(), "par_order.sq", &["--sim-race", "--sim-runs", "50"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 1 failed") && o.stdout.contains("\"elements lose an update\": assertion failed"), "{}{}", o.stdout, o.stderr);
}

/// `with time = time.fixed(ms)` replaces the clock of the simulation inside its block: a sleep there lasts what it says on every seed, and no slow step of
/// `--sim-race` moves the clock.
#[test]
fn a_fixed_clock_is_exact_under_simulation() {
    for args in [&["--sim-runs", "100"][..], &["--sim-race", "--sim-runs", "100"], &["--native", "--sim-runs", "10"], &["--native", "--sim-race", "--sim-runs", "10"]] {
        if args[0] == "--native" && !cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
            continue;
        }
        let o = sim(&trace_dir(), "fixed_clock.sq", args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
    }
}

/// `sim.chance(1)` is true every time in the simulation, `sim.chance(0)` never, and both never without it or in a clean test.
#[test]
fn a_chance_of_one_in_one_is_certain_only_under_simulation() {
    for args in [&["test", "chance.sq", "--sim", "--sim-runs", "10"][..], &["test", "chance.sq"]] {
        let o = siq_in(&trace_dir(), args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("2 passed, 0 failed"), "{args:?}: {}", o.stdout);
    }
}

#[test]
fn a_simulated_loopback_replays_and_the_seed_cuts_links_and_keeps_a_stream_whole() {
    // 7.8c: a listener and connections between tasks over `net.fake`: one seed gives one conversation, every time; across seeds some
    // conversations are clean, some meet a partitioned link (a `Timeout` and no more answers), and none sees a chunk of the stream twice or out of order.
    let mut seen = std::collections::BTreeSet::new();
    let (mut clean, mut timeouts, mut doubled) = (0, 0, 0);
    for seed in 1..=24 {
        let first = line_of("loopback.sq", "assertion failed: loopback", seed, None);
        assert_eq!(first, line_of("loopback.sq", "assertion failed: loopback", seed, None), "seed {seed} replayed differently");
        if first.contains("loopback 1 2 3 4 5 6 |") {
            clean += 1;
        }
        if first.contains("Timeout") {
            timeouts += 1;
        }
        if first.contains("s:m0 s:m0") || (1..6).any(|i| first.contains(&format!("s:m{i} s:m{i}"))) {
            doubled += 1;
        }
        // What came is a prefix of what was sent.
        let answers = first.split("loopback").nth(1).unwrap_or("").split('|').next().unwrap_or("").to_string();
        let numbers: Vec<u32> = answers.split_whitespace().filter_map(|a| a.parse().ok()).collect();
        assert!(numbers.iter().copied().eq(1..=numbers.len() as u32), "seed {seed}: {first}");
        seen.insert(first);
    }
    assert!(seen.len() >= 4, "24 seeds made {} different conversations:\n{seen:#?}", seen.len());
    assert!(clean >= 2 && timeouts >= 2 && doubled == 0, "clean {clean}, timeouts {timeouts}, doubled {doubled}:\n{seen:#?}");
    // Without `--sim` nothing is cut.
    let plain = siq_in(&trace_dir(), &["test", "loopback.sq"]);
    assert_eq!(plain.status, 1, "{}{}", plain.stdout, plain.stderr);
    assert!(plain.stdout.contains("loopback 1 2 3 4 5 6 | s:m0 s:m1 s:m2 s:m3 s:m4 s:m5 | active false"), "{}", plain.stdout);
}

#[test]
fn a_loopback_wait_nobody_will_end_is_a_deadlock() {
    let o = siq_in(&trace_dir(), &["test", "stuck.sq"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.matches("deadlock: every task is waiting").count(), 2, "{}{}", o.stdout, o.stderr);
}

// ---- 9.356: the trace hash, `--verify`, the generator version and the 63-bit seed ----

/// The `"hash"` of the one test line `siq test --sim --seed S --json` prints, and the whole output.
fn hash_of(dir: &PathBuf, file: &str, filter: &str, seed: &str, std: Option<&std::path::Path>, race: bool) -> (String, String) {
    let mut args = vec!["test", file, "--sim", "--seed", seed, "--filter", filter, "--json"];
    if race {
        args.push("--sim-race");
    }
    let std_s;
    if let Some(s) = std {
        std_s = s.to_string_lossy().into_owned();
        args.push("--std");
        args.push(&std_s);
    }
    let o = siq_in(dir, &args);
    assert!(o.status == 0 || o.status == 1, "{file} {filter} seed {seed}: {}{}", o.stdout, o.stderr);
    let at = o.stdout.find("\"hash\":\"").unwrap_or_else(|| panic!("no hash for {file} {filter} seed {seed}:\n{}{}", o.stdout, o.stderr)) + 8;
    (o.stdout[at..at + 16].to_string(), o.stdout.clone())
}

/// The lines of `golden_hashes.txt` that do not hold: `FILE|FILTER|SEED|HASH` (FILE from the repository root; `|race` after the hash: with `--sim-race`), after a `generator N` line.
fn golden_failures(std: Option<&std::path::Path>, bless: bool) -> Vec<String> {
    let path = trace_dir().join("golden_hashes.txt");
    let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let mut out = vec![];
    let mut fresh = String::new();
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with("generator ") || line.trim().is_empty() {
            fresh.push_str(line);
            fresh.push('\n');
            continue;
        }
        let f: Vec<&str> = line.split('|').collect();
        let (file, filter, seed, want) = (f[0], f[1], f[2], f[3]);
        // An optional fifth field `race` runs the line with `--sim-race` (9.664).
        let race = f.get(4) == Some(&"race");
        let full = root().join(file);
        let (dir, name) = (full.parent().unwrap().to_path_buf(), full.file_name().unwrap().to_string_lossy().into_owned());
        let (got, _) = hash_of(&dir, &name, filter, seed, std, race);
        if got != want {
            out.push(format!("{file} `{filter}` seed {seed}: hash {got}, golden {want}"));
        }
        fresh.push_str(&format!("{file}|{filter}|{seed}|{got}{}\n", if race { "|race" } else { "" }));
    }
    if bless {
        std::fs::write(&path, fresh).unwrap();
    }
    out
}

#[test]
fn golden_trace_hashes_hold_until_the_generator_version_changes() {
    let bless = std::env::var("SIQ_BLESS").as_deref() == Ok("1");
    let text = std::fs::read_to_string(trace_dir().join("golden_hashes.txt")).unwrap();
    let version = text.lines().find_map(|l| l.strip_prefix("generator ")).expect("no `generator N` line").trim().to_string();
    // The version the compiler prints on the replay line of a failure is the one the golden file was made with.
    let o = sim(&trace_dir(), "trace.sq", &["--seed", "1"]);
    assert!(o.stdout.contains(&format!("(generator {version}, trace ")), "the golden file is for generator {version}, the compiler says:\n{}", o.stdout);
    let bad = golden_failures(None, bless);
    assert!(
        bless ||
        bad.is_empty(),
        "a trace hash moved while the generator is still version {version}:\n{}\n\nIf the draw order or the generator changed on purpose, bump GENERATOR in selfhost/src/simhost.sq, set the `generator` line of golden_hashes.txt to the new number and re-bless with SIQ_BLESS=1 in the same commit; otherwise a seed that failed before no longer replays the same run.",
        bad.join("\n")
    );
}

/// A copy of the library in a scratch directory.
fn std_copy(tag: &str) -> PathBuf {
    let to = common::scratch(tag);
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let (f, t) = (e.path(), to.join(e.file_name()));
            if f.is_dir() {
                copy(&f, &t);
            } else {
                std::fs::copy(&f, &t).unwrap();
            }
        }
    }
    copy(&root().join("compiler/std"), &to);
    to
}

#[test]
fn a_scheduler_that_draws_once_more_moves_the_golden_hashes() {
    let std = std_copy("sim-mutant-draw");
    let file = std.join("task.sq");
    let text = std::fs::read_to_string(&file).unwrap();
    let anchor = "skip=sim.draw(eligible)\n";
    assert!(text.contains(anchor), "the mutant's anchor is gone from task.sq");
    std::fs::write(&file, text.replacen(anchor, "skip=sim.draw(eligible)\nlet _extra=sim.draw(3)\n", 1)).unwrap();
    let bad = golden_failures(Some(&std), false);
    assert!(!bad.is_empty(), "a scheduler with one more draw left every golden hash as it was");
}

#[test]
fn verify_is_silent_over_a_thousand_seeds_and_the_programs_of_this_suite() {
    let dir = examples();
    for name in ["one worker gets the job (one step)", "save keeps trying"] {
        let o = sim(&dir, "race.sq", &["--filter", name, "--sim-runs", "1000", "--verify"]);
        assert_eq!(o.status, 0, "{name}:\n{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("(1000 seeds,") && o.stdout.contains(", trace "), "{}", o.stdout);
    }
    // These tests fail by design (the message shows the run): a run that is the same twice fails with its assertion, never with a word about
    // reproducibility.
    for file in ["trace.sq", "threads.sq", "loopback.sq"] {
        for seed in ["1", "2", "3", "4"] {
            let o = sim(&trace_dir(), file, &["--seed", seed, "--verify"]);
            assert!(!o.stdout.contains("not reproducible"), "{file} seed {seed}:\n{}", o.stdout);
            assert!(o.stdout.contains("assertion failed") || o.status == 0, "{file} seed {seed}:\n{}{}", o.stdout, o.stderr);
        }
    }
}

/// A program in a scratch directory with a test that reads a file the seed does not own and writes it again (a counter on the real disk).
fn leaky_dir() -> PathBuf {
    let dir = common::program(
        "leak.sq",
        "use std.fs\ntest \"counter on the real disk\"{\nvar n=0\nmatch fs.read_text(\"counter.txt\"){\nok(t)=>n=t.trim().parse_int().unwrap_or(0)\nerr(_)=>{}\n}\nlet _w=fs.write_text(\"counter.txt\",\"{n+1}\")\nassert true\n}\n\
         test \"reads a file\"{\nlet t=fs.read_text(\"secret.txt\")\nassert t.is_ok()\n}\n",
    );
    std::fs::write(dir.join("secret.txt"), "hunter2-the-contents").unwrap();
    dir
}

#[test]
fn a_test_that_reads_the_real_world_is_caught_by_verify_within_ten_seeds() {
    let dir = leaky_dir();
    let o = sim(&dir, "leak.sq", &["--filter", "counter", "--sim-allow", "fs", "--verify", "--sim-runs", "10"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("not reproducible") && o.stdout.contains("fs.sys_read"), "{}", o.stdout);
    let seed: u32 = o.stdout.split("simulated with seed ").nth(1).unwrap().split(':').next().unwrap().parse().unwrap();
    assert!(seed <= 10, "{}", o.stdout);
    // Without --verify the second run never happens and the leak goes unseen: that is what the flag is for.
    let _ = std::fs::remove_file(dir.join("counter.txt"));
    let o = sim(&dir, "leak.sq", &["--filter", "counter", "--sim-allow", "fs", "--sim-runs", "10"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_simulated_test_may_not_touch_the_real_world_unless_allowed() {
    let dir = leaky_dir();
    // Refused by default, naming the effect and the call, and never printing the contents.
    let o = sim(&dir, "leak.sq", &["--filter", "reads a file", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("simulated test touched the real fs: fs.sys_read(\"secret.txt\")"), "{}", o.stdout);
    assert!(o.stdout.contains("--sim-allow fs") && !o.stdout.contains("hunter2"), "{}", o.stdout);
    // Allowed, it passes; without --sim there is nothing to refuse.
    let ok = sim(&dir, "leak.sq", &["--filter", "reads a file", "--sim-allow", "fs", "--sim-runs", "3"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    // (A plain `siq test` runs the test in a directory of its own, where `secret.txt` is not: the test fails there, and nothing is refused as a touch of the real world.)
    let plain = siq_in(&dir, &["test", "leak.sq", "--filter", "reads a file"]);
    assert!(!plain.stdout.contains("touched the real") && !plain.stderr.contains("touched the real"), "{}{}", plain.stdout, plain.stderr);
    // The other effects.
    let other = common::program(
        "other.sq",
        "use std.env\nuse std.net\ntest \"env\"{\nlet _v=env.get(\"PATH\")\nassert true\n}\ntest \"net\"{\nlet _c=net.connect(\"127.0.0.1\",1)\nassert true\n}\ntest \"args\"{\nlet _a=env.args()\nassert true\n}\n",
    );
    let o = sim(&other, "other.sq", &["--filter", "env", "--seed", "1"]);
    assert!(o.stdout.contains("touched the real env: env.sys_get(\"PATH\")"), "{}", o.stdout);
    let o = sim(&other, "other.sq", &["--filter", "net", "--seed", "1"]);
    assert!(o.stdout.contains("touched the real net: net.sys_"), "{}", o.stdout);
    let o = sim(&other, "other.sq", &["--filter", "env", "--sim-allow", "net,env", "--seed", "1"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // The list is checked, and needs --sim.
    let o = sim(&dir, "leak.sq", &["--sim-allow", "disk"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--sim-allow takes a list of fs, net, env and proc"), "{}", o.stderr);
    let o = siq_in(&dir, &["test", "leak.sq", "--verify"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--verify needs --sim"), "{}", o.stderr);
}

#[test]
fn the_manifest_can_allow_an_effect_for_the_tests_of_a_package() {
    let dir = common::scratch("sim-manifest");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let test = "use std.fs\ntest \"reads a file\"{\nlet t=fs.read_text(\"siq.toml\")\nassert t.is_ok()\n}\n";
    std::fs::write(dir.join("src/main.sq"), format!("fn main(){{\n}}\n{test}")).unwrap();
    let toml = "[package]\nname = \"simallow\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";
    std::fs::write(dir.join("siq.toml"), toml).unwrap();
    let o = siq_in(&dir, &["test", "--sim", "--sim-runs", "2"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("touched the real fs"), "{}", o.stdout);
    std::fs::write(dir.join("siq.toml"), format!("{toml}\n[sim]\nallow = [\"fs\"]\n")).unwrap();
    let o = siq_in(&dir, &["test", "--sim", "--sim-runs", "2"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    std::fs::write(dir.join("siq.toml"), format!("{toml}\n[sim]\nallow = [\"disk\"]\n")).unwrap();
    let o = siq_in(&dir, &["test", "--sim"]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("[sim] allow lists `disk`") || o.stdout.contains("[sim] allow lists `disk`"), "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_seed_is_63_bits_wide_and_the_trace_file_lists_the_decisions() {
    let dir = trace_dir();
    // Seeds that were one run when only 32 bits counted are two now.
    let (a, _) = hash_of(&dir, "trace.sq", "trace", "1", None, false);
    let (b, _) = hash_of(&dir, "trace.sq", "trace", &(1u64 + (1 << 32)).to_string(), None, false);
    assert_ne!(a, b, "seeds 1 and 1 + 2^32 are one run");
    let (c, _) = hash_of(&dir, "trace.sq", "trace", "9223372036854775807", None, false);
    assert_ne!(a, c);
    // A seed above 63 bits is refused with the same message as any bad number.
    let o = sim(&dir, "trace.sq", &["--seed", "9223372036854775808"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    // `--trace` writes one entry a line under a header with the generator and the hash, the same on two runs.
    let scratch = common::scratch("sim-trace");
    let (t1, t2) = (scratch.join("a.txt"), scratch.join("b.txt"));
    for t in [&t1, &t2] {
        let o = sim(&dir, "trace.sq", &["--seed", "3", "--filter", "trace", "--trace", &t.to_string_lossy()]);
        assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    }
    let (x, y) = (std::fs::read_to_string(&t1).unwrap(), std::fs::read_to_string(&t2).unwrap());
    assert_eq!(x, y);
    let (hash, _) = hash_of(&dir, "trace.sq", "trace", "3", None, false);
    assert!(x.starts_with("# test \"trace\" seed 3 generator ") && x.lines().next().unwrap().contains(&format!("trace {hash} entries ")), "{}", x.lines().next().unwrap());
    assert!(x.lines().any(|l| l.starts_with("draw ")) && x.lines().any(|l| l.starts_with("sleep ")), "{x}");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The disk that loses power (9.232): `fs.memory().with_power_loss()`, `fs.power_cut()`, `with_faults`.
// ---------------------------------------------------------------------------------------------------------------------------------------------

/// A test of `power.sq` that must fail on some seed within `runs`: the failing run names its seed.
fn power_finds(name: &str, runs: u32) -> String {
    let o = sim(&trace_dir(), "power.sq", &["--filter", name, "--sim-runs", &runs.to_string()]);
    assert_eq!(o.status, 1, "{name}: no seed of {runs} failed:\n{}{}", o.stdout, o.stderr);
    let at = o.stdout.find("simulated with seed ").unwrap_or_else(|| panic!("no seed:\n{}{}", o.stdout, o.stderr));
    let seed: u32 = o.stdout[at + 20..].split(':').next().unwrap().parse().unwrap();
    assert!(seed <= runs, "{seed}");
    // the failing seed fails again alone
    let again = sim(&trace_dir(), "power.sq", &["--filter", name, "--seed", &seed.to_string()]);
    assert_eq!(again.status, 1, "{}{}", again.stdout, again.stderr);
    o.stdout
}

fn power_passes(name: &str, runs: u32) {
    let o = sim(&trace_dir(), "power.sq", &["--filter", name, "--sim-runs", &runs.to_string()]);
    assert_eq!(o.status, 0, "{name}:\n{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(&format!("({runs} seeds,")), "{}", o.stdout);
}

/// A program that writes a file and renames it over the target with no sync is found by the power cut within 200 seeds; `write_atomic`'s steps (flush the
/// file, rename, flush the directory) pass 1,000.
#[test]
fn a_save_without_sync_is_found_by_a_power_cut_and_the_flushed_save_passes() {
    power_finds("finds: a save with no sync is damaged by a power cut", 200);
    power_passes("a save that flushes the file and the directory", 1000);
}

/// A program that calls `sync` again after a failure and believes the second answer is found within 200 seeds; the one that stops at the first failure passes.
#[test]
fn trusting_the_second_sync_after_a_failed_one_is_found_and_stopping_passes() {
    power_finds("finds: a program that calls sync again", 200);
    power_passes("a program that stops at the first failed sync", 1000);
}

/// 10,000 writes of 4 KiB at random places of a 64 MiB file take under 2 seconds (on the interpreter), the bytes are where they were written.
#[test]
fn writes_into_a_big_memory_file_cost_the_bytes_written() {
    let o = siq_in(&trace_dir(), &["run", "power_perf.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let ms: u64 = o.stdout.split(": ").nth(1).unwrap().split(" ms").next().unwrap().parse().unwrap();
    assert!(ms < 2000, "{}", o.stdout);
    assert!(o.stdout.contains("size 67108864") && o.stdout.contains("check 05050505"), "{}", o.stdout);
}

/// 9.233: `--keep-fs DIR` writes the memory file system of the failing seed under `DIR/seed-N` and the replay line names it; `--keep-all` does it for every seed.
#[test]
fn keep_fs_writes_the_disk_of_the_failing_seed_and_keep_all_every_seed() {
    let dir = common::scratch("sim-keep");
    let d = dir.to_string_lossy().to_string();
    let o = sim(&trace_dir(), "keep.sq", &["--filter", "a failing test with a disk", "--seed", "7", "--keep-fs", &d]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert_eq!(std::fs::read(dir.join("seed-7").join("x")).unwrap(), vec![9, 9], "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("seed-7"), "the replay line names the directory: {}", o.stdout);
    // A passing seed leaves nothing without --keep-all, and the disk after the cut is what --keep-all leaves.
    let dir2 = common::scratch("sim-keep-all");
    let d2 = dir2.to_string_lossy().to_string();
    let o = sim(&trace_dir(), "keep.sq", &["--filter", "a file synced and one", "--sim-runs", "3", "--keep-fs", &d2]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(!dir2.join("seed-1").exists());
    let o = sim(&trace_dir(), "keep.sq", &["--filter", "a file synced and one", "--sim-runs", "3", "--keep-fs", &d2, "--keep-all"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    for s in 1..=3 {
        assert_eq!(std::fs::read(dir2.join(format!("seed-{s}")).join("a").join("kept")).unwrap(), vec![1, 2, 3]);
    }
    // The run with the flag has the same trace hash as one without; the flags need --sim.
    let plain = sim(&trace_dir(), "keep.sq", &["--filter", "a file synced and one", "--sim-runs", "3", "--json"]);
    let kept = sim(&trace_dir(), "keep.sq", &["--filter", "a file synced and one", "--sim-runs", "3", "--keep-fs", &d2, "--keep-all", "--json"]);
    let hash = |s: &str| s.split("\"hash\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string();
    assert_eq!(hash(&plain.stdout), hash(&kept.stdout));
    assert_ne!(hash(&plain.stdout), "", "{}", plain.stdout);
    let o = siq_in(&trace_dir(), &["test", "keep.sq", "--keep-fs", &d2]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
}

/// 9.270: an HTTP client sends requests at random moments to servers that close idle connections at random, on `net.fake` under eight seeds (one
/// server, forty, two hundred): its pool never holds more connections than `max_idle`, and no GET, HEAD or PUT fails because a kept connection was dead.
#[test]
fn the_http_pool_keeps_its_cap_and_no_idempotent_request_fails_on_a_dead_kept_connection() {
    let o = sim(&trace_dir(), "http_pool.sq", &["--sim-runs", "8"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("(8 seeds"), "{}", o.stdout);
}

#[test]
fn a_test_says_how_the_simulation_treats_it() {
    // 9.528: `@sim(once)` runs one seed and the report says so, `@sim(clean)` has no faults, `@sim(off)` is listed as skipped (not as
    // passed) and `siq test` without `--sim` runs all of them.
    let dir = trace_dir();
    let o = sim(&dir, "control.sq", &[]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"every seed\" (100 seeds,"), "{}", o.stdout);
    assert!(o.stdout.contains("\"one seed is enough\" (1 seed (@sim(once)),"), "{}", o.stdout);
    assert!(o.stdout.contains("\"one seed and no faults\" (1 seed (@sim(once, clean)),"), "{}", o.stdout);
    assert!(o.stdout.contains("\"no fault in a clean test\" (100 seeds (@sim(clean)),"), "{}", o.stdout);
    assert!(o.stdout.contains("\"faults are on without the mark\" (100 seeds,"), "{}", o.stdout);
    assert!(o.stdout.contains("skip  control.sq \"a real socket\" (`@sim(off)`: not run under --sim)"), "{}", o.stdout);
    assert!(o.stdout.contains("9 passed, 0 failed, 1 skipped (`@sim(off)`)"), "{}", o.stdout);
    // `--seed` names the seed of a `once` test; `--verify` agrees with the clean world.
    let o = sim(&dir, "control.sq", &["--seed", "7", "--verify"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"one seed is enough\" (1 seed (@sim(once)),"), "{}", o.stdout);
    assert!(o.stdout.contains("\"every seed\" (1 seeds,"), "{}", o.stdout);
    // JSON: a skipped test is `skipped`, a marked one says its mode.
    let o = sim(&dir, "control.sq", &["--json"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"test\":\"a real socket\",\"ok\":true,\"skipped\":true,\"mode\":\"off\""), "{}", o.stdout);
    assert!(o.stdout.contains("\"mode\":\"once\"") && o.stdout.contains("\"mode\":\"once, clean\"") && o.stdout.contains("\"mode\":\"clean\""), "{}", o.stdout);
    assert!(o.stdout.contains("\"passed\":9,\"failed\":0,\"skipped\":1"), "{}", o.stdout);
    // Without `--sim` every test runs, the marked ones too.
    let o = siq_in(&dir, &["test", "control.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("10 passed, 0 failed") && !o.stdout.contains("skip"), "{}", o.stdout);
    // A strict conversation over `net.fake` passes every seed when it is `clean`, and fails on some seed without the mark.
    let o = sim(&dir, "control.sq", &["--filter", "strict conversation"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    for name in ["a strict conversation without the mark", "handle calls without the mark"] {
        let o = sim(&dir, "control_faults.sq", &["--filter", name]);
        assert_eq!(o.status, 1, "{name}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("simulated with seed "), "{}", o.stdout);
    }
    // The marks work in a module of a package that is not the main one.
    let work = common::scratch("sim-modes");
    for f in ["siq.toml", "src/main.sq", "src/other.sq"] {
        std::fs::create_dir_all(work.join(f).parent().unwrap()).unwrap();
        std::fs::copy(dir.join("pkg").join(f), work.join(f)).unwrap();
    }
    let o = siq_in(&work, &["test", "--sim"]);
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"once in a module\" (1 seed (@sim(once)),"), "{}", o.stdout);
    assert!(o.stdout.contains("skip  src/other.sq \"off in a module\""), "{}", o.stdout);
    assert!(o.stdout.contains("2 passed, 0 failed, 1 skipped"), "{}", o.stdout);
    // The same real socket without the mark is refused, as before.
    let o = sim(&dir, "control_real.sq", &[]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("simulated test touched the real net"), "{}", o.stdout);
}

/// `sim.active()`, `sim.faults()`, `sim.chance` and `sim.pick(-1)` outside `--sim`: on the interpreter, natively and on wasm they are
/// false, true, false and 0 (a program is never simulated there).
#[test]
fn the_questions_of_the_simulation_have_the_same_answers_without_it() {
    let src = "use std.sim\nfn main() {\n    print(\"{sim.active()} {sim.faults()} {sim.chance(2)} {sim.pick(-1)} {sim.pick(0)} {sim.pick(5)}\")\n}\n";
    let want = "false true false 0 0 0\n";
    let dir = common::scratch("sim-plain");
    std::fs::write(dir.join("plain.sq"), src).unwrap();
    let o = siq_in(&dir, &["run", "plain.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, want.to_string()), "{}", o.stderr);
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        let exe = dir.join(if cfg!(windows) { "plain.exe" } else { "plain" });
        let b = siq_in(&dir, &["build", "plain.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(b.status, 0, "{}", b.stderr);
        let ran = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want);
    }
    let module = dir.join("plain.wasm");
    let b = siq_in(&dir, &["build", "plain.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    if std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let script = root().join("compiler/tests/wasm_node.mjs");
        let ran = std::process::Command::new("node").arg("--no-warnings").arg(script).arg(&module).output().unwrap();
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.532: `try_send` and `is_closed`: a broadcast to a room one of whose members leaves passes on every seed, `send` on a closed channel
/// is still a trap, and a program prints the same on the interpreter and natively.
#[test]
fn a_closed_channel_can_be_asked_and_try_send_says_false() {
    let dir = trace_dir();
    let o = sim(&dir, "broadcast.sq", &[]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed") && o.stdout.contains("(100 seeds,"), "{}", o.stdout);
    let want = "true false\nfalse true some(1) none\n";
    let o = siq_in(&dir, &["run", "broadcast.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, want.to_string()), "{}", o.stderr);
    let work = common::scratch("sim-closed");
    std::fs::copy(dir.join("broadcast.sq"), work.join("broadcast.sq")).unwrap();
    std::fs::write(work.join("trap.sq"), "fn main() {\n    let q: task.Channel[Int] = task.channel()\n    q.close()\n    q.send(1)\n}\n").unwrap();
    let o = siq_in(&work, &["run", "trap.sq"]);
    assert_ne!(o.status, 0, "{}", o.stdout);
    assert!(o.stderr.contains("send on a closed channel"), "{}", o.stderr);
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        let exe = work.join(if cfg!(windows) { "b.exe" } else { "b" });
        let b = siq_in(&work, &["build", "broadcast.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(b.status, 0, "{}", b.stderr);
        let ran = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want);
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// 9.534: over `net.fake` each connection between two tasks has a peer address: a server sees `127.0.0.1:32768` and up (one more for each
/// connection), `Request.remote_addr()` says it, and a table keyed by it has one entry for each of three clients, with and without `--sim`.
#[test]
fn the_fake_network_gives_every_peer_an_address() {
    let dir = trace_dir();
    let o = siq_in(&dir, &["test", "peers.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
    let o = sim(&dir, "peers.sq", &["--verify"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 0 failed"), "{}", o.stdout);
}

/// 9.553: five replicas of `std.crdt` types gossip over a duplicating, reordering network with a cut that heals (`examples/sim/gossip.sq`): they end equal on
/// 300 seeds, and the same program with a join that is not commutative on ties (the constant `LOSE_THE_TIE_RULE` flipped) is found within 200 seeds.
#[test]
fn gossiping_replicas_converge_and_a_join_that_loses_the_tie_rule_is_found() {
    let dir = examples();
    let o = sim(&dir, "gossip.sq", &["--sim-runs", "300"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("(300 seeds,"), "{}", o.stdout);
    let text = std::fs::read_to_string(dir.join("gossip.sq")).unwrap().replace("\r\n", "\n");
    assert!(text.contains("const LOSE_THE_TIE_RULE:Bool=false"));
    let work = common::scratch("gossip-mutant");
    std::fs::write(work.join("gossip.sq"), text.replace("const LOSE_THE_TIE_RULE:Bool=false", "const LOSE_THE_TIE_RULE:Bool=true")).unwrap();
    let m = sim(&work, "gossip.sq", &["--sim-runs", "200"]);
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(m.status, 1, "{}{}", m.stdout, m.stderr);
    assert!(m.stdout.contains("assertion failed: equal(rs)") && m.stdout.contains("simulated with seed"), "{}", m.stdout);
}

// ---- 9.664: `--sim-race`, steps of tasks that overlap ----

/// The old code of `std.task`, one fault at a time, as edits of its current text (each anchor must be there exactly once, so the test breaks loudly when `task.sq` moves):
/// the five races found natively (9.632: 1 to 4, 9.650: 5), and the two files before those fixes (`old`: before 9.632 and 9.650, `twohold`: before 9.650).
fn race_mutations() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    let nodetach = ("t=task.sys_detach(own t,next)\nlet drop=t.drop[next]", "let drop=t.drop[next]");
    // (A cancelled task stays in the line of a channel, and the next look knows it by `sys_waits`.)
    let nosenders = (
        "let v=q.take()\nif q.giver>=0{\n",
        "let v=q.take()\nif q.giver>=0{\nst.next[q.giver&task.SLOT]=-2-q.giver\nst.waiting[q.giver&task.SLOT]=true\n",
    );
    let gap1 = ("t=task.sys_cancel_owned(own t,next)\nif r>0{\ndrop(r,task.Turn.Step)", "t=task.sys_cancel_owned(own t,next)\ntask.sys_put(own t)\nif r>0{\ndrop(r,task.Turn.Step)");
    let gap2 = ("=task.sys_unbox(-2-r)\n}\nt=task.sys_finish_cancelled(own t,next)", "=task.sys_unbox(-2-r)\n}\nt=task.sys_state()\nt=task.sys_finish_cancelled(own t,next)");
    let twohold = (
        "if self.cap==0 or q.n<self.cap{\nq.put(own v)\n",
        "if self.cap==0 or q.n<self.cap{\ncell.sys_put(own q)\ntask.sys_put(own st)\nst=task.sys_state()\nq=cell.sys_take_in_place(cell)\nq.put(own v)\n",
    );
    // The step that ends is no longer counted as running when its frame is released outside the scheduler: no false deadlock, only the shared cancel flag.
    let flag2 = ("=task.sys_unbox(-2-r)\n}\nt=task.sys_finish_cancelled(own t,next)", "=task.sys_unbox(-2-r)\n}\nt=task.sys_state()\nt.running-=1\nt=task.sys_finish_cancelled(own t,next)");
    let flag3 = ("t.running-=1\nt.active[next]=false", "if not t.cancelled[next]{\nt.running-=1\n}\nt.active[next]=false");
    // Without the place at the cancel flag only the false deadlock of the release outside the scheduler is left.
    let norace = (
        "task.sys_set_cancel_flag(task.sys_worker()+1)\ntask.sys_race_point()\nlet _r=e()\ntask.sys_race_point()\ntask.sys_set_cancel_flag(0)",
        "task.sys_set_cancel_flag(task.sys_worker()+1)\nlet _r=e()\ntask.sys_set_cancel_flag(0)",
    );
    // The clock task of a deadline that is cancelled in the middle of its step is not marked.
    let noclock = ("st.cancelled[id]=true\nif st.active[id]{\ntask.sys_put(own st)\nreturn\n}\n", "if st.active[id]{\ntask.sys_put(own st)\nreturn\n}\nst.cancelled[id]=true\n");
    vec![
        ("a deadline whose body ended waits for its whole time", vec![noclock]),
        ("a task cancelled in the middle of its step stays in a waiting list (9.632, 1)", vec![nodetach]),
        ("a deadline leaves its sender in the list of senders (9.632, 2)", vec![nosenders]),
        ("the end of a cancelled step and its note are two holds: a false deadlock (9.632, 3)", vec![gap1, gap2, norace]),
        ("two threads release frames at once and share the cancel flag (9.632, 4)", vec![gap1, flag2, flag3]),
        ("a bounded channel is looked at and filled in two holds (9.650)", vec![twohold]),
        ("std.task before 9.632 and 9.650", vec![nodetach, nosenders, gap1, gap2, twohold]),
    ]
}

fn mutated_std(tag: &str, edits: &[(&str, &str)]) -> PathBuf {
    let std = std_copy(tag);
    let file = std.join("task.sq");
    let mut text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
    for (old, new) in edits {
        assert_eq!(text.matches(old).count(), 1, "the anchor of the mutation is not once in task.sq: {old}");
        text = text.replacen(old, new, 1);
    }
    std::fs::write(&file, text).unwrap();
    std
}

fn race_dir() -> PathBuf {
    let dir = common::scratch("sim-race-tasks");
    std::fs::copy(trace_dir().join("race_tasks.sq"), dir.join("race_tasks.sq")).unwrap();
    dir
}

/// The failing seed and test name of the first `FAIL` of a run, and its whole failure text.
fn first_failure(o: &Out) -> (String, String) {
    let at = o.stdout.find("FAIL  race_tasks.sq \"").unwrap_or_else(|| panic!("no FAIL line:\n{}{}", o.stdout, o.stderr));
    let rest = &o.stdout[at + "FAIL  race_tasks.sq \"".len()..];
    let name = rest[..rest.find('"').unwrap()].to_string();
    let end = rest.find("(generator").map(|i| i + rest[i..].find(')').unwrap() + 1).unwrap_or_else(|| panic!("no replay line:\n{}", o.stdout));
    let block = &rest[..end];
    let seed = block.split("--seed ").nth(1).unwrap().split('`').next().unwrap().trim().to_string();
    assert!(block.contains("--sim-race --seed"), "the replay line leaves out --sim-race: {block}");
    (name, format!("{seed}\n{block}"))
}

/// 9.664, the acceptance test of the model: the races the native threads found in `std.task` (9.632, 9.650) were not found by `--sim` (it passes on the old code), and
/// `--sim-race` finds each with a seed that replays; on the code as fixed it passes 300 seeds and `--verify` agrees with itself.
#[test]
fn a_simulation_with_overlapping_steps_finds_the_races_native_threads_found() {
    let dir = race_dir();
    let current = root().join("compiler/std");
    let current_s = current.to_string_lossy().into_owned();
    let o = siq_in(&dir, &["test", "race_tasks.sq", "--sim", "--sim-race", "--sim-runs", "300", "--std", &current_s]);
    assert_eq!(o.status, 0, "the fixed code fails under --sim-race:\n{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("18 passed, 0 failed") && o.stdout.contains("(300 seeds,"), "{}", o.stdout);
    let o = siq_in(&dir, &["test", "race_tasks.sq", "--sim", "--sim-race", "--verify", "--sim-runs", "60", "--std", &current_s]);
    assert_eq!(o.status, 0, "--verify under --sim-race:\n{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("not reproducible"), "{}", o.stdout);
    for (n, (what, edits)) in race_mutations().iter().enumerate() {
        let std = mutated_std(&format!("sim-race-mutant-{n}"), edits);
        let std_s = std.to_string_lossy().into_owned();
        // The simulation without overlap runs the old code through 300 seeds and finds nothing.
        let plain = siq_in(&dir, &["test", "race_tasks.sq", "--sim", "--sim-runs", "300", "--std", &std_s]);
        assert_eq!(plain.status, 0, "{what}: plain --sim failed (the model was not needed):\n{}{}", plain.stdout, plain.stderr);
        // With overlap a seed fails, and the same seed fails the same way, with the same trace.
        let race = siq_in(&dir, &["test", "race_tasks.sq", "--sim", "--sim-race", "--sim-runs", "300", "--std", &std_s]);
        assert_eq!(race.status, 1, "{what}: --sim-race passed 300 seeds:\n{}{}", race.stdout, race.stderr);
        let (name, text) = first_failure(&race);
        let (seed, block) = text.split_once('\n').unwrap();
        let again = siq_in(&dir, &["test", "race_tasks.sq", "--sim", "--sim-race", "--seed", seed, "--filter", &name, "--std", &std_s]);
        assert_eq!(again.status, 1, "{what}: seed {seed} did not replay:\n{}{}", again.stdout, again.stderr);
        let (name2, text2) = first_failure(&again);
        assert_eq!((name2, text2.split_once('\n').unwrap().1.to_string()), (name, block.to_string()), "{what}: the replay of seed {seed} differs");
        let _ = std::fs::remove_dir_all(&std);
    }
}

/// A wake that comes when the wait it was for is over (`task.sys_unpark` after the time of an `accept` ran out) ends no other wait of the task: a `sleep` lasts, and a task that waits
/// in a list is made ready once. `std.task` without the rule fails four of the tests on a seed; the two that wait at a channel pass, since a task that was woken wrongly looks again and
/// is not in the line twice (`sys_waits`).
#[test]
fn a_wake_that_comes_too_late_ends_no_other_wait() {
    let run = |std: &str, extra: &[&str]| {
        let mut args = vec!["test", "late_wake.sq", "--sim", "--std", std];
        args.extend_from_slice(extra);
        siq_in(&trace_dir(), &args)
    };
    let current = root().join("compiler/std").to_string_lossy().into_owned();
    for how in [&["--sim-race", "--sim-runs", "300"][..], &["--sim-runs", "100"][..], &["--sim-race", "--native", "--sim-runs", "20"][..]] {
        let o = run(&current, how);
        assert_eq!(o.status, 0, "{how:?}\n{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("7 passed, 0 failed"), "{how:?}\n{}", o.stdout);
    }
    let old = mutated_std("sim-late-wake", &[("if not st.parked[id]{\ntask.sys_put(own st)\nreturn\n}\n", "")]);
    let o = run(&old.to_string_lossy(), &["--sim-race", "--sim-runs", "300"]);
    let _ = std::fs::remove_dir_all(&old);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("3 passed, 4 failed"), "{}", o.stdout);
}

/// 9.664: a program that does not ask for `--sim-race` runs as before (the flag needs `--sim`), and the trace of a seed with it is another run, the same on every host.
#[test]
fn sim_race_needs_sim_and_changes_the_run_only_when_asked() {
    let dir = race_dir();
    let o = siq_in(&dir, &["test", "race_tasks.sq", "--sim-race"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--sim-race needs --sim"), "{}", o.stderr);
    let (plain, _) = hash_of(&dir, "race_tasks.sq", "a cancel races a send", "7", None, false);
    let (raced, _) = hash_of(&dir, "race_tasks.sq", "a cancel races a send", "7", None, true);
    let (again, _) = hash_of(&dir, "race_tasks.sq", "a cancel races a send", "7", None, true);
    assert_ne!(plain, raced);
    assert_eq!(raced, again);
}

/// 9.690: `task.select` takes the first ready channel in list order natively and in the interpreter without `--sim` (the documented rule), and under
/// `--sim` the seed picks among the ready channels: a program that trusts the order fails with some seed and the seed replays it; a program
/// that takes every ready channel passes every seed; with one ready channel there is no draw.
#[test]
fn select_is_a_draw_under_sim_only() {
    let dir = trace_dir();
    let trusting = "a program that trusts the first ready channel";
    let plain = siq_in(&dir, &["test", "select_order.sq"]);
    assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
    if cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        let native = siq_in(&dir, &["test", "select_order.sq", "--native"]);
        assert_eq!(native.status, 0, "{}{}", native.stdout, native.stderr);
    }
    let o = sim(&dir, "select_order.sq", &["--filter", trusting]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    let marker = "simulated with seed ";
    let at = o.stdout.find(marker).unwrap_or_else(|| panic!("no seed:\n{}{}", o.stdout, o.stderr));
    let seed: u32 = o.stdout[at + marker.len()..].split(':').next().unwrap().parse().unwrap();
    let again = sim(&dir, "select_order.sq", &["--filter", trusting, "--seed", &seed.to_string()]);
    assert_eq!(again.status, 1, "{}{}", again.stdout, again.stderr);
    assert_eq!(again.stdout, o.stdout);
    // Both places are reached: some seed passes and some seed fails.
    let mut seen = [false, false];
    for s in 1..=24u32 {
        let r = sim(&dir, "select_order.sq", &["--filter", trusting, "--seed", &s.to_string()]);
        seen[(r.status == 0) as usize] = true;
    }
    assert_eq!(seen, [true, true]);
    for name in ["a program that takes every ready channel", "one ready channel among empty ones"] {
        let ok = sim(&dir, "select_order.sq", &["--filter", name, "--sim-runs", "200"]);
        assert_eq!(ok.status, 0, "{name}:\n{}{}", ok.stdout, ok.stderr);
        assert!(ok.stdout.contains("(200 seeds,"), "{}", ok.stdout);
    }
    let three = sim(&dir, "select_order.sq", &["--filter", "a draw among three ready channels", "--sim-runs", "200"]);
    assert_eq!(three.status, 1, "{}{}", three.stdout, three.stderr);
}

/// 9.861: a `--sim` failure on a test without `@sim(clean)` hints `@sim(clean)`, and touching the real fs hints `fs.memory()`.
#[test]
fn sim_failure_hints_clean_and_real_fs_hints_fs_memory() {
    let fixture = "use std.fs\ntest \"fixed\" {\n    with fs = fs.memory() {\n        let r = fs.write_text(\"a.txt\", \"hi\")\n        assert r.is_ok()\n    }\n}\n";
    let dir1 = common::program("sim_clean_hint.sq", fixture);
    let fail = sim(&dir1, "sim_clean_hint.sq", &[]);
    assert_eq!(fail.status, 1, "{}{}", fail.stdout, fail.stderr);
    assert!(fail.stdout.contains("@sim(clean)"), "{}", fail.stdout);
    let clean = format!("@sim(clean)\n{}", fixture.replacen("use std.fs\n", "", 1));
    let dir1b = common::program("sim_clean_ok.sq", &format!("use std.fs\n{clean}"));
    let ok = sim(&dir1b, "sim_clean_ok.sq", &[]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    let real_fs = "use std.fs\ntest \"disk\" {\n    let r = fs.read_text(\"missing.txt\")\n    assert r.is_err()\n}\n";
    let dir2 = common::program("sim_fs_hint.sq", real_fs);
    let fs_fail = sim(&dir2, "sim_fs_hint.sq", &[]);
    assert_eq!(fs_fail.status, 1, "{}{}", fs_fail.stdout, fs_fail.stderr);
    assert!(fs_fail.stdout.contains("fs.memory()"), "{}", fs_fail.stdout);
    let _ = std::fs::remove_dir_all(&dir1);
    let _ = std::fs::remove_dir_all(&dir1b);
    let _ = std::fs::remove_dir_all(&dir2);
}

/// The note of a failed `--sim` test names what the seed did in that run, on the interpreter and natively alike: `@sim(clean)` is advised
/// only when a fault fired, latency and the order of tasks are named as what `clean` does not turn off, and a failure with neither has none.
#[test]
fn sim_failure_notes_name_what_the_seed_did() {
    let src = r#"use std.fs
use std.task
use std.time

test "plain" {
    assert 1 == 2
}

test "latency" {
    let t = time.now()
    task.sleep(25)
    assert time.elapsed(t).millis() == 25
}

@sim(clean)
test "clean latency" {
    let t = time.now()
    task.sleep(25)
    assert time.elapsed(t).millis() == 25
}

test "fault" {
    with fs = fs.memory() {
        for i in 0..200 {
            fs.write_text("a", "x").unwrap()
        }
    }
}

test "order" {
    let log: Shared[List[Int]] = Shared.new([])
    task.scope(|s| {
        let a = s.spawn(|| log.update(|l| {
            var x = l
            x.push(1)
            x
        }))
        let b = s.spawn(|| log.update(|l| {
            var x = l
            x.push(2)
            x
        }))
        a.join()
        b.join()
    })
    assert log.get().len() == 3
}
"#;
    let dir = common::program("sim_notes.sq", src);
    let fault = "note: the seed injected a fault; if this test expects none, mark it `@sim(clean)`";
    let late = "note: the seed added latency to `task.sleep`; `@sim(clean)` does not turn that off";
    let order = "note: the seed chose the order of tasks; `@sim(clean)` does not turn that off";
    for native in [false, true] {
        for (test, notes) in [("plain", vec![]), ("latency", vec![late]), ("clean latency", vec![late]), ("fault", vec![fault]), ("order", vec![order])] {
            let mut args = vec!["--filter", test, "--seed", "1"];
            if native {
                args.push("--native");
            }
            // "latency" is also a part of the name of "clean latency": both fail the same way, with the one note each.
            let o = sim(&dir, "sim_notes.sq", &args);
            assert_eq!(o.status, 1, "{test} {native}: {}{}", o.stdout, o.stderr);
            let got: Vec<&str> = o.stdout.lines().map(str::trim).filter(|l| l.starts_with("note: the seed")).collect();
            let want = if test == "latency" { vec![late, late] } else { notes };
            assert_eq!(got, want, "{test} {native}: {}", o.stdout);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 9.664: `--sim-race` also switches between the `Shared` and `Atomic` operations of the program; the lock order of `siq test` ----

/// A get and a set of one task with another task between them: `--sim` passes 100 seeds, `--sim-race` finds every lost update of
/// `cell_races.sq` within them and the seed replays; the correct programs of `cell_ok.sq` pass 300.
#[test]
fn a_simulation_switches_tasks_between_shared_and_atomic_operations() {
    let dir = trace_dir();
    let plain = sim(&dir, "cell_races.sq", &["--sim-runs", "100"]);
    assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
    let raced = sim(&dir, "cell_races.sq", &["--sim-race", "--sim-runs", "100"]);
    assert_eq!(raced.status, 1, "{}{}", raced.stdout, raced.stderr);
    assert!(raced.stdout.contains("0 passed, 3 failed"), "{}{}", raced.stdout, raced.stderr);
    let again = sim(&dir, "cell_races.sq", &["--sim-race", "--sim-runs", "100"]);
    assert_eq!(again.stdout.matches("simulated with seed").count(), 3);
    let ok = sim(&dir, "cell_ok.sq", &["--sim-race", "--sim-runs", "300"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
}

/// Two locks taken in opposite orders by two tasks are reported on the one thread of the interpreter, with and without `--sim`, and no
/// program that cannot deadlock is (`lock_order.sq`).
#[test]
fn siq_test_reports_two_orders_of_the_same_locks() {
    let dir = trace_dir();
    for args in [&["test", "lock_order.sq"][..], &["test", "lock_order.sq", "--sim", "--sim-runs", "20"], &["test", "lock_order.sq", "--sim", "--sim-race", "--sim-runs", "20"]] {
        let o = siq_in(&dir, args);
        assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("15 passed, 8 failed"), "{args:?}: {}{}", o.stdout, o.stderr);
        let reports = o.stdout.lines().filter(|l| l.starts_with("FAIL") && l.contains(": lock order: ")).count();
        assert_eq!(reports, 8, "{args:?}: {}", o.stdout);
        assert!(!o.stdout.contains("is fine\":"), "{args:?}: {}", o.stdout);
    }
}

/// A connection is a stream: a program that reads a length and then that many bytes passes every seed (refused and timed-out connects and
/// partitions end it with an error, never with other bytes).
#[test]
fn a_length_prefixed_message_over_a_simulated_connection_is_whole_or_an_error() {
    let out = siq_in(&trace_dir(), &["test", "stream.sq", "--sim"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
}
