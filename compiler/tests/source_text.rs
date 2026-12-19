//! Source text safety (9.144, UTS #55, CVE-2021-42574 "Trojan Source"): the characters that change how a file reads without
//! showing (bidirectional controls, invisible characters, tag characters) are refused in comments and texts with E0008 and a fix,
//! code is ASCII as before (E0001), and the ordinary Unicode of a comment or a text is untouched. The recorded wording is in
//! `tests/expect/diag/e0008_*.txt`; here is what each class does and that the fix keeps the value of a text.

mod common;

use std::path::Path;

/// One character of each class, with the escape the fix writes.
const CLASSES: [(&str, char, &str); 8] = [
    ("bidi override", '\u{202E}', "\\u{202E}"),
    ("bidi isolate", '\u{2066}', "\\u{2066}"),
    ("bidi mark", '\u{200F}', "\\u{200F}"),
    ("arabic letter mark", '\u{061C}', "\\u{061C}"),
    ("zero width space", '\u{200B}', "\\u{200B}"),
    ("zero width joiner", '\u{200D}', "\\u{200D}"),
    ("byte order mark inside", '\u{FEFF}', "\\u{FEFF}"),
    ("tag character", '\u{E0041}', "\\u{E0041}"),
];

fn check_brief(src: &str) -> common::Out {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "--brief", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    o
}

/// A character of each class in a comment, a doc comment, a text and a char literal: E0008 at its place, with the fix; the
/// output never holds the character itself.
#[test]
fn hidden_characters_in_comments_and_texts_are_refused_with_a_fix() {
    for (name, ch, escape) in CLASSES {
        let cases = [
            (format!("fn main() {{\n    // a{ch}b\n}}\n"), "2:9", "comment", ""),
            (format!("/// a{ch}b\nfn main() {{\n}}\n"), "1:6", "comment", ""),
            (format!("fn main() {{\n    let s = \"a{ch}b\"\n    print(s)\n}}\n"), "2:15", "text", escape),
            (format!("fn main() {{\n    let c = '{ch}'\n    print(\"{{c}}\")\n}}\n"), "2:14", "text", escape),
        ];
        for (src, at, what, with) in cases {
            let o = check_brief(&src);
            assert_eq!(o.status, 1, "{name}: {src:?}: {}{}", o.stdout, o.stderr);
            let line = o.stderr.lines().next().unwrap_or("");
            assert!(line.starts_with(&format!("t.sq:{at} E0008 ")), "{name}: {line}");
            assert!(line.contains(&format!("in a {what} changes how the source reads")), "{name}: {line}");
            assert!(line.contains(&format!("=>{with}")), "{name}: {line}");
            assert!(!o.stdout.contains(ch) && !o.stderr.contains(ch), "{name}: the output shows the character: {}", o.stderr);
            // the human rendering says it by its code point as well
            let dir = common::program("t.sq", &src);
            let h = common::siq_in(&dir, &["check", "t.sq"]);
            let _ = std::fs::remove_dir_all(&dir);
            assert!(h.stderr.contains("error[E0008]") && h.stderr.contains("--> t.sq:") && !h.stderr.contains(ch), "{name}: {}", h.stderr);
        }
    }
}

/// `siq fix` applies the fix: a text keeps its value (the program prints the same bytes), a comment loses the characters, and
/// the file passes afterwards. A run of characters is one finding and one fix.
#[test]
fn the_fix_keeps_the_value_of_a_text() {
    let src = "fn main() {\n    // note \u{E0069}\u{E0067} here \u{202E}\n    let s = \"a\u{200B}b\u{202E}\u{2066}c\"\n    print(\"{s.byte_len()}\")\n    print(\"{s}\")\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "--brief", "t.sq"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    // one finding for the run of two tag characters, one for the override after it, one for the space in the text, one for the run of two after it
    assert_eq!(o.stderr.lines().filter(|l| l.contains(" E0008 ")).count(), 4, "{}", o.stderr);
    let f = common::siq_in(&dir, &["fix", "t.sq"]);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
    let fixed = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    // (`fix` writes the canonical layout of the formatter too)
    assert_eq!(fixed, "fn main(){\n// note  here\nlet s=\"a\\u{200B}b\\u{202E}\\u{2066}c\"\nprint(\"{s.byte_len()}\")\nprint(\"{s}\")\n}\n");
    let ok = common::siq_in(&dir, &["check", "t.sq"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!((run.status, run.stdout.lines().next().unwrap_or("")), (0, "12"), "{}{}", run.stdout, run.stderr);
    assert_eq!(run.stdout.trim_end_matches('\n').split('\n').nth(1), Some("a\u{200B}b\u{202E}\u{2066}c"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// In code the character was an error before and is now said by its code point (the character itself shows nothing, or reorders
/// the line it is printed in); identifiers stay ASCII.
#[test]
fn in_code_the_character_is_said_by_its_code_point() {
    for (src, want) in [
        ("fn main() {\n    let x = 1 \u{202E}\n}\n", "unexpected character U+202E (bidirectional control)"),
        ("fn main() {\n    let x = 1 \u{FEFF}\n}\n", "unexpected character U+FEFF (invisible character)"),
        ("fn main() {\n    let caf\u{E9} = 1\n}\n", "unexpected character `\u{E9}`; identifiers and operators are ASCII"),
    ] {
        let o = check_brief(src);
        assert_eq!(o.status, 1, "{src:?}");
        assert!(o.stderr.contains(" E0001 ") && o.stderr.contains(want), "{}", o.stderr);
    }
}

/// A byte order mark at the very start of a file (PowerShell 5 writes one) is skipped: the file checks and runs, a mark anywhere else
/// is still E0001, and `siq fmt` writes the file without it (9.604).
#[test]
fn a_byte_order_mark_at_the_start_of_a_file_is_skipped() {
    let dir = common::program("t.sq", "\u{FEFF}fn main() {\n    print(\"hi\")\n}\n");
    assert_eq!(common::siq_in(&dir, &["check", "t.sq"]).status, 0);
    assert_eq!(common::siq_in(&dir, &["run", "t.sq"]).stdout.trim(), "hi");
    assert_eq!(common::siq_in(&dir, &["fmt", "--check", "t.sq"]).status, 1, "the mark is what fmt would change");
    assert_eq!(common::siq_in(&dir, &["fmt", "t.sq"]).status, 0);
    let after = std::fs::read(dir.join("t.sq")).unwrap();
    assert!(after.starts_with(b"fn main"), "{:?}", &after[..8]);
    assert_eq!(common::siq_in(&dir, &["fmt", "--check", "t.sq"]).status, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a comment or a text may hold is not touched: accented letters, other scripts, an emoji (with a variation selector),
/// Arabic and Hebrew text, a combining mark, the escape of the characters of the rule.
#[test]
fn ordinary_unicode_in_comments_and_texts_passes() {
    let src = "fn main() {\n    // caf\u{E9}, \u{65E5}\u{672C}\u{8A9E}, \u{1F600}, \u{627}\u{644}\u{639}\u{631}\u{628}\u{64A}\u{629}, \u{5E2}\u{5D1}\u{5E8}\u{5D9}\u{5EA}, e\u{301}\n    let s = \"caf\u{E9} \u{65E5}\u{672C}\u{8A9E} \u{2764}\u{FE0F} \u{1F1F9}\u{1F1F7} \u{627}\u{644}\u{639}\u{631}\u{628}\u{64A}\u{629} e\u{301}\"\n    let c = '\u{E9}'\n    let escaped = \"\\u{202E}\\u{200D}\\u{E0041}\"\n    print(\"{s.byte_len()} {escaped.byte_len()} {c}\")\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// One line terminator of each kind (9.310, UTS #55 1.2.1 and 3.2): the only line ends of Siqod are LF and CRLF, so these are
/// refused wherever they stand, and the escape the fix writes for a text.
const TERMINATORS: [(&str, char, &str); 6] = [
    ("lone carriage return", '\r', "\\u{000D}"),
    ("vertical tab", '\u{000B}', "\\u{000B}"),
    ("form feed", '\u{000C}', "\\u{000C}"),
    ("next line", '\u{0085}', "\\u{0085}"),
    ("line separator", '\u{2028}', "\\u{2028}"),
    ("paragraph separator", '\u{2029}', "\\u{2029}"),
];

/// A terminator in a comment, a doc comment, a text and a char literal is E0008 at its place with the fix; in code it is an
/// error too; nothing after it is read as code that a comment would have hidden, and the output never holds the character.
#[test]
fn line_terminators_are_refused_in_comments_texts_and_code() {
    for (name, ch, escape) in TERMINATORS {
        let cases = [
            (format!("fn main() {{\n    // a{ch}b\n}}\n"), "2:9", "comment", ""),
            (format!("/// a{ch}b\nfn main() {{\n}}\n"), "1:6", "comment", ""),
            (format!("fn main() {{\n    let s = \"a{ch}b\"\n    print(s)\n}}\n"), "2:15", "text", escape),
            (format!("fn main() {{\n    let c = '{ch}'\n    print(\"{{c}}\")\n}}\n"), "2:14", "text", escape),
        ];
        for (src, at, what, with) in cases {
            let o = check_brief(&src);
            assert_eq!(o.status, 1, "{name}: {src:?}: {}{}", o.stdout, o.stderr);
            let line = o.stderr.lines().next().unwrap_or("");
            assert!(line.starts_with(&format!("t.sq:{at} E0008 ")), "{name}: {line}");
            assert!(line.contains(&format!("in a {what} ")) && line.contains("only LF and CRLF"), "{name}: {line}");
            assert!(line.contains(&format!("=>{with}")), "{name}: {line}");
            assert!(!o.stdout.contains(ch) && !o.stderr.contains(ch), "{name}: the output shows the character: {}", o.stderr);
        }
        // in code
        let o = check_brief(&format!("fn main() {{\n    let x = 1 {ch}+ 2\n}}\n"));
        assert_eq!(o.status, 1, "{name}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.lines().next().unwrap_or("").starts_with("t.sq:2:15 E000"), "{name}: {}", o.stderr);
        assert!(!o.stdout.contains(ch) && !o.stderr.contains(ch), "{name}: {}", o.stderr);
    }
}

/// The attack of UTS #55 1.2.1: a comment line that an editor shows as ending at the terminator, so that what follows looks
/// like code of its own (or the reverse). The file is refused and nothing of it runs.
#[test]
fn a_terminator_cannot_hide_code_in_a_comment() {
    for (name, ch, _) in TERMINATORS {
        let src = format!("fn main() !stdio {{\n    // check{ch}print(\"HIDDEN\")\n    print(\"shown\")\n}}\n");
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, &["run", "t.sq"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_ne!(o.status, 0, "{name}: ran: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("E0008") && !o.stdout.contains("shown"), "{name}: {}{}", o.stdout, o.stderr);
    }
}

/// CRLF stays a line end: comments, texts and code in a CRLF file, with positions counted by the line feeds.
#[test]
fn crlf_is_still_a_line_end() {
    let src = "fn main() !stdio {\r\n    // a comment\r\n    let s = \"x\"\r\n    print(s)\r\n    print(\"y\") // end\r\n}\r\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!((o.status, o.stdout.replace('\r', "")), (0, "x\ny\n".to_string()), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    // an error after CRLF lines is at the right line; a lone CR in the same file is found at its own place
    let bad = "fn main() {\r\n    let a = 1\r\n    let s = \"p\rq\"\r\n}\r\n";
    let o = check_brief(bad);
    assert!(o.stderr.lines().next().unwrap_or("").starts_with("t.sq:3:15 E0008 "), "{}", o.stderr);
}

/// `siq fix` applies the fix: the escape in a text (same value), nothing in a comment, and the file passes afterwards.
#[test]
fn the_fix_of_a_terminator_keeps_the_value_of_a_text() {
    let src = "fn main() {\n    // a\u{2028}b\u{000B}c\n    let s = \"x\u{0085}y\u{000C}z\rw\u{2029}\"\n    print(\"{s.byte_len()}\")\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "--brief", "t.sq"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert_eq!(o.stderr.lines().filter(|l| l.contains(" E0008 ")).count(), 6, "{}", o.stderr);
    let f = common::siq_in(&dir, &["fix", "t.sq"]);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
    let fixed = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert_eq!(fixed, "fn main(){\n// abc\nlet s=\"x\\u{0085}y\\u{000C}z\\u{000D}w\\u{2029}\"\nprint(\"{s.byte_len()}\")\n}\n");
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!((run.status, run.stdout.as_str()), (0, "11\n"), "{}", run.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq fmt` refuses a file with a terminator (it never rewrites one into a line end) and leaves it as it was.
#[test]
fn fmt_refuses_a_terminator() {
    for (name, ch, _) in TERMINATORS {
        let src = format!("fn main() {{\n    // a{ch}b\n}}\n");
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, &["fmt", "t.sq"]);
        assert_ne!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        assert_eq!(std::fs::read_to_string(dir.join("t.sq")).unwrap(), src, "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// No source of the repository holds a line terminator other than LF and CRLF (the tests of the rule itself are written with
/// escapes or built in memory).
#[test]
fn no_source_of_the_repository_holds_a_stray_terminator() {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "target" && name != "node_modules" && name != ".git" {
                    walk(&p, out);
                }
            } else if name.ends_with(".sq") || name.ends_with(".sq.in") {
                if p.to_string_lossy().replace('\\', "/").contains("tests/diag/e0") && name.starts_with("e0008_") {
                    continue;
                }
                if let Ok(t) = std::fs::read_to_string(&p) {
                    let b = t.as_bytes();
                    let lone_cr = (0..b.len()).any(|i| b[i] == 13 && b.get(i + 1) != Some(&10));
                    if lone_cr || t.chars().any(|c| matches!(c as u32, 0x0B | 0x0C | 0x85 | 0x2028 | 0x2029)) {
                        out.push(p.display().to_string());
                    }
                }
            }
        }
    }
    let root = common::root();
    let mut found = vec![];
    for d in ["selfhost", "compiler/std", "compiler/tests", "examples", "bench", "corpus"] {
        walk(&root.join(d), &mut found);
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// The sources of the repository hold none of these characters, a literal one in a test written with its escape: the files
/// of the rule's own tests (`tests/diag`) are the exception.
#[test]
fn no_source_of_the_repository_holds_a_hidden_character() {
    fn hidden(c: char) -> bool {
        matches!(c as u32, 0x061C | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xE0000..=0xE007F)
    }
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "target" && name != "node_modules" && name != ".git" {
                    walk(&p, out);
                }
            } else if name.ends_with(".sq") || name.ends_with(".sq.in") {
                if p.to_string_lossy().replace('\\', "/").contains("tests/diag/") && (name.starts_with("e0008_") || name.starts_with("e0001_") || name.starts_with("byte_order_mark")) {
                    continue;
                }
                // the inputs of the fuzz campaign are kept byte for byte (a character inside a text is the input, see `lexeof.rs`)
                if p.to_string_lossy().replace('\\', "/").contains("tests/lexeof/campaign/") {
                    continue;
                }
                if let Ok(t) = std::fs::read_to_string(&p) {
                    if let Some(c) = t.chars().find(|c| hidden(*c)) {
                        out.push(format!("{}: U+{:04X}", p.display(), c as u32));
                    }
                }
            }
        }
    }
    let root = common::root();
    let mut found = vec![];
    for d in ["selfhost", "compiler/std", "compiler/tests", "examples", "bench", "corpus"] {
        walk(&root.join(d), &mut found);
    }
    assert!(found.is_empty(), "{found:#?}");
}
