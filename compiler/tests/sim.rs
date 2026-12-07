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
}

#[test]
fn a_simulated_loopback_replays_and_the_seed_cuts_links_and_repeats_chunks() {
    // 7.8c: a listener and connections between tasks over `net.fake`: one seed gives one conversation, every time; across seeds some
    // conversations are clean, some meet a partitioned link (a `Timeout` and no more answers) and some a chunk that arrived twice.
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
        seen.insert(first);
    }
    assert!(seen.len() >= 8, "24 seeds made {} different conversations:\n{seen:#?}", seen.len());
    assert!(clean >= 2 && timeouts >= 2 && doubled >= 1, "clean {clean}, timeouts {timeouts}, doubled {doubled}:\n{seen:#?}");
    // Without `--sim` nothing is cut or repeated.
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
