//! Regression tests for SP.10: `lower` must scale linearly with the number of live values
//! carried across `if`/`else` chains into a loop, instead of emitting O(N^2) trivial block
//! parameters and spending O(N^3) time copying terminator argument lists.
//!
//! Two checks:
//! - `lower_emitted_values_grow_linearly_around_a_loop`: load-independent counter test using
//!   `siq build --no-opt --time-passes` (`values:` emitted by `lower` before optimization) at
//!   N = 400 and N = 800 for both `let` and `var` bindings, plus runtime output verification at
//!   N = 30.
//! - `lower_time_grows_linearly_with_loop_live_values`: interleaved A/B wall-time check of the
//!   `lower` row of `siq build --time-passes` at N = 800 and N = 1,600 (SP.10 gate: 1,600 groups
//!   under 15 s).

mod common;

use std::process::Command;

fn program_with_loop(n: usize, use_var: bool) -> String {
    let kw = if use_var { "var" } else { "let" };
    let mut s = String::from("fn main(){\nvar t=0\n");
    for k in 0..n {
        s.push_str(&format!("{kw} a{k}=t+{k}\nif a{k}%3==0{{\nt+=a{k}\n}}else{{\nt+=1\n}}\n"));
    }
    s.push_str("var sum=0\nvar round=0\nwhile round<2{\nround+=1\n");
    for k in 0..n {
        s.push_str(&format!("sum+=a{k}\n"));
    }
    s.push_str("}\nprint(\"{sum} {t}\")\n}\n");
    s
}

fn expected_output(n: usize) -> String {
    let mut t: i64 = 0;
    let mut vals = Vec::with_capacity(n);
    for k in 0..n {
        let ak = t + k as i64;
        vals.push(ak);
        if ak % 3 == 0 {
            t += ak;
        } else {
            t += 1;
        }
    }
    let mut sum: i64 = 0;
    for _ in 0..2 {
        for &ak in &vals {
            sum += ak;
        }
    }
    format!("{sum} {t}")
}

fn lower_noopt_values(tag: &str, src: &str) -> usize {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let o = common::output_within(
        Command::new(common::siq())
            .current_dir(&dir)
            .args(["build", "--no-opt", "--time-passes", "-o", "m.exe", "m.sq"]),
    )
    .unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "{out}");
    let row = out
        .lines()
        .find(|l| l.trim_start().starts_with("values:"))
        .unwrap_or_else(|| panic!("no values row:\n{out}"));
    row.split_whitespace().last().unwrap().parse().unwrap()
}

fn lower_ms_once(dir: &std::path::Path) -> f64 {
    let o = common::output_within(
        Command::new(common::siq())
            .current_dir(dir)
            .args(["build", "--time-passes", "-o", "m.exe", "m.sq"]),
    )
    .unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "{out}");
    let row = out
        .lines()
        .find(|l| {
            let t = l.trim_start();
            t.starts_with("lower") && !t.starts_with("lowerings")
        })
        .unwrap_or_else(|| panic!("no lower row:\n{out}"));
    row.split_whitespace().rev().skip_while(|w| *w != "ms").nth(1).unwrap().parse().unwrap()
}

#[test]
fn lower_emitted_values_grow_linearly_around_a_loop() {
    for (label, use_var) in [("let", false), ("var", true)] {
        let small = lower_noopt_values(&format!("lower-scale-{label}-400"), &program_with_loop(400, use_var));
        let large = lower_noopt_values(&format!("lower-scale-{label}-800"), &program_with_loop(800, use_var));
        // Linear growth doubles (~2.0x); the pre-fix quadratic blowup was ~3.8x.
        assert!(
            (large as f64) < 2.2 * (small as f64),
            "lower ({label}) emitted values grew superlinearly: {small} at 400, {large} at 800"
        );

        // Verify semantic correctness on a non-overflowing size.
        let dir = common::scratch(&format!("lower-scale-{label}-run"));
        std::fs::write(dir.join("m.sq"), program_with_loop(30, use_var)).unwrap();
        let build = common::output_within(
            Command::new(common::siq())
                .current_dir(&dir)
                .args(["build", "-o", "m.exe", "m.sq"]),
        )
        .unwrap();
        assert!(build.status.success(), "{}", common::text(&build.stderr));
        let run = common::output_within(&mut Command::new(dir.join("m.exe"))).unwrap();
        assert!(run.status.success(), "{}", common::text(&run.stderr));
        assert_eq!(common::text(&run.stdout).trim(), expected_output(30));
    }
}

#[test]
fn lower_time_grows_linearly_with_loop_live_values() {
    let dir_small = common::scratch("lower-scale-time-800");
    let dir_large = common::scratch("lower-scale-time-1600");
    std::fs::write(dir_small.join("m.sq"), program_with_loop(800, false)).unwrap();
    std::fs::write(dir_large.join("m.sq"), program_with_loop(1600, false)).unwrap();

    // Interleaved A/B rounds to reduce shared-machine load bias.
    let mut small = f64::MAX;
    let mut large = f64::MAX;
    for _ in 0..2 {
        small = small.min(lower_ms_once(&dir_small));
        large = large.min(lower_ms_once(&dir_large));
    }
    assert!(large < 15_000.0, "lower at 1600 groups exceeded 15 s gate: {large} ms");
    assert!(
        large < 4.0 * small.max(20.0),
        "lower time grew superlinearly: {small} ms at 800, {large} ms at 1600"
    );
}
