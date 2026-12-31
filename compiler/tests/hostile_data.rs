//! Damaged and hostile files for the readers of the standard library that take numbers or lists from them: a stored glyph atlas
//! (`glyph.Atlas.from_parts`), the `GPOS` table of a font (`gfx.Font.parse`) and the schema of a database (`sqlite.from_bytes`). Each case of `tests/lib/hostile_data.sq` answers `err` (or `ok`), never
//! traps, and ends within a limit that a quadratic scan would pass, natively and, for a few, on the interpreter.

mod common;

use std::process::Command;

const SRC: &str = include_str!("lib/hostile_data.sq");
const LIMIT_SECS: u64 = 20;

/// The case and the start of its output.
const CASES: &[(&str, &str)] = &[
    ("atlas_ok", "ok "),
    ("atlas_long_number", "err glyph: line 2 of the table"),
    ("atlas_wide_advance", "err glyph: line 2 of the table"),
    ("atlas_wide_sum", "err glyph: line 2 of the table"),
    ("atlas_wide_offset", "err glyph: line 2 of the table"),
    ("atlas_wide_ascent", "err glyph: the ascent, descent or line height"),
    ("atlas_wide_line", "err glyph: the ascent, descent or line height"),
    ("atlas_wide_code", "err glyph: a kerning line"),
    ("atlas_wide_kern", "err glyph: a kerning line"),
    ("gpos_one_feature", "ok 1 0"),
    ("gpos_same_table", "ok 1 0"),
    ("gpos_shared_bytes", "err `GPOS` lists more lookups"),
    ("gpos_many_subtables", "err `GPOS` has more subtables"),
    ("gpos_many_pairs", "err `GPOS` has more pair-kerning subtables"),
    ("gpos_some_pairs", "ok 1 0"),
    ("sqlite_table", "ok true 5"),
    ("sqlite_wide_table", "ok false 0"),
];

#[test]
fn damaged_and_hostile_files_are_answered_without_a_trap_and_in_time() {
    let dir = common::scratch("hostile-data");
    std::fs::write(dir.join("hostile_data.sq"), SRC.replace("\r\n", "\n")).unwrap();
    let o = common::siq_in(&dir, &["build", "hostile_data.sq", "-o", "hostile_data.exe"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    for (case, want) in CASES {
        let mut cmd = Command::new(dir.join("hostile_data.exe"));
        cmd.arg(case);
        let o = common::run_limited(cmd, LIMIT_SECS);
        assert!(o.status == 0 && o.stdout.starts_with(want), "{case}: status {} `{}` {}, wanted `{want}`", o.status, o.stdout, o.stderr);
    }
    // one reader of each on the interpreter too
    for case in ["atlas_wide_advance", "gpos_shared_bytes"] {
        let want = CASES.iter().find(|c| c.0 == case).unwrap().1;
        let o = common::siq_in(&dir, &["run", "hostile_data.sq", "--", case]);
        assert!(o.status == 0 && o.stdout.starts_with(want), "{case} on the interpreter: status {} `{}` {}", o.status, o.stdout, o.stderr);
    }
}
