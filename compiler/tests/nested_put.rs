//! `xs[i][k] = y` on a list of lists of scalars (`opt.nested_sets`, `List.put2`): in place when the list and the row are unique and a copy of what is shared otherwise, with
//! the two bounds tests of `index` and `List.set` in their order. `tests/lib/nested_put.out` was recorded by the compiler before the change. The lines are the same on the
//! interpreter (with and without the optimizer, and with `--always-copy`) and natively (with the leak check and without the optimizer).

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("lib/nested_put.sq");
const WANT: &str = include_str!("lib/nested_put.out");
const TRAP_I: &str = include_str!("lib/nested_put_trap_i.sq");
const TRAP_K: &str = include_str!("lib/nested_put_trap_k.sq");
const TRAP_LOOP: &str = include_str!("lib/nested_put_trap_loop.sq");
const TRAP_UNROLLED: &str = include_str!("lib/nested_put_trap_unrolled.sq");
const TRAP_ROW: &str = include_str!("lib/nested_put_trap_row.sq");
const TRAP_READ: &str = include_str!("lib/nested_put_trap_read.sq");
const TRAP_CONST: &str = include_str!("lib/nested_put_trap_const.sq");
const TRAP_REM: &str = include_str!("lib/nested_put_trap_rem.sq");
const CELLS: &str = include_str!("lib/cells.sq");
const CELLS_WANT: &str = include_str!("lib/cells.out");
const TRAP_CELLS: &str = include_str!("lib/nested_put_trap_cells.sq");

#[test]
fn the_nested_stores_answer_alike_on_the_interpreter() {
    let got = common::interp_named("nested_put.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_nested_stores_answer_alike_natively() {
    for flags in [vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("nested_put", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_nested_store_out_of_range_traps_with_the_message_of_the_index_that_is_out() {
    for (name, src, want) in [("nested_put_trap_i", TRAP_I, "index 5 out of bounds for length 2"), ("nested_put_trap_k", TRAP_K, "index 7 out of bounds for length 2"),
        ("nested_put_trap_loop", TRAP_LOOP, "index 14 out of bounds for length 14"),
        ("nested_put_trap_unrolled", TRAP_UNROLLED, "index 8 out of bounds for length 8"),
        ("nested_put_trap_row", TRAP_ROW, "index -1 out of bounds for length 2"),
        ("nested_put_trap_read", TRAP_READ, "index 2 out of bounds for length 2"),
        ("nested_put_trap_const", TRAP_CONST, "index 3 out of bounds for length 3"),
        ("nested_put_trap_rem", TRAP_REM, "index 3 out of bounds for length 3"),
        ("nested_put_trap_cells", TRAP_CELLS, "index 4 out of bounds for length 4"),
    ] {
        let interp = common::interp_named(&format!("{name}.sq"), &lf(src), &[], &[]).expect_err("a trap");
        assert!(interp.contains(want), "{name}: {interp}");
        let exe = common::build_exe(name, &lf(src), &[]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_ne!(out.status.code(), Some(0), "{name}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(want), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

// 9.814 (`opt.cell_fwd`, `opt.cell_sink`, `opt.cell_promote`): constant cells `g[r][c]` of a list of lists. `tests/lib/cells.out` was recorded by the interpreter without the optimizer.
#[test]
fn constant_cells_answer_alike_on_the_interpreter() {
    for flags in [vec![], vec!["--always-copy"]] {
        let got = common::interp_named("cells.sq", &lf(CELLS), &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), lf(CELLS_WANT), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn constant_cells_answer_alike_natively() {
    for flags in [vec![], vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("cells", &lf(CELLS), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(CELLS_WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The text of function `name` of `siq sir` (without the others).
fn func(text: &str, name: &str) -> String {
    let head = format!("fn {name} -> ");
    text.split("\n\n").find(|f| f.starts_with(&head)).unwrap_or_else(|| panic!("no function {name} in\n{text}")).to_string()
}

#[test]
fn the_cells_of_a_loop_and_of_a_block_are_numbers_between_the_loads_and_the_stores() {
    let dir = common::program("t.sq", &lf(CELLS));
    let o = common::siq_in(&dir, &["sir", "t.sq", "--opt"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = lf(&o.stdout);
    // `pairs`: the 3 rows are loaded once for the reads, and each of the 12 cells that the block stores is stored once, after the reads.
    let pairs = func(&text, "pairs");
    assert_eq!(pairs.matches("List.put2u(").count(), 12, "{pairs}");
    assert_eq!(pairs.matches("builtin index_unchecked(v0,").count(), 3, "{pairs}");
    // `spin`: the 5 cells that the loop stores are stored once, on the edge that leaves it (the body holds none and loads no row).
    let spin = func(&text, "spin");
    assert_eq!(spin.matches("List.put2u(").count(), 5, "{spin}");
    assert_eq!(spin.matches("builtin index_unchecked(v0,").count(), 3, "{spin}");
    // `alias`: a column that is the counter can name a cell of the row: the cells are left where they are.
    let alias = func(&text, "alias");
    assert!(alias.matches("List.put2u(").count() >= 3, "{alias}");
}
