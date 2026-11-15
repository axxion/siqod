//! Every example program (except `errors.sq`) must check without diagnostics;
//! `errors.sq` must produce errors, each carrying a stable code. Checked by the compiler under test.

mod common;

#[test]
fn examples_check() {
    let dir = common::root().join("examples");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "sq") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let o = common::siq_in(&dir, &["check", "--json", &name]);
        let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("{name}: no JSON\n{}{}", o.stdout, o.stderr));
        let diags = v.as_array().unwrap()[0].get("diagnostics").and_then(|d| d.as_array()).unwrap().to_vec();
        if path.file_stem().unwrap() == "errors" {
            assert!(o.status == 1 && !diags.is_empty(), "{name}: {}", o.stdout);
            for d in &diags {
                let code = d.get("code").and_then(|c| c.as_str()).unwrap();
                assert!(code.len() == 5 && (code.starts_with('E') || code.starts_with('W')), "{name}: {code}");
            }
        } else {
            let (ok, human) = (o.status == 0, common::siq_in(&dir, &["check", &name]).stderr);
            assert!(ok && diags.is_empty(), "{name}: {human}");
        }
        count += 1;
    }
    assert!(count >= 6);
}
