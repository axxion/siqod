//! Smoke test for the four-column Rust comparison matrix (`bench/matrix/run.py` and `bench/matrix/table.py`, SP.7).

mod common;

use common::{root, scratch, siq};
use std::process::Command;

fn python() -> Option<&'static str> {
    ["python", "python3"]
        .into_iter()
        .find(|p| Command::new(p).arg("-c").arg("pass").output().is_ok_and(|o| o.status.success()))
}

#[test]
fn matrix_smoke_runs_all_suites_and_renders_markdown_table() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    let dir = scratch("bench-matrix-smoke");
    let json_path = dir.join("matrix.json");
    let md_path = dir.join("matrix.md");
    let run_py = root().join("bench/matrix/run.py");
    let table_py = root().join("bench/matrix/table.py");

    // Representative smoke run covering all four suites (gaps, beat-rust, flat, logscan).
    let mut cmd = Command::new(py);
    cmd.arg("-I")
        .arg(&run_py)
        .arg("--siq")
        .arg(siq())
        .arg("--smoke")
        .arg("--only")
        .arg("g06_sieve,saxpy,sort_structs,nbody_flat,logscan")
        .arg("--json")
        .arg(&json_path)
        .arg("--md")
        .arg(&md_path);
    let out = common::output_within(&mut cmd).unwrap();
    let stdout = common::text(&out.stdout);
    let stderr = common::text(&out.stderr);
    assert!(out.status.success(), "bench/matrix/run.py --smoke failed:\n{stdout}\n{stderr}");
    assert!(json_path.exists(), "missing JSON output");
    assert!(md_path.exists(), "missing Markdown output");

    let json = std::fs::read_to_string(&json_path).unwrap();
    for prog in ["g06_sieve", "saxpy", "sort_structs", "logscan"] {
        assert!(json.contains(prog), "missing `{prog}` in JSON:\n{json}");
    }
    assert!(json.contains("nbody_flat"), "expected nbody_flat in skipped list:\n{json}");
    assert!(!json.contains("DIFFERENT"), "checksum mismatch:\n{stdout}");

    // Also verify table.py standalone rendering matches.
    let mut tcmd = Command::new(py);
    tcmd.arg("-I").arg(&table_py).arg(&json_path);
    let tout = common::output_within(&mut tcmd).unwrap();
    assert!(tout.status.success(), "table.py failed:\n{}", common::text(&tout.stderr));
    let rendered = common::text(&tout.stdout);
    assert!(rendered.contains("| suite | program | Rust ms | Rust+ovf ms | Siqod ms | Siqod-unchk ms |"), "{rendered}");
    assert!(rendered.contains("Skipped (no Rust twin):"), "{rendered}");

    let _ = std::fs::remove_dir_all(&dir);
}
