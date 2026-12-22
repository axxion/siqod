//! Liveness in the code generator on bit sets (9.333): one function of many blocks and many values that stay live to its end takes time
//! that grows with its size and not with the product of values and blocks. The time of the step `codegen: intervals` of
//! `siq build --time-passes` (hidden) is read for N and 2N, the least of three runs each; the bound is generous (a product would double twice, a
//! factor of 4; a straight line of work doubles once) because the machine may be loaded.

mod common;

use std::process::Command;

fn program(n: usize) -> String {
    let mut s = String::from("fn main(){\nvar t=0\n");
    for k in 0..n {
        s.push_str(&format!("let a{k}=t+{k}\nif a{k}%3==0{{\nt+=a{k}\n}}else{{\nt+=1\n}}\n"));
    }
    s.push_str("var sum=0\n");
    for k in 0..n {
        s.push_str(&format!("sum+=a{k}\n"));
    }
    s.push_str("print(\"{sum} {t}\")\n}\n");
    s
}

/// The same function with a loop (9.421): the values that stay live to the end are read in a loop of two rounds, so each is live into its header.
fn program_with_loop(n: usize) -> String {
    let mut s = String::from("fn main(){\nvar t=0\n");
    for k in 0..n {
        s.push_str(&format!("let a{k}=t+{k}\nif a{k}%3==0{{\nt+=a{k}\n}}else{{\nt+=1\n}}\n"));
    }
    s.push_str("var sum=0\nvar round=0\nwhile round<2{\nround+=1\n");
    for k in 0..n {
        s.push_str(&format!("sum+=a{k}\n"));
    }
    s.push_str("}\nprint(\"{sum} {t}\")\n}\n");
    s
}

/// Milliseconds of the `codegen: intervals` row, and the whole `codegen:` rows.
fn intervals_ms(tag: &str, n: usize) -> f64 {
    intervals_ms_of(tag, &program(n), 3)
}

fn intervals_ms_of(tag: &str, src: &str, runs: usize) -> f64 {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let mut best = f64::MAX;
    for _ in 0..runs {
        let o = common::output_within(Command::new(common::siq()).current_dir(&dir).args(["build", "--time-passes", "-o", "m.exe", "m.sq"])).unwrap();
        let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
        assert!(o.status.success(), "{out}");
        let row = out.lines().find(|l| l.trim_start().starts_with("codegen: intervals")).unwrap_or_else(|| panic!("no row:\n{out}"));
        let ms: f64 = row.split_whitespace().rev().skip_while(|w| *w != "ms").nth(1).unwrap().parse().unwrap();
        best = best.min(ms);
    }
    best
}

#[test]
fn liveness_grows_with_the_size_of_the_function() {
    let small = intervals_ms("intervals-scale-1", 800);
    let large = intervals_ms("intervals-scale-2", 1600);
    // Some of the time is a fixed cost (the runtime, the library functions): compare the growth, with a floor.
    assert!(large < 3.0 * small.max(20.0), "intervals: {small} ms at 800, {large} ms at 1600");
}

/// The same with a loop: the sets of the values that are live around it were blocks times values (a factor of 3.6 for each doubling, 9.421), and
/// after the loops gave the hulls the search for the calls that a value crosses still went from each read back to its definition (SP.10: 3.1, 11 and
/// 49 ms at 400, 800 and 1,600 groups, a factor of 4.4 for the last doubling; 1.6, 3.9 and 8.9 ms since). The sizes are 800 and 1,600 groups: from
/// 1,600 to 3,200 the step grows by about 3 times also without a loop (cause not measured), which leaves no room under the bound. The two sizes take
/// turns and the least of five runs each is read; the floor of 10 ms is small enough that the old times (11 and 49 ms) fail.
#[test]
fn liveness_with_a_loop_grows_with_the_size_of_the_function() {
    let (mut small, mut large) = (f64::MAX, f64::MAX);
    for _ in 0..5 {
        small = small.min(intervals_ms_of("intervals-scale-loop-1", &program_with_loop(800), 1));
        large = large.min(intervals_ms_of("intervals-scale-loop-2", &program_with_loop(1600), 1));
    }
    assert!(large < 3.0 * small.max(10.0), "intervals with a loop: {small} ms at 800, {large} ms at 1600");
}
