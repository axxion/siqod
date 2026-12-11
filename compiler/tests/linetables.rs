//! The line tables of the compiler (9.331): `sir.line_of` finds a file and a line by binary search, and `Lw.locate_at` counts a line and a column of an
//! `assert` from a table of the line feeds made once. `siq selfcheck-lines` compares the first with the scan it replaced on every position of files of 1,
//! 2 and 100,000 lines (and of several files, with gaps, empty ones, ones that touch) at the first byte, a line feed, the last byte and outside; the test
//! here runs it, and a program whose `assert` fails far down a long file says the line and the column it always did.

mod common;

use std::process::Command;

#[test]
fn the_binary_search_gives_what_the_scan_gave() {
    let o = common::output_within(Command::new(common::siq()).current_dir(common::root()).arg("selfcheck-lines")).unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    assert!(o.status.success(), "{out}");
    let fails: Vec<&str> = out.lines().filter(|l| l.starts_with("FAIL")).collect();
    assert!(fails.is_empty(), "{}", fails.join("\n"));
    assert!(out.lines().filter(|l| l.starts_with("ok ")).count() >= 11, "{out}");
}

#[test]
fn an_assert_far_down_a_file_says_its_line_and_column() {
    let dir = common::scratch("linetables-assert");
    let mut src = String::from("fn main(){\nlet a=1\n");
    for k in 0..4000 {
        src.push_str(&format!("let v{k}=a+{k}\n"));
    }
    src.push_str("    assert v3999==0\n}\n");
    let file = dir.join("m.sq");
    std::fs::write(&file, &src).unwrap();
    let o = common::output_within(Command::new(common::siq()).current_dir(&dir).args(["run", "m.sq"])).unwrap();
    let out = format!("{}{}", common::text(&o.stdout), common::text(&o.stderr));
    // The line is 4003 (`fn main`, `let a`, 4000 lets, then the assert) and the column is that of `assert` after 4 spaces.
    assert!(out.contains("m.sq:4003:5"), "{out}");
}
