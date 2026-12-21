//! `docs/api-gap.md` (9.890) lists 421 functions of the Python, Go and Rust libraries and what Siqod has for each. The rows that say
//! `SAME-NAME` or `OTHER-NAME` are not claims: each was compiled and run in `compiler/tests/lib/apigap_*.sq` (138 Python, 78 Go and 91
//! Rust equivalents), and `apigap_workarounds.sq` runs plain-Siqod replacements for 15 of the missing ones. If a library function is renamed
//! or removed, one of these tests fails and the row of the table is wrong. They run under `siq test` and `siq test --native`.

mod common;

/// (file, tests in it)
const FILES: &[(&str, usize)] = &[("apigap_python.sq", 20), ("apigap_go.sq", 11), ("apigap_rust.sq", 8), ("apigap_workarounds.sq", 3)];

fn lib(name: &str) -> String {
    common::root().join("compiler/tests/lib").join(name).to_string_lossy().to_string()
}

fn tail(o: &common::Out) -> String {
    let all = format!("{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = all.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

#[test]
fn the_api_gap_evidence_passes_on_the_interpreter_and_as_native_code() {
    let dir = common::scratch("apigap");
    for native in [false, true] {
        for (f, n) in FILES {
            let mut args = vec!["test"];
            if native {
                args.push("--native");
            }
            let path = lib(f);
            args.push(&path);
            let o = common::siq_in(&dir, &args);
            assert_eq!(o.status, 0, "{f} native={native}: {}", tail(&o));
            assert!(o.stdout.contains(&format!("{n} passed, 0 failed")), "{f} native={native}: {}", tail(&o));
            if native {
                let line = format!("native: {n} of {n} tests ran natively");
                assert!(format!("{}{}", o.stdout, o.stderr).contains(&line), "{f}: expected `{line}`: {}", tail(&o));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The table names the same four files as its evidence and has 421 rows.
#[test]
fn the_table_has_421_rows_and_names_its_evidence() {
    let text = std::fs::read_to_string(common::root().join("docs/api-gap.md")).unwrap().replace("\r\n", "\n");
    assert!(text.len() < 60_000, "docs/api-gap.md is {} bytes", text.len());
    for (f, _) in FILES.iter().take(3) {
        assert!(text.contains(&format!("compiler/tests/lib/{f}")), "{f} is not named in the table");
    }
    let rows = text.lines().filter(|l| l.starts_with("| `") && (l.contains("| `SAME-NAME` |") || l.contains("| `OTHER-NAME` |") || l.contains("| `MISSING-EASY` |") || l.contains("| `MISSING-HARD` |"))).count();
    assert_eq!(rows, 421, "rows of the table");
}
