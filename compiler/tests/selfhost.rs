//! The compiler written in Siqod (`selfhost/`) against the compiler written in Rust: on every
//! source file of the repository, and on mutated copies of them (broken programs), the Siqod
//! lexer must print exactly what the Rust lexer does.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if !p.ends_with("target") {
                sources(&p, out);
            }
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

/// Build the `selfhost` package into an executable (once per test run) and return its path.
fn build() -> PathBuf {
    static EXE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    EXE.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&dir).arg("build").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        dir.join("target").join(if cfg!(windows) { "siq.exe" } else { "siq" })
    })
    .clone()
}

/// What a command of the Siqod compiler printed, standard output then standard error: diagnostics, `wrote`
/// lines and errors go to standard error as with `siq`, the output a command exists for (`--json`) to standard output.
fn both(o: &std::process::Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

const JUNK: &[&str] = &["\"", "{", "}", "(", ")", "[", "]", "'", "\\", "\"{", "//", "///", "0x", "1e", "1_", "&&", "||", ";", "|", "\u{e9}", "\\u{", "..", "..=", "@", "#", "$", "`", "\\n", "0b2", "'ab'", "1.e5"];

/// Insert junk, delete a few characters, or repeat a few, at random places.
fn mutate(src: &str, rng: &mut Rng) -> String {
    let mut s = src.to_string();
    for _ in 0..1 + rng.below(4) {
        let mut i = rng.below(s.len() + 1);
        while !s.is_char_boundary(i) {
            i -= 1;
        }
        match rng.below(10) {
            0..=4 => s.insert_str(i, JUNK[rng.below(JUNK.len())]),
            5..=7 => {
                let mut j = (i + 1 + rng.below(5)).min(s.len());
                while !s.is_char_boundary(j) {
                    j += 1;
                }
                s.replace_range(i..j, "");
            }
            _ => {
                let mut j = (i + 3).min(s.len());
                while !s.is_char_boundary(j) {
                    j += 1;
                }
                let piece = s[i..j].to_string();
                s.insert_str(j, &piece);
            }
        }
    }
    s
}

/// Change a program so that it still parses but is often wrong: a line deleted, repeated or swapped with the next,
/// a word replaced by another word of the file, a literal or a type replaced by another.
fn semantic_mutate(src: &str, rng: &mut Rng) -> String {
    let mut lines: Vec<String> = src.lines().map(String::from).collect();
    if lines.is_empty() {
        return src.to_string();
    }
    let words: Vec<&str> = src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| w.len() > 1 && !w.starts_with(|c: char| c.is_ascii_digit())).collect();
    for _ in 0..1 + rng.below(2) {
        let i = rng.below(lines.len());
        match rng.below(8) {
            0 => {
                lines.remove(i);
            }
            1 => {
                let l = lines[i].clone();
                lines.insert(i, l);
            }
            2 if i + 1 < lines.len() => lines.swap(i, i + 1),
            3 | 4 if !words.is_empty() => {
                // Replace one word of the line by another word of the file.
                let line = lines[i].clone();
                let spots: Vec<(usize, usize)> = {
                    let mut v = vec![];
                    let mut start = None;
                    for (k, c) in line.char_indices().chain(std::iter::once((line.len(), ' '))) {
                        let w = c.is_ascii_alphanumeric() || c == '_';
                        match (start, w) {
                            (None, true) => start = Some(k),
                            (Some(a), false) => {
                                v.push((a, k));
                                start = None;
                            }
                            _ => {}
                        }
                    }
                    v
                };
                if !spots.is_empty() {
                    let (a, b) = spots[rng.below(spots.len())];
                    lines[i] = format!("{}{}{}", &line[..a], words[rng.below(words.len())], &line[b..]);
                }
            }
            5 => {
                let swaps = [("Int", "Str"), ("Str", "Int"), ("Bool", "Int"), ("Float", "Int"), ("List[", "Opt["), (" 1", " \"one\""), (" 0", " 1.5"), ("true", "1"), ("some(", "ok("), ("&&", "and"), ("mut ", ""), ("own ", ""), ("self", "this"), (".len()", ".size()")];
                let (from, to) = swaps[rng.below(swaps.len())];
                if let Some(at) = lines[i].find(from) {
                    lines[i].replace_range(at..at + from.len(), to);
                }
            }
            6 => {
                if let Some(at) = lines[i].find(['(', ',']) {
                    lines[i].insert_str(at + 1, "1, ");
                }
            }
            _ => {
                if let Some(at) = lines[i].find(['=', ':']) {
                    lines[i].truncate(at);
                }
            }
        }
        if lines.is_empty() {
            break;
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn run(exe: &Path, command: &str, input: &Path) -> String {
    let out = std::process::Command::new(exe).arg(command).arg(input).output().unwrap();
    String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").trim_end().to_string()
}

#[test]
fn the_lexer_in_siqod_matches_the_lexer_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("compiler/std"), &mut files);
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    sources(&root.join("selfhost"), &mut files);
    assert!(files.len() > 100, "{} files", files.len());
    let scratch = std::env::temp_dir().join(format!("siqod-lexcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut checked = 0;
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let plain = scratch.join("plain.sq");
        std::fs::write(&plain, &text).unwrap();
        assert_eq!(run(&exe, "lex", &plain), siqod::lexer::dump(&text).trim_end(), "{}", path.display());
        // Every fifth file is also checked in a few broken forms.
        if n % 5 == 0 {
            for round in 0..4 {
                let broken = mutate(&text, &mut rng);
                let file = scratch.join("broken.sq");
                std::fs::write(&file, &broken).unwrap();
                assert_eq!(run(&exe, "lex", &file), siqod::lexer::dump(&broken).trim_end(), "{} (mutant {round}):\n{broken}", path.display());
                checked += 1;
            }
        }
    }
    assert!(checked > 50);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// The syntax tree the Rust parser builds, as `siq parse` prints it, or `None` on syntax errors.
fn rust_tree(text: &str) -> Option<String> {
    let file = siqod::source::SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let module = siqod::parser::parse(&file, &mut diags);
    if siqod::diag::has_errors(&diags) {
        return None;
    }
    Some(format!("{module:#?}"))
}

#[test]
fn the_parser_in_siqod_builds_the_same_tree_as_the_parser_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("compiler/std"), &mut files);
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    sources(&root.join("selfhost"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-parsecmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    let (mut same, mut broken) = (0, 0);
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        // Broken copies: when the Rust parser still accepts one, the trees must agree; when it
        // rejects it, the Siqod parser must finish without crashing.
        if n % 3 == 0 {
            cases.extend((0..3).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            let input = scratch.join("input.sq");
            std::fs::write(&input, case).unwrap();
            let out = std::process::Command::new(&exe).arg("parse").arg(&input).output().unwrap();
            assert!(out.status.success(), "{} case {k}: the Siqod parser crashed", path.display());
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            match rust_tree(case) {
                Some(want) => {
                    assert!(got.trim_end() == want.trim_end(), "{} case {k}: the trees differ", path.display());
                    same += 1;
                }
                None => broken += 1,
            }
        }
    }
    assert!(same > 100, "{same} trees compared");
    assert!(broken > 5, "{broken} rejected inputs");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn the_formatter_in_siqod_formats_like_the_formatter_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("compiler/std"), &mut files);
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    sources(&root.join("selfhost"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-fmtcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0x0F0F_1234_5678_9ABC);
    let (mut same, mut rejected) = (0, 0);
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        // Sloppy copies: the extra spaces and blank lines a model might write, and broken ones.
        cases.push(text.replace('\n', "\n\n").replace(" {", "   {").replace(",", " ,"));
        if n % 3 == 0 {
            cases.extend((0..2).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            let input = scratch.join("input.sq");
            std::fs::write(&input, case).unwrap();
            let out = std::process::Command::new(&exe).arg("fmtdump").arg(&input).output().unwrap();
            assert!(out.status.success(), "{} case {k}: the Siqod formatter crashed", path.display());
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            match siqod::fmt::format(case) {
                Some(want) => {
                    assert!(got.trim_end() == want.trim_end(), "{} case {k}: the formatted text differs", path.display());
                    same += 1;
                }
                None => {
                    assert_eq!(got.trim(), "!", "{} case {k}: Rust rejects this text, the Siqod formatter did not", path.display());
                    rejected += 1;
                }
            }
        }
    }
    assert!(same > 100 && rejected > 3, "{same} formatted, {rejected} rejected");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn name_resolution_in_siqod_matches_the_resolver_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let std_dir = root.join("compiler/std");
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-rescmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0x5EED_0000_1234_5678);
    let (mut same, mut rejected) = (0, 0);
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        // Broken copies often still parse, and then resolve with errors: the findings must agree.
        if n % 2 == 0 {
            cases.extend((0..3).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            let input = scratch.join("input.sq");
            std::fs::write(&input, case).unwrap();
            let out = std::process::Command::new(&exe).arg("resolve").arg(&input).arg(&std_dir).output().unwrap();
            assert!(out.status.success(), "{} case {k}: the Siqod resolver crashed", path.display());
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            match siqod::resolve::dump(case) {
                Some(want) => {
                    assert!(got.trim_end() == want.trim_end(), "{} case {k}: the resolutions differ\n--- rust\n{want}\n--- siqod\n{got}", path.display());
                    same += 1;
                }
                None => rejected += 1,
            }
        }
    }
    assert!(same > 100, "{same} resolutions compared ({rejected} rejected)");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn type_collection_in_siqod_matches_the_collector_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let std_dir = root.join("compiler/std");
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-tycmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0x7E57_0000_4321_8765);
    let (mut same, mut rejected) = (0, 0);
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        // Broken copies often still parse, and then collect with errors: the findings must agree.
        if n % 2 == 0 {
            cases.extend((0..3).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            let input = scratch.join("input.sq");
            std::fs::write(&input, case).unwrap();
            let out = std::process::Command::new(&exe).arg("types").arg(&input).arg(&std_dir).output().unwrap();
            assert!(out.status.success(), "{} case {k}: the Siqod collector crashed
{}
{case}", path.display(), String::from_utf8_lossy(&out.stderr));
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            match siqod::tyctx::dump(case) {
                Some(want) => {
                    assert!(got.trim_end() == want.trim_end(), "{} case {k}: the collections differ\n--- rust\n{want}\n--- siqod\n{got}", path.display());
                    same += 1;
                }
                None => rejected += 1,
            }
        }
    }
    assert!(same > 100, "{same} collections compared ({rejected} rejected)");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// The `E` and `X` lines of a typeck dump that lie inside one of the `S` spans in `spans`, sorted.
fn within(text: &str, spans: &[(u32, u32)]) -> Vec<String> {
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| {
            let p: Vec<&str> = l.split(' ').collect();
            let (lo, hi) = match p[0] {
                "E" => (p[1].parse::<u32>().unwrap(), p[2].parse::<u32>().unwrap()),
                "X" => (p[2].parse::<u32>().unwrap(), p[3].parse::<u32>().unwrap()),
                _ => return false,
            };
            spans.iter().any(|s| s.0 <= lo && hi <= s.1)
        })
        .map(String::from)
        .collect();
    out.sort();
    out
}

#[test]
fn type_inference_in_siqod_matches_the_checker_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let std_dir = root.join("compiler/std");
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-tkcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0x7C4E_0000_8765_4321);
    let (mut items, mut lines, mut rejected) = (0, 0, 0);
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        // Broken copies often still parse, and then check with errors: the findings must agree.
        if n % 2 == 0 {
            cases.extend((0..3).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            let input = scratch.join("input.sq");
            std::fs::write(&input, case).unwrap();
            let out = std::process::Command::new(&exe).arg("typeck").arg(&input).arg(&std_dir).output().unwrap();
            assert!(out.status.success(), "{} case {k}: the Siqod checker crashed\n{}\n{case}", path.display(), String::from_utf8_lossy(&out.stderr));
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            let Some(want) = siqod::typeck::dump(case) else {
                rejected += 1;
                continue;
            };
            // Only items the Siqod checker handles completely are compared.
            let spans: Vec<(u32, u32)> = got
                .lines()
                .filter_map(|l| l.strip_prefix("S "))
                .map(|l| {
                    let (a, b) = l.split_once(' ').unwrap();
                    (a.parse().unwrap(), b.parse().unwrap())
                })
                .collect();
            let (w, g) = (within(&want, &spans), within(&got, &spans));
            assert!(w == g, "{} case {k}: the inferences differ\n--- rust\n{}\n--- siqod\n{}", path.display(), w.join("\n"), g.join("\n"));
            items += spans.len();
            lines += w.len();
        }
    }
    assert!(items > 100, "{items} items compared ({lines} lines, {rejected} rejected)");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn inference_findings_in_siqod_match_rust_on_known_mistakes() {
    let exe = build();
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let cases = [
        "enum E {\n    A\n    B\n    C\n}\nfn f(e: E) -> Int {\n    match e {\n        A => 1\n        B => 2\n    }\n}\n",
        "enum E {\n    A\n    B\n    C\n}\nfn f(e: E) -> Int {\n    match e {\n        A => 1\n        _ => 2\n    }\n}\n",
        "fn f(x: Int) -> Int {\n    match x {\n        1 => 1\n        1 => 2\n        _ => 3\n    }\n}\n",
        "fn f(x: Int) -> Int {\n    match x {\n        1 => 1\n    }\n}\n",
        "fn f(o: Opt[Int]) -> Int {\n    let some(x) = o\n    x\n}\n",
        "fn f(b: Bool, c: Bool) -> Int {\n    match (b, c) {\n        (true, _) => 1\n        (false, true) => 2\n    }\n}\n",
        "fn f(n: Int) -> Int requires n > 0 {\n    n\n}\nfn g() -> Int {\n    f(0)\n}\n",
        "fn f(n: Int) -> Int requires 1 > 2 {\n    n\n}\n",
        "struct P {\n    x: Int\n    invariant x > 0\n}\nfn g() -> P {\n    P { x: 0 }\n}\n",
        "@derive(Eq)\nstruct P {\n    f: Float\n    g: |Int| -> Int\n}\n",
        "fn f() -> Res[Int, Str] {\n    ok(1)\n}\nfn g() {\n    f()\n}\n",
        "fn f(x: Int) -> Int {\n    let y: Str = x\n    1\n}\n",
        "fn f(s: Str) -> Str {\n    s + s\n}\n",
        "fn f(xs: List[Int]) -> Int {\n    xs.nope()\n}\n",
    ];
    let scratch = std::env::temp_dir().join(format!("siqod-kmcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut compared = 0;
    for (k, case) in cases.iter().enumerate() {
        let input = scratch.join("input.sq");
        std::fs::write(&input, case).unwrap();
        let out = std::process::Command::new(&exe).arg("typeck").arg(&input).arg(&std_dir).output().unwrap();
        assert!(out.status.success(), "case {k}: the Siqod checker crashed\n{}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
        let want = siqod::typeck::dump(case).unwrap_or_else(|| panic!("case {k} has syntax errors"));
        let spans: Vec<(u32, u32)> = got
            .lines()
            .filter_map(|l| l.strip_prefix("S "))
            .map(|l| {
                let (a, b) = l.split_once(' ').unwrap();
                (a.parse().unwrap(), b.parse().unwrap())
            })
            .collect();
        let (w, g) = (within(&want, &spans), within(&got, &spans));
        assert!(w == g, "case {k}: the inferences differ\n--- rust\n{}\n--- siqod\n{}", w.join("\n"), g.join("\n"));
        compared += spans.len();
    }
    assert!(compared >= cases.len(), "only {compared} items compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Run `command` of the Siqod executable and of the Rust compiler on `case` and demand equal findings.
fn same_findings(exe: &Path, command: &str, rust: impl Fn(&str) -> Option<String>, case: &str, input: &Path, label: &str) -> bool {
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    std::fs::write(input, case).unwrap();
    let out = std::process::Command::new(exe).arg(command).arg(input).arg(&std_dir).output().unwrap();
    assert!(out.status.success(), "{label}: the Siqod {command} crashed\n{}\n{case}", String::from_utf8_lossy(&out.stderr));
    let Some(want) = rust(case) else { return false };
    let norm = |s: &str| {
        let mut v: Vec<String> = s.replace("\r\n", "\n").lines().filter(|l| !l.is_empty()).map(String::from).collect();
        v.sort();
        v
    };
    let got = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(norm(&want) == norm(&got), "{label}: the findings differ\n--- rust\n{want}\n--- siqod\n{got}\n{case}");
    true
}

#[test]
fn effect_checking_in_siqod_matches_the_checker_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-efcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut rng = Rng(0xEFFE_C700_1357_9BDF);
    let mut compared = 0;
    // Mistakes the Rust unit tests also cover.
    let a = "use std.net\npub fn a() !net !panic {\n    let _ = net.resolve(\"x\")\n    todo()\n}\n";
    let snippets = [
        "pub fn a() !panic {\n    todo()\n}\npub fn b() {\n    a()\n}\n".to_string(),
        format!("{a}pub fn b() !io !panic {{\n    a()\n}}\n"),
        format!("{a}pub fn b() {{\n    a()\n}}\n"),
        format!("{a}fn b() {{\n    a()\n}}\nfn c() {{\n    b()\n}}\npub fn d() !panic {{\n    c()\n}}\n"),
        format!("{a}fn b(n: Int) {{\n    if n > 0 {{\n        c(n - 1)\n    }}\n}}\nfn c(n: Int) {{\n    a()\n    b(n)\n}}\npub fn d() {{\n    b(3)\n}}\n"),
        "fn apply[e](f: || -> () !e) !e {\n    f()\n}\npub fn g() !panic {\n    apply(|| todo())\n}\n".to_string(),
        "pub fn call(f: || -> () !net) {\n    f()\n}\n".to_string(),
        "pub fn f() {\n    asm(\"nop\")\n}\n".to_string(),
        "extern \"c\" {\n    fn puts(s: Ptr[U8]) -> I32\n}\npub fn f(p: Ptr[U8]) -> I32 !unsafe !ffi {\n    puts(p)\n}\n".to_string(),
        "pub fn bad() -> Bool !panic {\n    todo()\n}\npub fn f(x: Int) -> Int\n    requires bad()\n{\n    x\n}\n".to_string(),
        "fn bad() -> Int {\n    todo()\n}\nconst C = bad()\n".to_string(),
        format!("{a}pub fn f() !panic {{\n    with net = 1 {{\n        a()\n    }}\n}}\n"),
        "pub fn f() !net {\n}\n".to_string(),
        "fn apply[e](f: || -> () !e) !e {\n    f()\n}\npub fn g[e](f: || -> () !e) {\n    apply(f)\n}\npub fn h(f: || -> () !net) {\n    apply(f)\n}\n".to_string(),
        "struct B {\n    v: Int\n}\nimpl B {\n    fn each[e](self, f: |Int| -> () !e) !e {\n        f(self.v)\n    }\n}\npub fn g[e](b: B, f: |Int| -> () !e) {\n    b.each(f)\n}\npub fn h[e](xs: List[Int], f: |Int| -> Int !e) -> List[Int] {\n    xs.map(f)\n}\n".to_string(),
    ];
    for (k, s) in snippets.iter().enumerate() {
        assert!(same_findings(&exe, "effects", |c| siqod::effects::dump(c), s, &input, &format!("snippet {k}")));
        compared += 1;
    }
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        if n % 2 == 0 {
            cases.extend((0..3).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            if same_findings(&exe, "effects", |c| siqod::effects::dump(c), case, &input, &format!("{} case {k}", path.display())) {
                compared += 1;
            }
        }
    }
    assert!(compared > 100, "{compared} files compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn ownership_checking_in_siqod_matches_the_checker_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-owcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut rng = Rng(0x0A17_E125_2468_ACE0);
    let mut compared = 0;
    let sinks = "fn sink(own s: Str) {\n}\nfn look(s: Str) {\n}\nfn edit(mut s: Str) {\n}\n";
    let pair = "fn both(mut a: Str, b: Str) {\n}\nstruct P { x: Str, y: Str }\n";
    let mut snippets: Vec<String> = [
        "fn f(own s: Str) {\n    sink(own s)\n    look(s)\n}\n",
        "fn f(own s: Str) {\n    look(s)\n    sink(own s)\n}\n",
        "fn f() {\n    var s = \"a\"\n    sink(own s)\n    s = \"b\"\n    look(s)\n}\n",
        "fn f(own s: Str, c: Bool) {\n    if c {\n        sink(own s)\n    }\n    look(s)\n}\n",
        "fn f(own s: Str, c: Bool) {\n    if c {\n        sink(own s)\n        return\n    }\n    look(s)\n}\n",
        "fn f(own s: Str) {\n    for _i in 0..3 {\n        sink(own s)\n    }\n}\n",
        "fn f() {\n    for _i in 0..3 {\n        let s = \"x\"\n        sink(own s)\n    }\n}\n",
        "fn f(own s: Str) {\n    let g = || sink(own s)\n    g()\n}\n",
        "fn f(t: Str) {\n    sink(own t)\n}\n",
        "fn f(t: Str) {\n    edit(mut t)\n}\n",
        "fn f() {\n    var s = \"a\"\n    edit(mut s)\n}\n",
        "fn f(own s: Str, n: Int) {\n    match n {\n        0 => sink(own s)\n        _ => look(s)\n    }\n    look(s)\n}\n",
    ]
    .iter()
    .map(|b| format!("{sinks}{b}"))
    .collect();
    for b in [
        "fn f() {\n    var s = \"a\"\n    both(mut s, s)\n}\n",
        "fn f() {\n    var p = P { x: \"a\", y: \"b\" }\n    both(mut p.x, p.x)\n}\n",
        "fn f() {\n    var p = P { x: \"a\", y: \"b\" }\n    both(mut p.x, p.y)\n}\n",
    ] {
        snippets.push(format!("{pair}{b}"));
    }
    snippets.push("struct B { v: Int }\nimpl B {\n    fn done(own self) -> Int {\n        self.v\n    }\n}\nfn f(own b: B) -> Int {\n    let x = b.done()\n    b.v + x\n}\n".to_string());
    for (k, s) in snippets.iter().enumerate() {
        assert!(same_findings(&exe, "ownership", |c| siqod::ownership::dump(c), s, &input, &format!("snippet {k}")));
        compared += 1;
    }
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut cases = vec![text.clone()];
        if n % 2 == 0 {
            cases.extend((0..3).map(|_| mutate(&text, &mut rng)));
        }
        for (k, case) in cases.iter().enumerate() {
            if same_findings(&exe, "ownership", |c| siqod::ownership::dump(c), case, &input, &format!("{} case {k}", path.display())) {
                compared += 1;
            }
        }
    }
    assert!(compared > 100, "{compared} files compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn lowering_in_siqod_matches_the_lowering_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-lwcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut rng = Rng(0x10E4_71E5_7A3B_5C9D);
    // The programs of the Rust unit tests for lowering.
    let mut cases: Vec<String> = vec![
        "fn sum(n: Int) -> Int {\n    var s = 0\n    var i = 0\n    while i < n {\n        s += i\n        i += 1\n    }\n    s\n}\n".into(),
        "enum S { A, B(Int), C { x: Int } }\nfn f(s: S, c: Bool) -> Int {\n    let k = if c { 1 } else { 2 }\n    match s {\n        A => k\n        B(v) if v > 0 => v\n        B(_) => 0\n        C { x } => x\n    }\n}\n".into(),
        "fn id[T](x: T) -> T {\n    x\n}\nfn f() -> Str {\n    let a = id(1)\n    id(\"s\")\n}\n".into(),
        "fn bump(mut x: Int) {\n    x += 1\n}\nfn f() -> Int {\n    var a = 1\n    bump(mut a)\n    a\n}\n".into(),
        "struct P { x: Int }\nimpl P {\n    fn new(x: Int) -> P {\n        P { x }\n    }\n    fn get(self) -> Int {\n        self.x\n    }\n    fn inc(mut self) {\n        self.x += 1\n    }\n}\ntrait Twice {\n    fn one(self) -> Int\n    fn two(self) -> Int {\n        self.one() * 2\n    }\n}\nimpl Twice for P {\n    fn one(self) -> Int {\n        self.x\n    }\n}\nfn apply(g: |Int| -> Int, v: Int) -> Int {\n    g(v)\n}\nfn f() -> Int {\n    var p = P.new(1)\n    p.inc()\n    let k = 10\n    apply(|v| v + k, p.get() + p.two())\n}\n".into(),
        "enum E { Io(Str) }\nfn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f(n: Int) -> Res[Int, E]\n    requires n > 0\n    ensures |r| true\n{\n    let v = read()?\n    ok(v + n)\n}\n".into(),
        "fn note() {\n}\nfn f(xs: List[Int]) -> Int {\n    var s = 0\n    defer note()\n    for x in xs {\n        if x < 0 {\n            continue\n        }\n        s += x\n    }\n    for i in 0..=3 {\n        s += i\n    }\n    s\n}\n".into(),
        "fn f() -> Int {\n    var i = 0\n    loop {\n        i += 1\n        if i > 5 {\n            break i * 2\n        }\n    }\n}\n".into(),
        "struct P {\n    x: Int\n    invariant x > 0\n}\nfn f() -> P {\n    P { x: 3 }\n}\n".into(),
        "@derive(Eq)\nstruct Q {\n    a: Int\n    b: Str\n}\nfn f(x: Q, y: Q) -> Bool {\n    x == y\n}\n".into(),
        "fn f(a: (Int, Str), b: (Int, Str)) -> Bool {\n    a == b\n}\n".into(),
        "const K = 3 * 4\nfn f() -> Int {\n    K + comptime 5\n}\n".into(),
    ];
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        cases.push(text.clone());
        if n % 4 == 0 {
            cases.extend((0..2).map(|_| mutate(&text, &mut rng)));
        }
    }
    let (mut compared, mut skipped) = (0, 0);
    for (k, case) in cases.iter().enumerate() {
        // The first cases are checked before and after reference counting, the rest after.
        for rc in if k < 12 { vec![false, true] } else { vec![true] } {
            let Some(want) = siqod::driver::lowered_text(case, rc) else {
                skipped += 1;
                continue;
            };
            std::fs::write(&input, case).unwrap();
            let std_dir = root.join("compiler/std");
            let mut cmd = std::process::Command::new(&exe);
            cmd.arg("sir").arg(&input).arg(&std_dir);
            if rc {
                cmd.arg("rc");
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "case {k}: the Siqod lowering crashed
{}
{case}", String::from_utf8_lossy(&out.stderr));
            let got = String::from_utf8_lossy(&out.stdout).replace("
", "
");
            assert!(got.trim_end() == want.trim_end(), "case {k} (rc {rc}): the lowered programs differ
{case}
--- rust
{want}
--- siqod
{got}");
            compared += 1;
        }
    }
    assert!(compared > 100, "{compared} programs compared ({skipped} skipped)");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Plain programs (arithmetic, calls, control flow, no runtime): the machine code of every function.
fn plain_programs() -> Vec<String> {
    let mut v: Vec<String> = vec![];
    v.push(r#"fn fib(n: Int) -> Int {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}
fn gcd(a: Int, b: Int) -> Int {
    if b == 0 { a } else { gcd(b, a % b) }
}
fn collatz(n: Int) -> Int {
    var x = n
    var steps = 0
    while x != 1 {
        x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 }
        steps += 1
    }
    steps
}
"#.to_string());
    v.push(r#"fn many(a: Int, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int, h: Int, i: Int) -> Int {
    a - b + c * d - e * f + g * h - i
}
fn calls(a: Int, b: Int) -> Int {
    many(a, b, 1, 2, 3, 4, 5, 6, 7) + many(b, a, b, a, b, a, b, a, b)
}
fn fmany(a: Float, b: Float, c: Float, d: Float, e: Float, f: Float, g: Float, h: Float, i: Float, j: Float) -> Float {
    a + b * c - d / e + f * g - h + i * j
}
fn fcall(x: Float) -> Float {
    fmany(x, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, x) + fmany(1.5, x, 2.5, x, 3.5, x, 4.5, x, 5.5, x)
}
"#.to_string());
    v.push(r#"fn narrow(a: U8, b: U8) -> U8 {
    a + b * 2 - 1
}
fn narrow32(a: I32, b: I32) -> I32 {
    (a * b) / (b - 1) + a % 7
}
fn wide(a: U64, b: U64) -> U64 {
    a * b + a - b
}
fn small(a: I8, b: I16) -> I16 {
    b * 3 + 1
}
fn sh(a: U8, b: U8) -> U8 {
    (a << b) | (a >> 1)
}
fn sh2(a: I32, b: I32) -> I32 {
    (a << b) + (a >> b) + ~a
}
fn neg(a: I16) -> I16 {
    -a
}
fn bu(a: U32) -> U32 {
    ~a
}
"#.to_string());
    v.push(r#"fn poly(x: Float, y: Float) -> Float {
    let a = x * x - 2.0 * x * y + y / 4.0
    if a > 10.0 { a - 10.0 } else { -a }
}
fn cmp(x: Float, y: Float) -> Float {
    var s = 0.0
    if x < y { s += 1.0 }
    if x <= y { s += 2.0 }
    if x > y { s += 4.0 }
    if x >= y { s += 8.0 }
    if x == y { s += 16.0 }
    if x != y { s += 32.0 }
    s
}
fn rem(x: Float, y: Float) -> Float {
    x % y
}
"#.to_string());
    v.push(r#"fn find(n: Int) -> Int {
    var i = 0
    loop {
        i += 1
        if i * i >= n {
            break i
        }
    }
}
fn early(n: Int, m: Int) -> Int {
    if n < 0 { return -1 }
    if m == 0 { return n }
    for i in 0..n {
        if i * m > 100 { return i }
    }
    n + m
}
fn ranges(n: Int) -> Int {
    var s = 0
    for i in 0..=n {
        if i % 3 == 0 {
            continue
        }
        s += i
    }
    s
}
"#.to_string());
    v.push(r#"fn classify(n: Int, m: Int) -> Int {
    match n {
        0 => 100
        1..=9 => 200 + m
        x if x < 0 => -x
        _ => n * m
    }
}
fn logic(a: Int, b: Int) -> Int {
    let p = a > 0 and b > 0
    let q = a == b or not p
    if p and q { 1 } else if p { 2 } else if q { 3 } else { 4 }
}
fn bits(a: Int, b: Int) -> Int {
    ((a & b) | (a ^ 255)) + (a << 3) + (b >> 1) + ~a
}
fn divs(a: Int, b: Int) -> Int {
    a / b * 1000 + a % b
}
"#.to_string());
    v.push(r#"fn id(x: Int) -> Int {
    x
}
fn pressure(a: Int, b: Int) -> Int {
    let c1 = a + 1
    let c2 = a + 2
    let c3 = a + 3
    let c4 = a + 4
    let c5 = a + 5
    let c6 = a + 6
    let c7 = a + 7
    let c8 = a + 8
    let c9 = a + 9
    let c10 = a + 10
    let c11 = b + 11
    let c12 = b + 12
    let c13 = id(b)
    let c14 = id(a) * 2
    c1 + c2 * 2 + c3 * 3 + c4 * 4 + c5 * 5 + c6 * 6 + c7 * 7 + c8 * 8 + c9 * 9 + c10 * 10 + c11 * 11 + c12 * 12 + c13 * 13 + c14 * 14
}
fn fpressure(a: Float, b: Float) -> Float {
    let c1 = a + 1.0
    let c2 = a + 2.0
    let c3 = a + 3.0
    let c4 = a + 4.0
    let c5 = a + 5.0
    let c6 = a + 6.0
    let c7 = a + 7.0
    let c8 = a + 8.0
    let c9 = a + 9.0
    let c10 = a + 10.0
    let c11 = b + 11.0
    let c12 = b + 12.0
    let c13 = b + 13.0
    let c14 = b + 14.0
    c1 * c2 + c3 * c4 + c5 * c6 + c7 * c8 + c9 * c10 + c11 * c12 + c13 * c14
}
fn fcross(a: Float, b: Float) -> Float {
    let x = a * b
    let y = id(3) 
    x + 1.0
}
"#.to_string());
    v.push(r#"fn swap(a: Int, b: Int, n: Int) -> Int {
    var x = a
    var y = b
    var i = 0
    while i < n {
        let t = x
        x = y
        y = t + y
        i += 1
    }
    x * 1000 + y
}
fn tri(a: Int, b: Int, c: Int) -> Int {
    var x = a
    var y = b
    var z = c
    var i = 0
    while i < 10 {
        let t = x
        x = y
        y = z
        z = t
        i += 1
    }
    x * 100 + y * 10 + z
}
fn flt(a: Float, b: Float) -> Float {
    var x = a
    var y = b
    var i = 0
    while i < 10 {
        let t = x
        x = y
        y = t
        i += 1
    }
    x - y
}
"#.to_string());
    v.push(r#"fn s() -> Str {
    "hello"
}
fn t(c: Bool) -> Str {
    if c { "yes" } else { "héllo" }
}
fn ch(c: Char) -> Char {
    if c == 'a' { 'b' } else { c }
}
fn u() {
}
fn cond(a: Bool, b: Bool) -> Bool {
    a != b
}
"#.to_string());
    v.push(r#"fn f(xs: List[Int]) -> Int {
    xs.len()
}
"#.to_string());
    v.push(r#"enum E { A, B, C }
fn tag(e: E) -> Int {
    match e {
        A => 1
        B => 2
        C => 3
    }
}
fn mk(n: Int) -> E {
    if n > 1 { E.A } else { E.B }
}
"#.to_string());
    v.push(r#"fn even(n: Int) -> Bool {
    if n == 0 { true } else { odd(n - 1) }
}
fn odd(n: Int) -> Bool {
    if n == 0 { false } else { even(n - 1) }
}
fn id[T](x: T) -> T {
    x
}
fn use_id(a: Int, b: Float, c: Bool) -> Int {
    let y = id(b)
    let z = id(c)
    if z { id(a) } else { id(a) + 1 }
}
fn pos(n: Int) -> Int
    requires n > 0
    ensures |r| r >= n
{
    n * 2
}
fn nested(n: Int) -> Int {
    var total = 0
    var i = 0
    while i < n {
        var j = 0
        while j < i {
            if (i + j) % 5 == 0 { j += 2 } else {
 total += i * j
 j += 1
 }
        }
        i += 1
    }
    total
}
const K = 3 * 4
fn usek(a: Int) -> Int {
    a + K
}
fn mixed(a: Int, x: Float, b: Bool) -> Float {
    let t = id(a)
    if b { x * 2.0 } else { x + 1.0 }
}
fn big(a: Int) -> Int {
    a + 9223372036854775807 - 4611686018427387904 + 100000 - 5
}
"#.to_string());
    v.push(r#"fn f32s(a: F32, b: F32) -> F32 {
    a * b + a
}
fn u16s(a: U16, b: U16) -> U16 {
    (a / (b + 1)) % 100 + (a ^ b)
}
fn i64s(a: Int, b: Int) -> Int {
    let c = a / b
    let d = a % b
    c * d - (-a)
}
fn u64d(a: U64, b: U64) -> U64 {
    a / b + a % b + (a >> 3) + (a << 2)
}
fn cmpu(a: U32, b: U32) -> Bool {
    a < b and a <= b or a > b and a >= b
}
"#.to_string());
    v.push(r#"fn isqrt(n: Int) -> Int {
    var lo = 0
    var hi = n + 1
    while hi - lo > 1 {
        let mid = (lo + hi) / 2
        if mid * mid <= n { lo = mid } else { hi = mid }
    }
    lo
}
fn pow(b: Int, e: Int) -> Int {
    var r = 1
    var x = b
    var k = e
    while k > 0 {
        if k % 2 == 1 { r *= x }
        x *= x
        k /= 2
    }
    r
}
fn ack(m: Int, n: Int) -> Int {
    if m == 0 { n + 1 } else if n == 0 { ack(m - 1, 1) } else { ack(m - 1, ack(m, n - 1)) }
}
fn digits(n: Int) -> Int {
    var c = 0
    var x = n
    loop {
        c += 1
        x /= 10
        if x == 0 { break }
    }
    c
}
"#.to_string());
    v.push(r#"fn area(w: Float, h: Float) -> Float {
    w * h
}
fn norm(x: Float, y: Float, z: Float) -> Float {
    let a = area(x, x)
    let b = area(y, y)
    let c = area(z, z)
    a + b + c
}
fn lerp(a: Float, b: Float, t: Float) -> Float {
    a + (b - a) * t
}
fn sum_to(n: Int) -> Float {
    var s = 0.0
    var i = 0
    while i < n {
        s = s + lerp(0.5, 2.5, 0.25) * area(1.5, 2.0)
        i += 1
    }
    s
}
fn mixed(a: Int, b: Float, c: U8, d: Float) -> Float {
    if c > 3 and a > 0 { b + d } else { b - d * 2.0 }
}
"#.to_string());
    v
}

#[test]
fn code_generation_in_siqod_matches_the_code_generation_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-cgcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut cases = plain_programs();
    // Scripts end in `print`, which needs the runtime: keep their functions or wrap the statements.
    let fib = std::fs::read_to_string(root.join("bench/perf/fib.sq")).unwrap().replace("\r\n", "\n");
    cases.push(fib.split("print(").next().unwrap().to_string());
    let loops = std::fs::read_to_string(root.join("bench/perf/loops.sq")).unwrap().replace("\r\n", "\n");
    cases.push(format!("fn run() -> Int {{\n{}\n}}\n", loops.replace("print(t)", "t")));
    // Programs the backend rejects must be rejected with the same reasons.
    for path in &files {
        cases.push(std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"));
    }
    let (mut compiled, mut rejected) = (0, 0);
    for (k, case) in cases.iter().enumerate() {
        let Some(want) = siqod::driver::code_text(case) else { continue };
        std::fs::write(&input, case).unwrap();
        let out = std::process::Command::new(&exe).arg("code").arg(&input).arg(root.join("compiler/std")).output().unwrap();
        assert!(out.status.success(), "case {k}: the Siqod code generator crashed\n{}\n{case}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
        assert!(got.trim_end() == want.trim_end(), "case {k}: the code differs\n{case}\n--- rust\n{want}\n--- siqod\n{got}");
        if want.starts_with("U ") {
            rejected += 1;
        } else {
            compiled += 1;
        }
    }
    assert!(compiled >= 14, "{compiled} programs compiled and compared");
    assert!(rejected >= 5, "{rejected} rejected programs compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Programs that build and drop heap values (`tests/heap`), compiled with the runtime: the code of every
/// function, the drop functions, closure thunks, runtime helpers and static data must be the same bytes.
#[test]
fn code_generation_with_the_runtime_in_siqod_matches_the_code_generation_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/heap"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-rtcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut compiled, mut rejected) = (0, 0);
    for path in &files {
        let case = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(want) = siqod::driver::code_text_rt(&case) else { panic!("{name} does not check") };
        let input = scratch.join("input.sq");
        std::fs::write(&input, &case).unwrap();
        let out = std::process::Command::new(&exe).arg("code").arg(&input).arg(root.join("compiler/std")).arg("rt").output().unwrap();
        assert!(out.status.success(), "{name}: the Siqod code generator crashed\n{}\n{case}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
        assert!(!got.starts_with("S "), "{name}: the Siqod code generator skipped the program: {got}");
        if want.trim_end() != got.trim_end() {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            let show = |l: Option<&&str>| l.map(|l| l.chars().take(300).collect::<String>()).unwrap_or_default();
            panic!("{name}: the code differs at line {at}\n{case}\n--- rust\n{}\n--- siqod\n{}", show(w.get(at)), show(g.get(at)));
        }
        if want.starts_with("U ") {
            rejected += 1;
        } else {
            compiled += 1;
        }
    }
    assert!(compiled >= 28, "{compiled} programs compiled and compared");
    assert!(rejected >= 2, "{rejected} rejected programs compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Library operations, system calls, tasks, foreign calls and raw memory (`tests/lib`), and every example and
/// benchmark program the Rust backend compiles with the runtime: the image must be the same bytes. Programs that
/// both backends reject must be rejected with the same reason.
#[test]
fn code_generation_of_library_operations_in_siqod_matches_the_code_generation_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lib"), &mut files);
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/comptime"), &mut files);
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench/perf"), &mut files);
    sources(&root.join("bench/gen/reference"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-libcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut compiled, mut rejected, mut tasks, mut sys) = (0, 0, 0, 0);
    for path in &files {
        let case = std::fs::read_to_string(path).unwrap().replace("
", "
");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(want) = siqod::driver::code_text_rt(&case) else { continue };
        let input = scratch.join("input.sq");
        std::fs::write(&input, &case).unwrap();
        let out = std::process::Command::new(&exe).arg("code").arg(&input).arg(root.join("compiler/std")).arg("rt").output().unwrap();
        assert!(out.status.success(), "{name}: the Siqod code generator crashed
{}
{case}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("
", "
");
        assert!(!got.starts_with("S "), "{name}: the Siqod code generator skipped the program: {got}");
        if want.trim_end() != got.trim_end() {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            let show = |l: Option<&&str>| l.map(|l| l.chars().take(300).collect::<String>()).unwrap_or_default();
            panic!("{name}: the code differs at line {at}
{case}
--- rust
{}
--- siqod
{}", show(w.get(at)), show(g.get(at)));
        }
        if want.starts_with("U ") {
            rejected += 1;
        } else {
            compiled += 1;
            if want.lines().any(|l| l.starts_with("D ") && l != "D 104") {
                tasks += 1;
            }
            if name == "fs_files.sq" || name == "env_args.sq" || name == "time_clock.sq" {
                sys += 1;
            }
        }
    }
    assert!(compiled >= 145, "{compiled} programs compiled and compared");
    assert!(rejected >= 2, "{rejected} rejected programs compared");
    assert!(tasks >= 4, "{tasks} programs with tasks compared");
    assert_eq!(sys, 3, "the file, environment and clock programs");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn the_tests_of_the_siqod_compiler_pass() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&dir).arg("test").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains(" 0 failed"), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    let passed: usize = text.lines().find_map(|l| l.strip_suffix(" failed")).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(passed >= 5, "only {passed} tests ran:\n{text}");
}

/// The result of `siq build` for a single-file program as the Rust compiler computes it: the bytes of the
/// executable (followed by those of the program database for Windows with `debug`), or the error lines.
/// `None` when the program does not check.
fn rust_executable(text: &str, target: &str, debug: bool, name: &str) -> Option<Result<Vec<u8>, Vec<String>>> {
    // Named like the file `siqod_executable` writes: the trace table holds the name (debug information
    // the whole path).
    let file = siqod::source::SourceFile::new(name, text);
    let mut diags = vec![];
    let (prog, mut cx) = siqod::driver::build(&file, &mut diags, Default::default())?;
    let opts = siqod::runtime::RuntimeOptions { debug, ..Default::default() };
    if debug && target == "windows" {
        return Some(siqod::pe::build_exe_and_pdb(&prog, &mut cx, opts, "output.pdb").map(|(exe, pdb)| [exe, pdb].concat()));
    }
    Some(siqod::codegen::executable(&prog, &mut cx, siqod::codegen::Target::parse(target).unwrap(), opts))
}

/// The Siqod compiler's `build FILE --std DIR -o OUT --target T [-g]`: the bytes it wrote (the executable,
/// then the program database it may write next to it), or its error lines.
fn siqod_executable(exe: &Path, scratch: &Path, text: &str, std_dir: &Path, target: &str, debug: bool) -> Result<Vec<u8>, Vec<String>> {
    let input = scratch.join("input.sq");
    let output = scratch.join("output.bin");
    let pdb = scratch.join("output.pdb");
    let _ = std::fs::remove_file(&output);
    let _ = std::fs::remove_file(&pdb);
    std::fs::write(&input, text).unwrap();
    let out = std::process::Command::new(exe).arg("build").arg(&input).arg("--std").arg(std_dir).arg("-o").arg(&output).arg("--target").arg(target).args(debug.then_some("-g")).output().unwrap();
    let stdout = both(&out).replace('\r', "");
    // A built program may print warnings first; a rejected one ends with status 1 and diagnostics.
    let built = stdout.lines().any(|l| l.starts_with("wrote "));
    let known = |l: &str| l.starts_with("error") || l.starts_with("warning[") || l.starts_with("  --> ") || l.starts_with("   |") || l.starts_with("   = ") || l.starts_with("wrote ");
    assert!(built || stdout.lines().all(known) && !stdout.is_empty(), "the Siqod compiler crashed\n{stdout}\n{}", String::from_utf8_lossy(&out.stderr));
    if built {
        let mut bytes = std::fs::read(&output).unwrap();
        bytes.extend(std::fs::read(&pdb).unwrap_or_default());
        Ok(bytes)
    } else {
        Err(stdout.lines().filter(|l| l.starts_with("error")).map(|l| l.strip_prefix("error: ").unwrap_or(l).to_string()).collect())
    }
}

/// The programs both backends are compared on: hand-written ones, the examples and the benchmarks.
fn executable_programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = vec![];
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/heap"), &mut files);
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lib"), &mut files);
    // Library programs too slow for the interpreters (`native.rs` runs them natively).
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slow"), &mut files);
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/comptime"), &mut files);
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench/perf"), &mut files);
    sources(&root.join("bench/gen/reference"), &mut files);
    files
}

/// Compare the executables of every program for `target` (with debug information with `debug`) byte for
/// byte; returns (identical, rejected by both, skipped for `comptime`: none any more).
fn compare_executables(target: &str, debug: bool) -> (usize, usize, usize) {
    let exe = build();
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    // Each test its own directory: the tests of the same target with and without `-g` run at once.
    let scratch = std::env::temp_dir().join(format!("siqod-exe-{target}{}-{}", if debug { "-g" } else { "" }, std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut same, mut rejected, mut comptime) = (0, 0, 0);
    for path in executable_programs() {
        let case = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let input = if debug { scratch.join("input.sq").to_string_lossy().into_owned() } else { "input.sq".to_string() };
        let Some(want) = rust_executable(&case, target, debug, &input) else { continue };
        let got = siqod_executable(&exe, &scratch, &case, &std_dir, target, debug);
        match (want, got) {
            (Ok(w), Ok(g)) => {
                let at = w.iter().zip(&g).position(|(a, b)| a != b);
                assert!(w == g, "{name}: the executables differ (lengths {} and {}, first difference at {at:?})", w.len(), g.len());
                same += 1;
            }
            (Err(w), Err(g)) => {
                assert_eq!(w, g, "{name}: the errors differ");
                rejected += 1;
            }
            (Ok(_), Err(g)) if g.iter().any(|l| l.contains("`comptime`")) => comptime += 1,
            (w, g) => panic!("{name}: rust {:?}, siqod {:?}", w.map(|b| b.len()), g.map(|b| b.len())),
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    (same, rejected, comptime)
}

/// Linux executables (static and dynamically linked ones) written by the Siqod compiler are the same bytes
/// as the ones the Rust compiler writes; they cannot be run on every host, so the bytes are compared.
#[test]
fn linux_executables_written_in_siqod_are_byte_identical_to_the_ones_written_in_rust() {
    let (same, rejected, comptime) = compare_executables("linux", false);
    assert!(same >= 160, "{same} executables compared");
    assert_eq!(comptime, 0, "programs skipped for comptime");
    assert!(rejected >= 2, "{rejected} rejected programs compared");
}

/// The same for Windows executables (PE images with the Windows runtime, fibers and kernel32 system calls).
#[test]
fn windows_executables_written_in_siqod_are_byte_identical_to_the_ones_written_in_rust() {
    let (same, rejected, comptime) = compare_executables("windows", false);
    assert!(same >= 160, "{same} executables compared");
    assert_eq!(comptime, 0, "programs skipped for comptime");
    assert!(rejected >= 2, "{rejected} rejected programs compared");
}

/// The same for macOS executables (Mach-O images for AArch64: the translated code, the shim over libSystem,
/// chained fixups and the code signature).
#[test]
fn macos_executables_written_in_siqod_are_byte_identical_to_the_ones_written_in_rust() {
    let (same, rejected, comptime) = compare_executables("macos", false);
    assert!(same >= 160, "{same} executables compared");
    assert_eq!(comptime, 0, "programs skipped for comptime");
    assert!(rejected >= 2, "{rejected} rejected programs compared");
}

/// The same for Linux AArch64 executables (static ELF images of the translated code with the system call shim;
/// programs calling C are refused by both with E0218).
#[test]
fn linux_arm64_executables_written_in_siqod_are_byte_identical_to_the_ones_written_in_rust() {
    let (same, rejected, comptime) = compare_executables("linux-arm64", false);
    assert!(same >= 160, "{same} executables compared");
    assert_eq!(comptime, 0, "programs skipped for comptime");
    assert!(rejected >= 6, "{rejected} rejected programs compared");
}

/// The same for WebAssembly modules (`--target wasm`: the runtime text both compilers assemble, structured
/// control flow, the drop functions and closure tables), and the same refusals (E0218).
#[test]
fn wasm_modules_written_in_siqod_are_byte_identical_to_the_ones_written_in_rust() {
    let (same, rejected, comptime) = compare_executables("wasm", false);
    assert!(same >= 150, "{same} modules compared");
    assert_eq!(comptime, 0, "programs skipped for comptime");
    assert!(rejected >= 10, "{rejected} rejected programs compared");
}

/// `build -g`: the debug information (DWARF and the symbols of ELF and Mach-O images, the program database
/// of Windows executables) is the Rust compiler's too.
#[test]
fn debug_information_written_in_siqod_is_byte_identical_to_the_one_written_in_rust() {
    for target in ["linux", "linux-arm64", "macos", "windows"] {
        let (same, _, _) = compare_executables(target, true);
        assert!(same >= 160, "{target}: {same} executables compared");
    }
}

/// Executables built by the Siqod compiler run and print what the programs mean.
#[cfg(windows)]
#[test]
fn windows_executables_built_by_the_siqod_compiler_run() {
    let exe = build();
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let scratch = std::env::temp_dir().join(format!("siqod-exerun-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let cases: [(&str, &str); 4] = [
        ("use std.io\npub fn main() !io {\n    io.print(\"hello, world\")\n}\n", "hello, world"),
        (
            "use std.io\nfn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}\npub fn main() !io {\n    var s = 0\n    for i in 1..=100 {\n        s += i\n    }\n    io.print(\"{s} {fib(24)}\")\n}\n",
            "5050 46368",
        ),
        (
            "use std.io\nstruct P {\n    name: Str\n    age: Int\n}\npub fn main() !io {\n    var people: List[P] = []\n    for n in [\"ada\", \"alan\", \"grace\"] {\n        people.push(P { name: n.upper(), age: n.len() * 10 })\n    }\n    let names = people.map(|p| \"{p.name}:{p.age}\")\n    io.print(names.join(\",\"))\n    var counts: Map[Str, Int] = Map.new()\n    for w in \"a b a c b a\".split(\" \") {\n        counts.insert(w, counts.get(w).unwrap_or(0) + 1)\n    }\n    io.print(\"{counts.get(\"a\").unwrap_or(0)} {counts.len()}\")\n}\n",
            "ADA:30,ALAN:40,GRACE:50\n3 3",
        ),
        (
            "use std.io\nuse std.task\nfn work(n: Int) -> Int {\n    n * n\n}\npub fn main() !io !async {\n    let total = task.scope(|s| {\n        let handles = [1, 2, 3].map(|n| s.spawn(|| work(n)))\n        handles.map(|h| h.join()).sum()\n    })\n    io.print(\"{total}\")\n}\n",
            "14",
        ),
    ];
    for (k, (src, want)) in cases.iter().enumerate() {
        let out = siqod_executable(&exe, &scratch, src, &std_dir, "windows", false);
        let bytes = match out {
            Ok(b) => b,
            Err(e) => panic!("case {k}: {e:?}"),
        };
        let path = scratch.join(format!("case{k}.exe"));
        std::fs::write(&path, bytes).unwrap();
        let run = std::process::Command::new(&path).output().unwrap();
        let got = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
        assert!(run.status.success() && got.trim_end() == *want, "case {k}: {got:?} {:?}", String::from_utf8_lossy(&run.stderr));
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Build the `selfhost` package with `compiler` (the Siqod compiler at `exe`) for `target` into `out`.
fn compile_selfhost(exe: &Path, target: &str, out: &Path) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let run = std::process::Command::new(exe).arg("build").arg(&dir).arg("--std").arg(&std_dir).arg("-o").arg(out).arg("--target").arg(target).output().unwrap();
    let stdout = both(&run);
    assert!(run.status.success() && stdout.lines().any(|l| l.starts_with("wrote ")), "the Siqod compiler failed on the selfhost package for {target}:\n{stdout}\n{}", String::from_utf8_lossy(&run.stderr));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The bootstrap. The Siqod compiler built by the Rust one (stage 1) compiles the `selfhost` package into stage 2;
/// stage 2 compiles it again into stage 3. The Rust compiler's executables are the reference: stage 2 and stage 3
/// must be the same bytes, for Windows, Linux (x86-64 and AArch64) and macOS (only compared, never run, on other hosts).
/// Takes about half a minute: the Siqod compiler compiles its own 30 000 lines in a few seconds per pass.
#[test]
fn the_siqod_compiler_compiles_itself_and_the_result_compiles_itself_to_the_same_bytes() {
    let stage1 = build();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let scratch = std::env::temp_dir().join(format!("siqod-bootstrap-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let host = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let ext = |t: &str| if t == "windows" { ".exe" } else { "" };
    let mut stage2_host = None;
    for target in ["windows", "linux", "linux-arm64", "macos"] {
        // The Rust compiler's executable of the package.
        let reference = scratch.join(format!("rust-{target}{}", ext(target)));
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&dir).arg("build").arg("--target").arg(target).arg("-o").arg(&reference).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let want = std::fs::read(&reference).unwrap();
        // Stage 2: compiled by stage 1.
        let stage2 = scratch.join(format!("stage2-{target}{}", ext(target)));
        compile_selfhost(&stage1, target, &stage2);
        let got = std::fs::read(&stage2).unwrap();
        assert!(want == got, "stage 2 for {target} differs from the Rust compiler's executable (lengths {} and {})", want.len(), got.len());
        if target == host {
            stage2_host = Some(stage2);
        }
    }
    // Stage 3: compiled by stage 2, which is itself a product of the Siqod compiler.
    let stage2 = stage2_host.unwrap();
    for target in ["windows", "linux", "linux-arm64", "macos"] {
        let stage3 = scratch.join(format!("stage3-{target}{}", ext(target)));
        compile_selfhost(&stage2, target, &stage3);
        let want = std::fs::read(scratch.join(format!("rust-{target}{}", ext(target)))).unwrap();
        let got = std::fs::read(&stage3).unwrap();
        assert!(want == got, "stage 3 for {target} differs from the Rust compiler's executable (lengths {} and {})", want.len(), got.len());
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// `bootstrap/bootstrap.sh` (`bootstrap.ps1` on Windows) with the Rust compiler as the seed: three stages, stage 2 =
/// stage 3 (and stage 1, while both compilers are in lockstep), the result installed where `SIQ_INSTALL` says and
/// the same bytes as the compiler the other tests build.
#[test]
fn the_bootstrap_script_builds_siq_from_the_seed() {
    let stage1 = build();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let install = std::env::temp_dir().join(format!("siqod-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&install);
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(root.join("bootstrap/bootstrap.ps1"));
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.arg(root.join("bootstrap/bootstrap.sh"));
        c
    };
    let out = cmd.env("SIQ_SEED", env!("CARGO_BIN_EXE_siq")).env("SIQ_INSTALL", &install).output().unwrap();
    let text = both(&out).replace("\r\n", "\n");
    assert!(out.status.success(), "{text}");
    assert!(text.contains("not listed in bootstrap/seeds.sha256") || text.contains("not listed in bootstrap\\seeds.sha256"), "{text}");
    assert!(text.contains("stage 1 = stage 2 = stage 3"), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("stage ") && l.contains(": ")).count(), 3, "{text}");
    let installed = install.join(if cfg!(windows) { "siq.exe" } else { "siq" });
    assert!(std::fs::read(&installed).unwrap() == std::fs::read(&stage1).unwrap(), "the installed compiler is not the one built by `siq build`");
    let _ = std::fs::remove_dir_all(&install);
}

/// Packages: the program of a package (modules found from `use pkg.x`, a dependency by path, import aliases, qualified
/// names) lowers to the same SIR in Siqod as in Rust, and so does the `selfhost` package itself.
#[test]
fn packages_in_siqod_lower_like_the_packages_in_rust() {
    let exe = build();
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let scratch = std::env::temp_dir().join(format!("siqod-pkgcmp-{}", std::process::id()));
    let (app, lib) = (scratch.join("app"), scratch.join("libs/greet"));
    for d in [app.join("src/util"), lib.join("src")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let write = |path: PathBuf, text: &str| std::fs::write(path, text).unwrap();
    write(app.join("siq.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\ngreet = { path = \"../libs/greet\", caps = [\"io\"] }\n");
    write(
        app.join("src/main.sq"),
        "use pkg.geo\nuse pkg.util.text as t\nuse greet\nuse greet.extra\nfn main() {\n    let p = geo.Point { x: 3, y: 4 }\n    print(t.show_point(p))\n    print(geo.norm2(p))\n    print(greet.hello(\"ada\"))\n    print(extra.shout(\"hey\"))\n    match geo.quadrant(p) {\n        geo.Quadrant.First => print(\"first\")\n        _ => print(\"other\")\n    }\n}\n",
    );
    write(
        app.join("src/geo.sq"),
        "pub struct Point {\n    pub x: Int\n    pub y: Int\n}\npub enum Quadrant {\n    First\n    Second\n}\npub fn norm2(p: Point) -> Int {\n    p.x * p.x + p.y * p.y\n}\npub fn quadrant(p: Point) -> Quadrant {\n    if p.x > 0 and p.y > 0 { Quadrant.First } else { Quadrant.Second }\n}\n",
    );
    write(app.join("src/util/text.sq"), "use pkg.geo\npub fn show_point(p: geo.Point) -> Str {\n    \"({p.x}, {p.y})\"\n}\n");
    write(lib.join("siq.toml"), "[package]\nname = \"greet\"\nversion = \"1.4.2\"\nedition = \"2027\"\n");
    write(lib.join("src/lib.sq"), "pub fn hello(name: Str) -> Str {\n    \"hello, {name}\"\n}\n");
    write(lib.join("src/extra.sq"), "pub fn shout(s: Str) -> Str {\n    \"{s}!\"\n}\n");
    let selfhost = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    for (dir, expect_fns) in [(&app, 5), (&selfhost, 1000)] {
        let want = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(dir).args(["sir", "src/main.sq", "--lowered", "--rc"]).output().unwrap();
        assert!(want.status.success(), "{}", String::from_utf8_lossy(&want.stderr));
        let got = std::process::Command::new(&exe).current_dir(dir).arg("psir").arg("src/main.sq").arg(&std_dir).arg("rc").output().unwrap();
        let (want, got) = (String::from_utf8_lossy(&want.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&got.stdout).replace("\r\n", "\n"));
        assert!(want.matches("\nfn ").count() + 1 >= expect_fns, "{} functions", want.matches("\nfn ").count());
        if want.trim_end() != got.trim_end() {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            panic!("{}: the lowered programs differ at line {at}\n--- rust\n{:?}\n--- siqod\n{:?}", dir.display(), w.get(at), g.get(at));
        }
    }
    // And the executables: a package program is the same bytes, for both targets.
    for target in ["windows", "linux"] {
        let reference = scratch.join(format!("rust-{target}"));
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&app).arg("build").arg("--target").arg(target).arg("-o").arg(&reference).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let ours = scratch.join(format!("siqod-{target}"));
        let out = std::process::Command::new(&exe).arg("build").arg(&app).arg("--std").arg(&std_dir).arg("--target").arg(target).arg("-o").arg(&ours).output().unwrap();
        assert!(both(&out).lines().any(|l| l.starts_with("wrote ")), "{}", both(&out));
        assert!(std::fs::read(&reference).unwrap() == std::fs::read(&ours).unwrap(), "the {target} executables of the package differ");
    }
    // `selfhost build` finds the package from a file inside it and names the output after it.
    let out = std::process::Command::new(&exe).current_dir(&app).arg("build").arg("--std").arg(&std_dir).arg("--target").arg(if cfg!(windows) { "windows" } else { "linux" }).output().unwrap();
    assert!(both(&out).lines().any(|l| l.starts_with("wrote ")), "{}", both(&out));
    assert!(app.join("target").join(if cfg!(windows) { "demo.exe" } else { "demo" }).exists());
    #[cfg(windows)]
    {
        let run = std::process::Command::new(app.join("target/demo.exe")).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"), "(3, 4)\n25\nhello, ada\nhey!\nfirst\n");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// The programs that use `comptime` (`tests/comptime`, and the concurrency example).
fn comptime_programs() -> Vec<PathBuf> {
    let mut files = vec![];
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/comptime"), &mut files);
    files.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/concurrency.sq"));
    files
}

/// Programs whose `comptime` evaluation fails (`tests/comptime_err`).
fn comptime_failures() -> Vec<PathBuf> {
    let mut files = vec![];
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/comptime_err"), &mut files);
    files
}

/// `comptime` evaluation in Siqod (an SIR interpreter) leaves the same program as the Rust one: the SIR after
/// evaluation and reference counting is the same text, and differs from the program before evaluation.
#[test]
fn comptime_evaluation_in_siqod_matches_the_interpreter_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-ctcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let files = comptime_programs();
    assert!(files.len() >= 20, "{} comptime programs", files.len());
    for path in &files {
        let case = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let want = match siqod::driver::built_text(&case) {
            Some(Ok(text)) => text,
            other => panic!("{name}: the Rust compiler does not build it: {other:?}"),
        };
        let before = siqod::driver::lowered_text(&case, true).unwrap();
        assert!(want != before, "{name}: nothing was evaluated");
        std::fs::write(&input, &case).unwrap();
        let out = std::process::Command::new(&exe).arg("sir").arg(&input).arg(root.join("compiler/std")).arg("rc").arg("comptime").output().unwrap();
        assert!(out.status.success(), "{name}: the Siqod compiler crashed\n{}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
        if want.trim_end() != got.trim_end() {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            panic!("{name}: the programs differ at line {at}\n--- rust\n{}\n--- siqod\n{}", w.get(at).unwrap_or(&""), g.get(at).unwrap_or(&""));
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// A `comptime` that fails (a trap, an overflow, running out of steps, a value that is not a scalar) is
/// reported with the same message by both compilers, and the Siqod `build` fails with them.
#[test]
fn comptime_failures_in_siqod_are_reported_like_the_ones_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-ctfail-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let files = comptime_failures();
    assert!(files.len() >= 5, "{} failing programs", files.len());
    let mut messages = 0;
    for path in &files {
        let case = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let want = match siqod::driver::built_text(&case) {
            Some(Err(heads)) => heads,
            other => panic!("{name}: the Rust compiler does not reject it: {other:?}"),
        };
        std::fs::write(&input, &case).unwrap();
        let out = std::process::Command::new(&exe).arg("sir").arg(&input).arg(root.join("compiler/std")).arg("rc").arg("comptime").output().unwrap();
        let got: Vec<String> = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").lines().map(str::to_string).collect();
        assert_eq!(want, got, "{name}: the errors differ");
        // `build` prints the diagnostics as `siq build` does and ends with a failure status.
        let out = std::process::Command::new(&exe).arg("build").arg(&input).arg("--std").arg(root.join("compiler/std")).arg("-o").arg(scratch.join("out.bin")).output().unwrap();
        let built = both(&out).replace("\r\n", "\n");
        assert!(!out.status.success(), "{name}: the build succeeded");
        let shown = input.display().to_string().replace('\\', "/");
        let file = siqod::source::SourceFile::new(shown, case.as_str());
        let mut diags = vec![];
        let _ = siqod::driver::build(&file, &mut diags, siqod::lower::Options::default());
        diags.sort_by_key(|d| d.span.lo);
        let full = siqod::diag::render_human(&diags, &file);
        assert!(built.trim_end() == full.trim_end(), "{name}: the build errors differ\n{}", first_difference(&full, &built));
        messages += want.len();
    }
    assert!(messages >= 30, "{messages} messages compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Machine code (without and with the runtime) of the programs that use `comptime`: the constants are in place
/// before code generation, so the bytes are the same.
#[test]
fn code_generation_after_comptime_in_siqod_matches_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-ctcode-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    for path in &comptime_programs() {
        let case = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        std::fs::write(&input, &case).unwrap();
        for rt in [false, true] {
            let want = if rt { siqod::driver::code_text_rt(&case) } else { siqod::driver::code_text(&case) }.unwrap();
            let mut cmd = std::process::Command::new(&exe);
            cmd.arg("code").arg(&input).arg(root.join("compiler/std"));
            if rt {
                cmd.arg("rt");
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "{name}: the Siqod code generator crashed\n{}", String::from_utf8_lossy(&out.stderr));
            let got = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            if want.trim_end() != got.trim_end() {
                let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
                let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
                let show = |l: Option<&&str>| l.map(|l| l.chars().take(300).collect::<String>()).unwrap_or_default();
                panic!("{name} (runtime {rt}): the code differs at line {at}\n--- rust\n{}\n--- siqod\n{}", show(w.get(at)), show(g.get(at)));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// The optimizer in Siqod (`opt.sq`) leaves the same program as the one in Rust (`opt.rs`): every program of
/// the repository, mutated copies of them, and each pass on its own.
#[test]
fn the_optimizer_in_siqod_matches_the_optimizer_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-optcmp-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut files = vec![];
    for dir in ["examples", "bench", "compiler/tests/opt", "compiler/tests/opt_traps", "compiler/tests/comptime", "compiler/tests/heap", "compiler/tests/lib"] {
        sources(&root.join(dir), &mut files);
    }
    let mut rng = Rng(0x0975_1C0D_E5EE_D011);
    let mut cases: Vec<(String, Option<(&str, u32)>)> = vec![];
    let singles = [("fold", siqod::opt::FOLD), ("params", siqod::opt::PARAMS), ("branch", siqod::opt::BRANCH), ("cfg", siqod::opt::CFG), ("dce", siqod::opt::DCE), ("sroa", siqod::opt::SROA), ("inline", siqod::opt::INLINE), ("loop", siqod::opt::LOOP), ("pure", siqod::opt::PURE), ("memo", siqod::opt::MEMO)];
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("
", "
");
        cases.push((text.clone(), None));
        if n % 5 == 0 {
            cases.extend((0..2).map(|_| (mutate(&text, &mut rng), None)));
        }
        if path.starts_with(root.join("compiler/tests/opt")) {
            cases.extend(singles.iter().map(|s| (text.clone(), Some(*s))));
        }
    }
    let mut compared = 0;
    for (k, (case, single)) in cases.iter().enumerate() {
        let passes = single.map_or(siqod::opt::ALL, |s| s.1);
        let want = match siqod::driver::built_text_opt(case, passes) {
            Some(Ok(text)) => text,
            _ => continue,
        };
        std::fs::write(&input, case).unwrap();
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("sir").arg(&input).arg(root.join("compiler/std")).arg("rc").arg("comptime");
        match single {
            Some((name, _)) => cmd.arg(format!("opt={name}")),
            None => cmd.arg("opt"),
        };
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "case {k}: the Siqod optimizer crashed
{}
{case}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("
", "
");
        if want.trim_end() != got.trim_end() {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            panic!("case {k} ({single:?}): the optimized programs differ at line {at}
{case}
--- rust
{}
--- siqod
{}", w.get(at).unwrap_or(&""), g.get(at).unwrap_or(&""));
        }
        compared += 1;
    }
    assert!(compared > 150, "{compared} programs compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Machine code without the optimizer (`--no-opt` / `noopt`) is the same in both compilers, and differs from the
/// optimized code for programs the optimizer can improve.
#[test]
fn code_generation_without_the_optimizer_matches_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-noopt-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut cases = plain_programs();
    cases.push("fn f(a: Int) -> Int {
    let x = 2 + 3
    if x > 4 and a > 0 { a * 1 + 0 } else { x }
}
".to_string());
    let mut differs = 0;
    for (k, case) in cases.iter().enumerate() {
        let Some(want) = siqod::driver::code_text_opt(case, 0) else { continue };
        std::fs::write(&input, case).unwrap();
        let out = std::process::Command::new(&exe).arg("code").arg(&input).arg(root.join("compiler/std")).arg("noopt").output().unwrap();
        assert!(out.status.success(), "case {k}: the Siqod code generator crashed
{}
{case}", String::from_utf8_lossy(&out.stderr));
        let got = String::from_utf8_lossy(&out.stdout).replace("
", "
");
        assert!(got.trim_end() == want.trim_end(), "case {k}: the code differs
{case}
--- rust
{want}
--- siqod
{got}");
        if siqod::driver::code_text_opt(case, siqod::opt::ALL).as_deref() != Some(want.as_str()) {
            differs += 1;
        }
    }
    assert!(differs >= 3, "{differs} programs compile differently with the optimizer");
    let _ = std::fs::remove_dir_all(&scratch);
}

// ---------------------------------------------------------------------------------------------------
// Diagnostics: `selfhost check` prints what `siq check` prints.

/// What `siq check` prints for `text` (diagnostics on stderr, then `ok` when there are no errors), as
/// human text, as JSON and as one line per finding, and whether there were errors.
fn rust_report(name: &str, text: &str) -> (String, String, String, bool) {
    let file = siqod::source::SourceFile::new(name, text);
    let mut diags = vec![];
    siqod::driver::check(&file, &mut diags);
    diags.sort_by_key(|d| d.span.lo);
    let failed = siqod::diag::has_errors(&diags);
    let mut human = siqod::diag::render_human(&diags, &file);
    let mut brief = siqod::diag::render_brief(&diags, &file);
    if !failed {
        human.push_str("ok\n");
        brief.push_str("ok\n");
    }
    let json = format!("[{}]", siqod::diag::render_json(&diags, &file));
    (human, json, brief, failed)
}

/// The output of `selfhost check` in `dir` for the file `name`, with `flag` when not empty.
fn siqod_report(exe: &Path, dir: &Path, name: &str, flag: &str) -> (String, bool) {
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let mut cmd = std::process::Command::new(exe);
    cmd.current_dir(dir).arg("check").arg(name).arg("--std").arg(&std_dir);
    if !flag.is_empty() {
        cmd.arg(flag);
    }
    let out = cmd.output().unwrap();
    let text = both(&out).replace("\r\n", "\n");
    (text, out.status.success())
}

/// A readable first difference between two texts.
fn first_difference(want: &str, got: &str) -> String {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
    let show = |l: Option<&&str>| l.map(|l| l.chars().take(300).collect::<String>()).unwrap_or_else(|| "<end>".into());
    let lo = at.saturating_sub(3);
    format!("first difference at line {at}\n--- rust\n{}\n--- siqod\n{}\n(rust line: {}, siqod line: {})", w[lo..(at + 4).min(w.len())].join("\n"), g[lo..(at + 4).min(g.len())].join("\n"), show(w.get(at)), show(g.get(at)))
}

/// Compare the reports for `text`; `formats` also compares the JSON and the one-line forms.
/// Returns the number of diagnostics (error lines of the human form) both agree on.
fn same_report(exe: &Path, dir: &Path, label: &str, text: &str, formats: bool) -> usize {
    std::fs::write(dir.join("case.sq"), text).unwrap();
    // A program that makes the Rust checker's own consistency check fail (a user item named like a library one) is skipped.
    let Ok((human, json, brief, failed)) = std::panic::catch_unwind(|| rust_report("case.sq", text)) else { return 0 };
    let (got, success) = siqod_report(exe, dir, "case.sq", "");
    assert!(human.trim_end() == got.trim_end(), "{label}: the reports differ\n{}\n--- program\n{text}", first_difference(&human, &got));
    assert_eq!(!failed, success, "{label}: the exit status differs");
    if formats {
        let (got, _) = siqod_report(exe, dir, "case.sq", "--json");
        assert!(json.trim_end() == got.trim_end(), "{label}: the JSON differs\n{}\n--- program\n{text}", first_difference(&json, &got));
        let (got, _) = siqod_report(exe, dir, "case.sq", "--brief");
        assert!(brief.trim_end() == got.trim_end(), "{label}: the one-line form differs\n{}\n--- program\n{text}", first_difference(&brief, &got));
    }
    human.lines().filter(|l| l.starts_with("error[") || l.starts_with("warning[")).count()
}

/// The broken programs of `tests/diag`, written by hand: at least one for every code the checker reports.
fn broken_programs() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/diag");
    let mut files = vec![];
    sources(&dir, &mut files);
    files.into_iter().map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"))).collect()
}

#[test]
fn diagnostics_in_siqod_match_rust_on_hand_written_broken_programs() {
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-diag-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let cases = broken_programs();
    assert!(cases.len() >= 60, "{} programs", cases.len());
    let (mut with_diags, mut total) = (0, 0);
    for (name, text) in &cases {
        let n = same_report(&exe, &scratch, name, text, true);
        if n > 0 {
            with_diags += 1;
        }
        total += n;
    }
    assert!(with_diags >= 60, "{with_diags} programs with diagnostics");
    assert!(total >= 100, "{total} diagnostics compared");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn diagnostics_in_siqod_match_rust_on_mutated_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    sources(&root.join("compiler/tests/comptime"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-diagmut-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0xD1A6_0057_1357_9BDF);
    let (mut with_diags, mut valid, mut semantic) = (0, 0, 0);
    for (n, path) in files.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        // The file itself, and a few broken copies of it.
        if n % 4 == 0 {
            same_report(&exe, &scratch, &path.display().to_string(), &text, false);
            valid += 1;
        }
        for round in 0..2 {
            let broken = mutate(&text, &mut rng);
            let label = format!("{} (mutant {round})", path.display());
            if same_report(&exe, &scratch, &label, &broken, false) > 0 {
                with_diags += 1;
            }
        }
        // Edits that keep the program parseable but often make it wrong.
        for round in 0..3 {
            let broken = semantic_mutate(&text, &mut rng);
            let label = format!("{} (edit {round})", path.display());
            if same_report(&exe, &scratch, &label, &broken, false) > 0 {
                with_diags += 1;
                semantic += 1;
            }
        }
    }
    // The compiler's own sources, edited.
    let mut own = vec![];
    sources(&root.join("selfhost/src"), &mut own);
    for path in own.iter().step_by(7) {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let broken = semantic_mutate(&text, &mut rng);
        same_report(&exe, &scratch, &format!("{} (edit)", path.display()), &broken, false);
    }
    assert!(valid >= 5);
    assert!(with_diags >= 60, "{with_diags} mutants with diagnostics");
    assert!(semantic >= 40, "{semantic} edited programs with diagnostics");
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
#[ignore]
fn probe_syntax_diagnostics() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    sources(&root.join("selfhost"), &mut files);
    sources(&root.join("compiler/std"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-diagprobe-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut rng = Rng(0xABCD_0057_1357_9BDF);
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut compared = 0;
    for (n, path) in files.iter().enumerate() {
        if n % 3 != 0 {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        for round in 0..rounds {
            let broken = mutate(&text, &mut rng);
            let file = siqod::source::SourceFile::new("case.sq", &broken);
            let mut diags = vec![];
            let _ = siqod::parser::parse(&file, &mut diags);
            if !siqod::diag::has_syntax_errors(&diags) {
                continue;
            }
            same_report(&exe, &scratch, &format!("{} (mutant {round})", path.display()), &broken, false);
            compared += 1;
        }
    }
    eprintln!("{compared} syntax cases compared");
}

#[test]
#[ignore]
fn probe_semantic_diagnostics() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let mut files = vec![];
    sources(&root.join("examples"), &mut files);
    sources(&root.join("bench"), &mut files);
    sources(&root.join("compiler/tests/comptime"), &mut files);
    sources(&root.join("compiler/tests/lib"), &mut files);
    sources(&root.join("compiler/tests/heap"), &mut files);
    let scratch = std::env::temp_dir().join(format!("siqod-diagsem-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let seed: u64 = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let (mut compared, mut with_diags) = (0, 0);
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        for round in 0..rounds {
            let broken = semantic_mutate(&text, &mut rng);
            let file = siqod::source::SourceFile::new("case.sq", &broken);
            let mut diags = vec![];
            let _ = siqod::parser::parse(&file, &mut diags);
            if siqod::diag::has_syntax_errors(&diags) {
                continue;
            }
            if same_report(&exe, &scratch, &format!("{} (mutant {round})", path.display()), &broken, false) > 0 {
                with_diags += 1;
            }
            compared += 1;
        }
    }
    eprintln!("{compared} semantic cases compared, {with_diags} with diagnostics");
}

/// `siq build` and `selfhost build` on broken programs: the diagnostics are printed the same way, the status is a
/// failure and nothing is written; a program with warnings only is built after printing them.
#[test]
fn build_in_siqod_refuses_programs_with_errors_like_rust_and_prints_warnings() {
    let exe = build();
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let scratch = std::env::temp_dir().join(format!("siqod-diagbuild-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut refused, mut warned) = (0, 0);
    for (name, text) in broken_programs() {
        let file = siqod::source::SourceFile::new("case.sq", &text);
        let mut diags = vec![];
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| siqod::driver::build(&file, &mut diags, siqod::lower::Options::default()).is_some()));
        let Ok(built) = built else { continue };
        // Programs that only the build path rejects (a missing `fn main`, the code generator's own limits) are not compared.
        if built && !diags.is_empty() {
            // Warnings only: compared when the program also has a `main` to build (tested below on a few).
            continue;
        }
        diags.sort_by_key(|d| d.span.lo);
        let want = siqod::diag::render_human(&diags, &file);
        std::fs::write(scratch.join("case.sq"), &text).unwrap();
        let out_file = scratch.join("case.bin");
        let _ = std::fs::remove_file(&out_file);
        let out = std::process::Command::new(&exe).current_dir(&scratch).arg("build").arg("case.sq").arg("--std").arg(&std_dir).arg("-o").arg(&out_file).output().unwrap();
        let got = both(&out).replace("\r\n", "\n");
        if built {
            continue;
        }
        assert!(!out.status.success(), "{name}: the build succeeded");
        assert!(!out_file.exists(), "{name}: an executable was written");
        assert!(want.trim_end() == got.trim_end(), "{name}: the diagnostics differ\n{}", first_difference(&want, &got));
        refused += 1;
    }
    assert!(refused >= 60, "{refused} programs refused");
    // Warnings are printed and the program is built.
    let text = "fn main() {\n    let unused = 1\n    print(\"hi\")\n}\n";
    std::fs::write(scratch.join("warn.sq"), text).unwrap();
    let out_file = scratch.join("warn.bin");
    let out = std::process::Command::new(&exe).current_dir(&scratch).arg("build").arg("warn.sq").arg("--std").arg(&std_dir).arg("-o").arg(&out_file).output().unwrap();
    let got = both(&out).replace("\r\n", "\n");
    assert!(out.status.success() && out_file.exists(), "{got}");
    let (human, _, _, failed) = rust_report("warn.sq", text);
    assert!(!failed);
    let warnings = human.trim_end().strip_suffix("ok").unwrap().to_string();
    assert!(got.starts_with(&warnings), "warnings differ\n{}", first_difference(&warnings, &got));
    assert!(got.lines().last().unwrap().starts_with("wrote "), "{got}");
    warned += 1;
    assert_eq!(warned, 1);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// A package whose modules have errors: `selfhost check` reports them with the file of each module.
#[test]
fn package_diagnostics_in_siqod_match_rust() {
    let exe = build();
    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let scratch = std::env::temp_dir().join(format!("siqod-diagpkg-{}", std::process::id()));
    let manifest = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";
    let cases: Vec<(&str, Vec<(&str, &str)>)> = vec![
        (
            "syntax",
            vec![("src/main.sq", "use pkg.geo\nfn main() {\n    print(geo.norm(1))\n}\n"), ("src/geo.sq", "pub fn norm( {\n}\n"), ("src/other.sq", "fn x() {\n")],
        ),
        (
            "semantic",
            vec![
                ("src/main.sq", "use pkg.net.http\nuse pkg.missing.module\nfn main() {\n    let unused = 1\n    print(http.get(\"a\"))\n}\n"),
                ("src/net/http.sq", "pub fn some() -> Int {\n    1\n}\npub fn get(s: Str) -> Str {\n    let get = 5\n    s\n}\n"),
            ],
        ),
        (
            "types",
            vec![
                ("src/main.sq", "use pkg.util\nfn main() {\n    let x: Int = util.name()\n    print(x)\n}\n"),
                ("src/util.sq", "pub fn name() -> Str {\n    \"n\"\n}\nfn dead(a: Int) -> Int {\n    a + \"x\"\n}\n"),
            ],
        ),
    ];
    let mut compared = 0;
    for (label, files) in &cases {
        let dir = scratch.join(label);
        std::fs::create_dir_all(dir.join("src/net")).unwrap();
        std::fs::write(dir.join("siq.toml"), manifest).unwrap();
        for (path, text) in files {
            std::fs::write(dir.join(path), text).unwrap();
        }
        let want = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&dir).arg("check").output().unwrap();
        let prefix = format!("{}/", dir.display().to_string().replace('\\', "/"));
        // macOS reaches the temporary directory through a link (`/var` is `/private/var`).
        let real = format!("{}/", std::fs::canonicalize(&dir).unwrap().display().to_string().replace('\\', "/"));
        let want = String::from_utf8_lossy(&want.stderr).replace("\r\n", "\n").replace('\\', "/").replace(&real, "").replace(&prefix, "");
        let got = std::process::Command::new(&exe).current_dir(&dir).arg("check").arg("--std").arg(&std_dir).output().unwrap();
        let got = both(&got).replace("\r\n", "\n");
        assert!(want.trim_end() == got.trim_end(), "{label}: the package reports differ\n{}", first_difference(&want, &got));
        assert!(want.contains("error["), "{label}: no error");
        compared += 1;
    }
    assert_eq!(compared, 3);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Functions that wait become state machines in both compilers alike (4.1): the same functions suspend
/// and the same closure shapes are frames (`sir --async`), and the programs after the transform are
/// the same text, for the programs with tasks and network waits.
#[test]
fn suspension_analysis_and_state_machines_match() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-coro-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let input = scratch.join("input.sq");
    let mut files = vec![];
    for dir in ["compiler/tests/cli/run", "compiler/tests/lib", "bench/tasks", "examples"] {
        sources(&root.join(dir), &mut files);
    }
    files.retain(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("use std.task") || t.contains("use std.net") || t.contains("use std.http")));
    assert!(files.len() >= 12, "{} programs with tasks", files.len());
    for path in &files {
        let case = std::fs::read_to_string(path).unwrap().replace("
", "
");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        std::fs::write(&input, &case).unwrap();
        let want = siqod::driver::async_text(&case).unwrap_or_else(|| panic!("{name} does not check"));
        assert!(want.contains("suspends "), "{name}: nothing waits
{want}");
        let out = std::process::Command::new(&exe).arg("sir").arg(&input).arg(root.join("compiler/std")).arg("async").output().unwrap();
        let got = String::from_utf8_lossy(&out.stdout).replace("
", "
");
        assert_eq!(want.trim_end(), got.trim_end(), "{name}: the analyses differ");
        let want = match siqod::driver::built_text(&case) {
            Some(Ok(text)) => text,
            other => panic!("{name}: the Rust compiler does not build it: {other:?}"),
        };
        let out = std::process::Command::new(&exe).arg("sir").arg(&input).arg(root.join("compiler/std")).arg("rc").arg("comptime").output().unwrap();
        let got = String::from_utf8_lossy(&out.stdout).replace("
", "
");
        if want.trim_end() != got.trim_end() {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            panic!("{name}: the programs differ at line {at}
--- rust
{}
--- siqod
{}", w.get(at).unwrap_or(&""), g.get(at).unwrap_or(&""));
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Freestanding images (4.1d) of the task programs are the Rust compiler's, byte for byte.
#[test]
fn freestanding_images_match() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build();
    let scratch = std::env::temp_dir().join(format!("siqod-free-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut files = vec![];
    for dir in ["compiler/tests/cli/run", "compiler/tests/lib"] {
        sources(&root.join(dir), &mut files);
    }
    files.retain(|p| p.file_name().unwrap().to_string_lossy().starts_with("task_"));
    assert!(files.len() >= 10, "{} task programs", files.len());
    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (want, got) = (scratch.join("want.bin"), scratch.join("got.bin"));
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).arg("build").arg(path).args(["--target", "freestanding", "-o"]).arg(&want).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let out = std::process::Command::new(&exe).arg("build").arg(path).arg("--std").arg(root.join("compiler/std")).args(["--target", "freestanding", "-o"]).arg(&got).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stdout));
        assert!(std::fs::read(&want).unwrap() == std::fs::read(&got).unwrap(), "{name}: the images differ");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}
