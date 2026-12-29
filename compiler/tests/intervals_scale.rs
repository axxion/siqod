//! Liveness in the code generator on bit sets (9.333): one function of many blocks and many values that stay live to its end takes time
//! that grows with its size and not with the product of values and blocks. The time of the step `codegen: intervals` of
//! `siq build --time-passes` (hidden) is read for 200 and 800 groups, in turns, the least of seven runs each. A step in proportion to the size takes
//! 4 times as long for the larger one and a product 16 times. The sizes are small on purpose: the sets are blocks times values bits, 2.5 MiB at 800
//! groups and 10 MiB at 1,600, and where they leave the share of the cache that a busy machine gives the step, its time grew 5 to 6 times from 800 to
//! 1,600 (and 2 times from 1,600 to 3,200), which says nothing about the algorithm.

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

/// Milliseconds of the row `step` of the table.
fn step_ms(step: &str, tag: &str, src: &str) -> f64 {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let o = common::output_within(Command::new(common::siq()).current_dir(&dir).args(["build", "--time-passes", "-o", "m.exe", "m.sq"])).unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "{out}");
    let row = out.lines().find(|l| l.trim_start().starts_with(step)).unwrap_or_else(|| panic!("no row:\n{out}"));
    row.split_whitespace().rev().skip_while(|w| *w != "ms").nth(1).unwrap().parse().unwrap()
}

/// The step at 800 groups takes less than `most` times what it takes at 200 (the floor of half a millisecond is for the tenths the table is printed in).
fn grows_linearly(what: &str, step: &str, tag: &str, most: f64, program: fn(usize) -> String) {
    let (mut small, mut large) = (f64::MAX, f64::MAX);
    for _ in 0..7 {
        small = small.min(step_ms(step, &format!("{tag}-1"), &program(200)));
        large = large.min(step_ms(step, &format!("{tag}-2"), &program(800)));
    }
    assert!(large < most * small.max(0.5), "{what}: {small} ms at 200, {large} ms at 800");
}

#[test]
fn liveness_grows_with_the_size_of_the_function() {
    grows_linearly("intervals", "codegen: intervals", "intervals-scale", 11.0, program);
}

/// The same with a loop: the sets of the values that are live around it were blocks times values (a factor of 3.6 for each doubling, 9.421), and
/// after the loops gave the hulls the search for the calls that a value crosses still went from each read back to its definition (SP.10). Without
/// the cut of that search the factor here was 21 on a loaded machine, with it 7.
#[test]
fn liveness_with_a_loop_grows_with_the_size_of_the_function() {
    grows_linearly("intervals with a loop", "codegen: intervals", "intervals-scale-loop", 11.0, program_with_loop);
}

/// The step that writes the code (9.1158): each trap looked for its stub among all the stubs of the function, each `if` that selects a value read every block
/// of it, and each edge searched the order of the blocks for its target. At 800 groups it took 50 times what it took at 200; at 3,200 it takes 0.05 s in place of 5.7.
#[test]
fn the_code_is_written_in_time_that_grows_with_the_size_of_the_function() {
    grows_linearly("emit", "codegen: emit", "emit-scale", 25.0, program);
}
