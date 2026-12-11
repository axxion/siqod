//! The licence of the repository (9.179): one expression everywhere it is stated, every name in it an SPDX
//! identifier, and `LICENSE` ends with the exact text of the LLVM exception.

mod common;

use std::fs;

const EXPRESSION: &str = "(Apache-2.0 WITH LLVM-exception) OR MIT";
const SPDX_IDS: [&str; 3] = ["Apache-2.0", "LLVM-exception", "MIT"];
/// FNV-1a (64 bit) of `compiler/tests/licence/llvm-exception.txt`, the text fetched from the LLVM project.
const EXCEPTION_FNV: u64 = 0xc82d4618bb2773d6;
/// Every file that states the licence of the repository.
const PLACES: [&str; 6] =
    ["README.md", "NOTICE", "CONTRIBUTING.md", "docs/design.md", "compiler/Cargo.toml", "bootstrap/rust/Cargo.toml"];

fn read(rel: &str) -> String {
    fs::read_to_string(common::root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

#[test]
fn expression_is_the_same_everywhere() {
    for rel in PLACES {
        let text = read(rel);
        let full = text.matches(EXPRESSION).count();
        assert!(full >= 1, "{rel}: the licence expression `{EXPRESSION}` is missing");
        assert_eq!(text.matches("Apache-2.0").count(), full, "{rel}: another form of the Apache-2.0 name is present");
        for old in ["MIT OR Apache", "MIT or Apache", "Apache-2.0 OR MIT", "Apache-2.0 or MIT"] {
            assert!(!text.contains(old), "{rel}: the old form `{old}` is present");
        }
    }
}

#[test]
fn every_name_is_an_spdx_identifier() {
    let plain = EXPRESSION.replace(['(', ')'], " ");
    let toks: Vec<&str> = plain.split_whitespace().collect();
    assert_eq!(toks, ["Apache-2.0", "WITH", "LLVM-exception", "OR", "MIT"]);
    for t in toks.iter().filter(|t| !["WITH", "OR", "AND"].contains(t)) {
        assert!(SPDX_IDS.contains(t), "{t} is not an SPDX identifier of this repository");
    }
    // The key of Cargo is the same expression, and the two licence files are the two arms.
    for rel in ["compiler/Cargo.toml", "bootstrap/rust/Cargo.toml"] {
        let line = read(rel).lines().find(|l| l.starts_with("license")).map(str::to_string).unwrap();
        assert_eq!(line, format!("license = \"{EXPRESSION}\""), "{rel}");
    }
    assert!(read("LICENSE").trim_start().starts_with("Apache License"));
    assert!(read("LICENSE-MIT").contains("MIT"));
}

#[test]
fn license_ends_with_the_llvm_exception() {
    let copy = fs::read(common::root().join("compiler/tests/licence/llvm-exception.txt")).unwrap();
    assert_eq!(fnv(&copy), EXCEPTION_FNV, "the stored copy of the exception text changed");
    let license = fs::read(common::root().join("LICENSE")).unwrap();
    assert!(license.ends_with(&copy), "LICENSE does not end with the exact text of the LLVM exception");
    let head = &license[..license.len() - copy.len()];
    assert!(head.ends_with(b"\n\n"), "a blank line must separate the Apache text from the exception");
    assert_eq!(license.windows(copy.len()).filter(|w| *w == &copy[..]).count(), 1, "the exception text is present twice");
}
