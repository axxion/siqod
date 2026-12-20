//! The licence of the repository (9.179): one expression everywhere it is stated, every name in it an SPDX
//! identifier, and `LICENSE` ends with the exact text of the LLVM exception.

mod common;

use std::fs;

const EXPRESSION: &str = "(Apache-2.0 WITH LLVM-exception) OR MIT";
const SPDX_IDS: [&str; 3] = ["Apache-2.0", "LLVM-exception", "MIT"];
/// FNV-1a (64 bit) of `compiler/tests/licence/llvm-exception.txt`, the text fetched from the LLVM project.
const EXCEPTION_FNV: u64 = 0xc82d4618bb2773d6;
/// Every file that states the licence of the repository.
const PLACES: [&str; 9] = [
    "README.md",
    "NOTICE",
    "CONTRIBUTING.md",
    "docs/design.md",
    "compiler/Cargo.toml",
    "bootstrap/rust/Cargo.toml",
    // The VS Code extension folder states the expression in its manifest, its licence note and its README.
    "editors/vscode/package.json",
    "editors/vscode/LICENSE",
    "editors/vscode/README.md",
];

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

/// The citation metadata (`CITATION.cff`, `codemeta.json`) states the same expression and the copyright holder of `LICENSE-MIT`
/// as its only author (no e-mail, no identifier of a person).
#[test]
fn citation_files_carry_the_expression_and_the_holder() {
    let holder = read("LICENSE-MIT")
        .lines()
        .find_map(|l| l.strip_prefix("Copyright (c) 2026 "))
        .expect("the copyright line of LICENSE-MIT")
        .trim()
        .to_string();
    let (given, family) = holder.rsplit_once(' ').expect("a given name and a family name");
    for rel in ["CITATION.cff", "codemeta.json"] {
        let text = read(rel);
        assert!(text.contains(&format!("\"{EXPRESSION}\"")), "{rel}: the licence expression `{EXPRESSION}` is missing");
        assert_eq!(text.matches("Apache-2.0").count(), text.matches(EXPRESSION).count(), "{rel}: another form of the Apache-2.0 name");
        assert!(text.contains(given) && text.contains(family), "{rel}: the holder `{holder}` of LICENSE-MIT is not the author");
        assert!(!text.replace("@context", "").contains('@') && !text.to_lowercase().contains("orcid"), "{rel}: an e-mail or an ORCID is written");
        assert!(text.contains("https://github.com/axxion/siqod"), "{rel}: the repository URL is missing");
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

const CC0: &str = "CC0-1.0";
const CC0_URL: &str = "https://creativecommons.org/publicdomain/zero/1.0/";
const DEDICATED: [&str; 3] = ["spec", "corpus", "examples"];

#[test]
fn cc0_notice_in_each_dedicated_folder() {
    for d in DEDICATED {
        let text = read(&format!("{d}/COPYING.md"));
        assert!(text.contains(CC0), "{d}/COPYING.md does not name {CC0}");
        assert!(text.contains(CC0_URL), "{d}/COPYING.md does not give the legal code URL");
        assert!(text.contains(EXPRESSION), "{d}/COPYING.md does not name the licence of the excluded files");
        assert!(text.contains("NOTICE"), "{d}/COPYING.md does not point to the excluded files");
        assert!(text.contains("not dedicated"), "{d}/COPYING.md does not say that the compiler is not dedicated");
        assert_eq!(text.matches("Apache-2.0").count(), text.matches(EXPRESSION).count(), "{d}/COPYING.md: another form of the Apache-2.0 name");
    }
    for rel in ["README.md", "NOTICE", "CONTRIBUTING.md"] {
        assert!(read(rel).contains(CC0), "{rel} does not mention {CC0}");
    }
    let contributing = read("CONTRIBUTING.md");
    assert!(contributing.contains("Signed-off-by") && contributing.contains("https://developercertificate.org/"));
}

#[test]
fn spdx_ids_with_cc0_are_valid() {
    const ALL: [&str; 4] = ["Apache-2.0", "LLVM-exception", "MIT", "CC0-1.0"];
    // Every SPDX-looking name in the licence files is one of the identifiers the repository uses.
    for rel in ["README.md", "NOTICE", "CONTRIBUTING.md", "spec/COPYING.md", "corpus/COPYING.md", "examples/COPYING.md"] {
        for w in read(rel).split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.')) {
            let looks = w.starts_with("CC0-") || w.starts_with("Apache-") || w.starts_with("LLVM-");
            assert!(!looks || ALL.contains(&w), "{rel}: `{w}` is not an SPDX identifier of this repository");
        }
    }
}

/// The name records of a TrueType file: (name ID, text) of the `name` table (platform 3 as UTF-16, the others as bytes).
fn font_names(file: &[u8]) -> Vec<(u16, String)> {
    let u16_at = |i: usize| u16::from_be_bytes([file[i], file[i + 1]]) as usize;
    let u32_at = |i: usize| u32::from_be_bytes([file[i], file[i + 1], file[i + 2], file[i + 3]]) as usize;
    let tables = u16_at(4);
    let table = (0..tables).map(|k| 12 + 16 * k).find(|&r| &file[r..r + 4] == b"name").expect("a name table");
    let base = u32_at(table + 8);
    let count = u16_at(base + 2);
    let strings = base + u16_at(base + 4);
    (0..count)
        .map(|k| {
            let r = base + 6 + 12 * k;
            let (platform, id, len, off) = (u16_at(r), u16_at(r + 6) as u16, u16_at(r + 8), u16_at(r + 10));
            let raw = &file[strings + off..strings + off + len];
            let text = if platform == 3 || platform == 0 {
                String::from_utf16_lossy(&raw.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else {
                String::from_utf8_lossy(raw).into_owned()
            };
            (id, text)
        })
        .collect()
}

/// The baked Inter faces (5.6f10, the audit of research #13) are modified versions of the font and are named `OsSans` in their name table: no name of the face (family, full,
/// PostScript, unique ID) says Inter, the copyright line of the Inter Project Authors and the licence strings stay, the licence text is beside them, and NOTICE says so.
#[test]
fn the_baked_inter_faces_carry_their_own_name_and_the_original_copyright() {
    for (file, style) in [("Inter-Regular-subset.ttf", "Regular"), ("Inter-SemiBold-subset.ttf", "SemiBold")] {
        let bytes = fs::read(common::root().join("compiler/fonts").join(file)).unwrap();
        let names = font_names(&bytes);
        for (id, text) in &names {
            if *id != 0 && *id != 13 && *id != 14 {
                assert!(!text.to_lowercase().contains("inter"), "{file}: name {id} is `{text}`");
            }
        }
        let get = |id: u16| names.iter().find(|n| n.0 == id).map(|n| n.1.clone()).unwrap_or_default();
        assert!(get(0).contains("The Inter Project Authors"), "{file}: the copyright line is `{}`", get(0));
        assert!(get(13).contains("SIL Open Font License, Version 1.1"), "{file}: the licence string is `{}`", get(13));
        assert!(get(1).starts_with("OsSans") && get(4) == format!("OsSans {style}") && get(6) == format!("OsSans-{style}"), "{file}: {:?}", names);
    }
    let notice = read("NOTICE");
    assert!(notice.contains("OsSans") && notice.contains("Inter-OFL.txt"), "NOTICE does not say that the Inter subsets are named OsSans");
    assert!(read("compiler/fonts/Inter-OFL.txt").contains("Copyright 2020 The Inter Project Authors"));
}
