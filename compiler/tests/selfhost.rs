//! The compiler written in Siqod (`selfhost/`) against the compiler written in Rust: on every
//! source file of the repository, and on mutated copies of them (broken programs), the Siqod
//! lexer must print exactly what the Rust lexer does.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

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
        dir.join("target").join(if cfg!(windows) { "selfhost.exe" } else { "selfhost" })
    })
    .clone()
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
            let out = std::process::Command::new(&exe).arg("fmt").arg(&input).output().unwrap();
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
    let a = "use std.net\npub fn a() !net !panic {\n    net.connect()\n    todo()\n}\n";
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

#[test]
fn the_tests_of_the_siqod_compiler_pass() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&dir).arg("test").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains(" 0 failed"), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    let passed: usize = text.lines().find_map(|l| l.strip_suffix(" failed")).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(passed >= 5, "only {passed} tests ran:\n{text}");
}
