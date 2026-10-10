//! Every example program (except `errors.sq`) must check without diagnostics;
//! `errors.sq` must produce errors, each carrying a stable code.

use siqod::{diag, driver, source::SourceFile};

#[test]
fn examples_check() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "sq") {
            continue;
        }
        let file = SourceFile::new(path.display().to_string(), std::fs::read_to_string(&path).unwrap());
        let mut diags = vec![];
        driver::check(&file, &mut diags);
        if path.file_stem().unwrap() == "errors" {
            assert!(diag::has_errors(&diags));
        } else {
            assert!(diags.is_empty(), "{}", diag::render_human(&diags, &file));
        }
        count += 1;
    }
    assert!(count >= 6);
}
