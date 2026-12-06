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
