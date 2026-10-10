//! `spec/siqod.llms.md` is the reference models write Siqod from: every
//! `siqod` code block in it must check without diagnostics.

use siqod::{diag, driver, source::SourceFile};

#[test]
fn spec_examples_check() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/siqod.llms.md");
    let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    // It must fit in a prompt: under 4k tokens, about 16k characters.
    assert!(text.len() < 16_000, "the reference has grown to {} characters", text.len());
    let mut blocks = 0;
    let mut rest = text.as_str();
    while let Some(start) = rest.find("```siqod\n") {
        let body = &rest[start + 9..];
        let end = body.find("\n```").expect("unclosed code block");
        let code = format!("{}\n", &body[..end]);
        let file = SourceFile::new(format!("spec block {}", blocks + 1), code);
        let mut diags = vec![];
        driver::check(&file, &mut diags);
        assert!(diags.is_empty(), "{}\n{}", file.text, diag::render_human(&diags, &file));
        blocks += 1;
        rest = &body[end..];
    }
    assert!(blocks >= 8, "only {blocks} blocks");
}
