//! 9.817 (`opt.switch_table`): a `switch` whose targets only make a constant and jump to one join block is a read of a table of bytes
//! (a text constant) after a test of the range of the key. `tests/lib/switch_table.out` was recorded by the interpreter without the
//! optimizer; the lines are the same on the interpreter with the optimizer and with `--always-copy` and natively with the optimizer,
//! with the leak check and without it. Keys at the edges, outside the span, a key no arm names, the default, negative keys.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("lib/switch_table.sq");
const WANT: &str = include_str!("lib/switch_table.out");

#[test]
fn the_table_reads_answer_alike_on_the_interpreter() {
    for flags in [vec![], vec!["--always-copy"], vec!["--no-opt"]] {
        let got = common::interp_named("switch_table.sq", &lf(SRC), &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), lf(WANT), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_table_reads_answer_alike_natively() {
    for flags in [vec![], vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("switch_table", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The text of function `name` of `siq sir` (without the others).
fn func(text: &str, name: &str) -> String {
    let head = format!("fn {name} -> ");
    text.split("\n\n").find(|f| f.starts_with(&head)).unwrap_or_else(|| panic!("no function {name} in\n{text}")).to_string()
}

#[test]
fn a_match_of_constants_is_a_table_and_the_others_stay_switches() {
    let dir = common::program("t.sq", &lf(SRC));
    let o = common::siq_in(&dir, &["sir", "t.sq", "--opt"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = lf(&o.stdout);
    for name in ["comp", "code", "small", "name_len", "twice"] {
        let f = func(&text, name);
        assert_eq!(f.matches("Str.byte_at(").count(), 1, "{name}: {f}");
        assert!(!f.contains("switch "), "{name}: {f}");
    }
    // The table of `comp`: A to T, C to G, the default C elsewhere.
    assert!(func(&text, "comp").contains("\"TCGCCCCCCCCCCCCCCCCA\""), "{}", func(&text, "comp"));
    // A value above 127, a span of more than 16 values for each arm and a result that is not an `Int` or a `Char` stay switches.
    for name in ["big", "wide", "narrow_u8", "narrow_i32"] {
        let f = func(&text, name);
        assert!(f.contains("switch ") && !f.contains("Str.byte_at("), "{name}: {f}");
    }
}
