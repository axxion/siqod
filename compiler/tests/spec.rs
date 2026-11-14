//! `spec/siqod.llms.md` is the reference models write Siqod from: every
//! `siqod` code block in it must check without diagnostics (by the compiler under test).

mod common;

#[test]
fn spec_examples_check() {
    let text = std::fs::read_to_string(common::root().join("spec/siqod.llms.md")).unwrap().replace("\r\n", "\n");
    // It must fit in a prompt: under 4k tokens, about 16k characters.
    assert!(text.len() < 16_000, "the reference has grown to {} characters", text.len());
    let mut blocks = 0;
    let mut rest = text.as_str();
    while let Some(start) = rest.find("```siqod\n") {
        let body = &rest[start + 9..];
        let end = body.find("\n```").expect("unclosed code block");
        let code = format!("{}\n", &body[..end]);
        let (ok, diags) = common::check(&code);
        assert!(ok && diags.trim() == "ok", "spec block {}\n{code}\n{diags}", blocks + 1);
        blocks += 1;
        rest = &body[end..];
    }
    assert!(blocks >= 8, "only {blocks} blocks");
}
