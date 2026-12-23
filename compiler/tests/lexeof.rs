//! A source cut anywhere is a diagnostic, never a trap (9.687, finding 006 of an outside fuzz campaign): the 20 bytes `fn main(){\nlet s="a\` (a text that
//! ends in a backslash) made `siq check` and `siq fix --all` stop with status 101 and "byte range 0..21 is not within a text of 20 bytes": the lexer read the
//! escape after the backslash past the end of the text. `check`, `fmt` and `fix --all` must answer every prefix of a program (cut at any byte, also in the
//! middle of a UTF-8 sequence) with a status below 100 and no message of the compiler's own traps. Every offset of one program with every lexical form is
//! tried; of the programs of `compiler/tests` and `examples`, a sample of cuts (the same every run), the cuts right after a backslash, a quote or a brace
//! included.

mod common;

use std::path::{Path, PathBuf};

/// What went wrong with a source that was cut (`None`: the three commands answered it).
fn trapped(dir: &Path, source: &[u8]) -> Option<String> {
    let file = dir.join("t.sq");
    for args in [&["check"][..], &["fmt"][..], &["fix", "--all"][..]] {
        std::fs::write(&file, source).unwrap();
        let mut a = args.to_vec();
        a.push("t.sq");
        let o = common::siq_in(dir, &a);
        let text = format!("{}{}", o.stdout, o.stderr);
        if o.status >= 100 || o.status < 0 || text.contains("byte range") || text.contains("panicked") || text.contains("internal error") {
            return Some(format!("`siq {}` of {} bytes {:?}: status {}: {}", args.join(" "), source.len(), String::from_utf8_lossy(source), o.status, text.lines().next().unwrap_or("")));
        }
    }
    None
}

fn run_cuts(tag: &str, cuts: &[(Vec<u8>, usize)]) {
    let base = common::scratch(tag);
    // Sampling can repeat a cut. Concurrent workers must never share or delete each other's directory.
    let indices: Vec<_> = (0..cuts.len()).collect();
    let bad: Vec<String> = common::parallel(&indices, |&i| {
        let (source, at) = &cuts[i];
        let dir = base.join(i.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let r = trapped(&dir, &source[..*at]);
        let _ = std::fs::remove_dir_all(&dir);
        r
    })
    .into_iter()
    .flatten()
    .collect();
    let _ = std::fs::remove_dir_all(&base);
    assert!(bad.is_empty(), "{} of {} cuts were not answered:\n{}", bad.len(), cuts.len(), bad.join("\n"));
}

#[test]
fn a_text_that_ends_in_a_backslash_is_a_diagnostic() {
    let dir = common::scratch("lexeof-report");
    std::fs::write(dir.join("t.sq"), b"fn main(){\nlet s=\"a\\").unwrap();
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("E0002") && o.stderr.contains("unterminated string literal"), "{}", o.stderr);
    assert!(!o.stderr.contains("byte range"), "{}", o.stderr);
    let f = common::siq_in(&dir, &["fmt", "t.sq"]);
    assert_eq!(f.status, 1, "{}{}", f.stdout, f.stderr);
    let fixed = common::siq_in(&dir, &["fix", "--all", "t.sq"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    // the same at the end of a character literal and of an interpolation
    for src in ["fn main(){\nlet c='\\", "fn main(){\nlet s=\"{1}\\", "fn main(){\nlet s=\"{\\", "fn main(){\nlet s=\"\\u{", "fn main(){\nlet s=\"\\x4", "fn main(){\nlet s=\"é\\"] {
        std::fs::write(dir.join("t.sq"), src).unwrap();
        let o = common::siq_in(&dir, &["check", "t.sq"]);
        assert_eq!(o.status, 1, "{src:?}: {}{}", o.stdout, o.stderr);
        assert!(!o.stderr.contains("byte range"), "{src:?}: {}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_prefix_of_a_program_with_every_lexical_form_is_answered() {
    let source = std::fs::read(common::root().join("compiler/tests/lexeof/torture.sq")).unwrap();
    let cuts: Vec<(Vec<u8>, usize)> = (0..=source.len()).map(|at| (source.clone(), at)).collect();
    run_cuts("lexeof-every", &cuts);
}

fn programs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            programs(&p, out);
        } else if p.extension().is_some_and(|x| x == "sq") {
            out.push(p);
        }
    }
}

#[test]
fn sampled_prefixes_of_the_programs_of_the_tests_and_the_examples_are_answered() {
    let mut files = vec![];
    programs(&common::root().join("compiler/tests"), &mut files);
    programs(&common::root().join("examples"), &mut files);
    files.sort();
    let mut seed: u64 = 12345;
    let mut next = move |n: usize| {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        ((seed / 256) as usize) % n.max(1)
    };
    let mut cuts = vec![];
    for _ in 0..30 {
        let source = std::fs::read(&files[next(files.len())]).unwrap();
        if source.is_empty() || source.len() > 40000 {
            continue;
        }
        // random cuts, a cut in the middle of a UTF-8 sequence when the program has one, and cuts right after the bytes that open a text
        for _ in 0..3 {
            cuts.push((source.clone(), next(source.len() + 1)));
        }
        let wide: Vec<usize> = (0..source.len()).filter(|&i| source[i] >= 0xC0).collect();
        if !wide.is_empty() {
            cuts.push((source.clone(), wide[next(wide.len())] + 1));
        }
        let openers: Vec<usize> = (0..source.len()).filter(|&i| matches!(source[i], b'\\' | b'"' | b'\'' | b'{')).collect();
        if !openers.is_empty() {
            let i = openers[next(openers.len())];
            cuts.push((source.clone(), i + 1));
            cuts.push((source.clone(), i));
        }
    }
    run_cuts("lexeof-sample", &cuts);
}

#[test]
fn the_eight_inputs_of_the_campaign_are_answered() {
    // the programs the campaign cut at random, 85 to 1008 bytes, that ended in a backslash inside a text
    let dir = common::root().join("compiler/tests/lexeof/campaign");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "sq")).collect();
    files.sort();
    assert_eq!(files.len(), 8);
    let cuts: Vec<(Vec<u8>, usize)> = files.iter().map(|f| std::fs::read(f).unwrap()).map(|s| { let n = s.len(); (s, n) }).collect();
    run_cuts("lexeof-campaign", &cuts);
    // and each is a refusal with a code, not a trap
    let work = common::scratch("lexeof-campaign-check");
    for f in files {
        std::fs::copy(&f, work.join("t.sq")).unwrap();
        let o = common::siq_in(&work, &["check", "t.sq"]);
        assert_eq!(o.status, 1, "{}: {}{}", f.display(), o.stdout, o.stderr);
        assert!(o.stderr.contains("E0002"), "{}: {}", f.display(), o.stderr);
    }
    let _ = std::fs::remove_dir_all(&work);
}
