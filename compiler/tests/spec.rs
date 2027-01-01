//! The specification a model writes Siqod from comes in layers, and every layer is checked by the compiler under
//! test:
//!
//! - `spec/core.md`: the core, under 1,500 tokens (cl100k_base; `bench/gen/spec_tokens.py` counts them, here a
//!   character budget stands in), enough for the 100 reference tasks of `bench/gen`;
//! - `spec/topics/*.md`: one sheet per subject, fetched when needed (`siq topic NAME`);
//! - `spec/siqod.llms.md`: the full reference (`siq topic full`).
//!
//! Every `siqod` code block in every layer must check without diagnostics; a block opened with ```` ```siqod run ````
//! runs, and when the next block is ```` ```output ```` its standard output must be that text. The layers are inside the
//! compiler (`selfhost/src/topicsrc.sq`, made by `siq topicsrc spec selfhost/src/topicsrc.sq`), and `siq topic`
//! prints exactly the files.

mod common;

use std::path::PathBuf;

/// The text of a file of `spec/`, with `\n` line ends.
fn spec(file: &str) -> String {
    std::fs::read_to_string(common::root().join("spec").join(file)).unwrap().replace("\r\n", "\n")
}

/// The sheets of `spec/topics`, as (name, text), sorted by name.
fn topics() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(common::root().join("spec/topics"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n")))
        .collect();
    v.sort();
    v
}

/// A fenced block of a layer: the words after the fence, the code, and the expected output when the next block
/// is an `output` block.
struct Block {
    info: String,
    code: String,
    output: Option<String>,
}

fn blocks(text: &str) -> Vec<Block> {
    let mut all: Vec<(String, String)> = vec![];
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        if let Some(info) = l.strip_prefix("```") {
            let mut body = String::new();
            for b in lines.by_ref() {
                if b == "```" {
                    break;
                }
                body.push_str(b);
                body.push('\n');
            }
            all.push((info.trim().to_string(), body));
        }
    }
    let mut out = vec![];
    let mut i = 0;
    while i < all.len() {
        let (info, code) = all[i].clone();
        if info == "siqod" || info == "siqod run" {
            let output = match all.get(i + 1) {
                Some((next, o)) if next == "output" => Some(o.clone()),
                _ => None,
            };
            out.push(Block { info, code, output });
        }
        i += 1;
    }
    out
}

/// Check (and run, where asked) every block of a layer; returns how many there were.
fn verify(name: &str, text: &str) -> usize {
    let bs = blocks(text);
    for (n, b) in bs.iter().enumerate() {
        let (ok, diags) = common::check(&b.code);
        assert!(ok && diags.trim() == "ok", "{name}: block {} does not check\n{}\n{diags}", n + 1, b.code);
        if b.info == "siqod run" {
            let got = common::interp(&b.code).unwrap_or_else(|e| panic!("{name}: block {} trapped: {e}\n{}", n + 1, b.code));
            if let Some(want) = &b.output {
                assert_eq!(got.trim_end(), want.trim_end(), "{name}: block {} printed other than its output block\n{}", n + 1, b.code);
            }
        }
    }
    bs.len()
}

#[test]
fn spec_examples_check() {
    let text = spec("siqod.llms.md");
    // It must fit in a prompt: under 4k tokens, about 16k characters. The detail lives in the topic sheets.
    assert!(text.len() < 16_000, "the reference has grown to {} characters", text.len());
    let blocks = verify("siqod.llms.md", &text);
    assert!(blocks >= 6, "only {blocks} blocks");
}

#[test]
fn the_core_is_small_and_its_examples_run() {
    let text = spec("core.md");
    // 1,500 tokens at about 2.9 characters a token for text like this; `bench/gen/spec_tokens.py` counts exactly.
    assert!(text.len() <= 4_400, "the core has grown to {} characters (1,500 tokens is about 4,400)", text.len());
    assert!(verify("core.md", &text) >= 1);
}

/// The facts whose absence made models fail at the first try: an `else if` arm in an example (without it a chain is written as nested
/// `else{ if` blocks, and a `}` goes missing), and what to write for a changed copy of a parameter (`mut p` is not that). Shortening the core
/// must not drop them again.
#[test]
fn the_core_keeps_the_facts_a_first_try_needs() {
    let core = spec("core.md");
    assert!(blocks(&core).iter().any(|b| b.code.contains("}else if ")), "no example of the core has an `else if` arm");
    for fact in ["for a local copy write `var n=n`", "a `fn` does not see their `let`s", "`and or not`", "Circle(Int)", "a list: `(1..=n).sum()`", "A `Res` must be used", "give no value; copies:", "give Opt"] {
        assert!(core.contains(fact), "the core lacks `{fact}`");
    }
}

#[test]
fn every_topic_sheet_checks() {
    let sheets = topics();
    let names: Vec<&str> = sheets.iter().map(|s| s.0.as_str()).collect();
    for want in ["collections", "errors", "ffi", "net", "packages", "simd", "targets", "tasks", "testing", "text", "ui"] {
        assert!(names.contains(&want), "no topic sheet `{want}`: {names:?}");
    }
    let mut ran = 0;
    for (name, text) in &sheets {
        assert!(text.starts_with(&format!("# Topic: {name}")) || text.starts_with("# Topic: "), "{name}: the first line is `# Topic: ...`");
        assert!(text.len() < 9_000, "{name}: a sheet is read whole; {} characters is too many", text.len());
        ran += verify(&format!("topics/{name}.md"), text);
    }
    assert!(ran >= 10, "only {ran} blocks in the sheets");
}

/// The core says which words cannot be names (a model wrote `let loop = ...`, external evaluation run 1): every keyword of the language
/// that the compiler refuses as a variable name is a word of the core, and the words the core lists as extra are refused.
#[test]
fn the_core_names_every_reserved_word() {
    let core = spec("core.md");
    let words: std::collections::BTreeSet<String> = core.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()).map(|w| w.to_string()).collect();
    let header = std::fs::read_to_string(common::root().join("compiler/std/cheader.sq")).unwrap();
    let line = header.lines().find(|l| l.starts_with("const KEYWORDS")).expect("the list of keywords of std.cheader");
    let keywords: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
    assert!(keywords.len() > 40, "{keywords:?}");
    let mut reserved = vec![];
    for kw in &keywords {
        let (ok, _) = common::check(&format!("fn main() {{
    let {kw} = 3
    print(1)
}}
"));
        if !ok {
            reserved.push(kw.to_string());
        }
    }
    assert!(reserved.len() > 30, "{reserved:?}");
    let missing: Vec<&String> = reserved.iter().filter(|w| !words.contains(w.as_str())).collect();
    assert!(missing.is_empty(), "words the compiler refuses as names that the core does not name: {missing:?}");
    // The line of the extra words: each of them is refused as a name.
    let extra = core.lines().find(|l| l.starts_with("- Reserved:")).expect("the Reserved line");
    let listed: Vec<&str> = extra.split('`').skip(1).step_by(2).flat_map(|c| c.split(' ')).collect();
    assert!(listed.len() >= 10, "{listed:?}");
    for w in listed {
        assert!(reserved.iter().any(|r| r == w), "`{w}` is listed as reserved but the compiler accepts it as a name");
    }
}

/// The application examples that are tests (`siq topic recipes`, the fixture example of the full reference) pass, and pass under `--sim` with its injected faults.
#[test]
fn the_example_tests_pass_also_under_sim() {
    let dir = common::scratch("recipes");
    let mut ran = 0;
    for file in ["topics/recipes.md", "siqod.llms.md"] {
        for b in blocks(&spec(file)).iter().filter(|b| b.code.contains("test\"")) {
            std::fs::write(dir.join("t.sq"), &b.code).unwrap();
            for args in [&["test", "t.sq"][..], &["test", "--sim", "t.sq"][..]] {
                let o = common::siq_in(&dir, args);
                assert_eq!(o.status, 0, "{file}: {args:?}\n{}\n{}{}", b.code, o.stdout, o.stderr);
            }
            ran += 1;
        }
    }
    assert!(ran >= 3, "only {ran} blocks with tests");
}

/// 9.733: the `time` sheet says what a program can ask of time (four clocks), what a fake clock reaches (the scheduler's timers too, not a socket wait), and what
/// `--sim` does, and it is listed where the other sheets are (`llms.txt`).
#[test]
fn the_time_sheet_states_the_four_clocks_and_what_a_fake_one_reaches() {
    let t = spec("topics/time.md");
    for want in ["**Monotonic**", "**Wall**", "**Logical**", "**Simulated**", "`time.fixed`", "`task.sleep`", "`task.with_deadline`", "A wait for a socket is the system's", "## Under `--sim`", "`plus(d)`"] {
        assert!(t.contains(want), "time.md lacks {want}");
    }
    let llms = std::fs::read_to_string(common::root().join("llms.txt")).unwrap();
    assert!(llms.contains("(spec/topics/time.md): `siq topic time`"), "llms.txt does not list the time sheet");
}

/// The core and the full reference point at the sheets that exist, and at no other.
#[test]
fn the_layers_point_at_each_other() {
    let names: Vec<String> = topics().into_iter().map(|s| s.0).collect();
    for file in ["core.md", "siqod.llms.md"] {
        let text = spec(file);
        assert!(text.contains("siq topic"), "{file} does not name `siq topic`");
        let mut rest = text.as_str();
        while let Some(at) = rest.find("siq topic ") {
            rest = &rest[at + 10..];
            let word: String = rest.chars().take_while(|c| c.is_ascii_lowercase()).collect();
            let known = names.contains(&word) || ["list", "full", "NAME"].contains(&word.as_str()) || word.is_empty();
            assert!(known, "{file}: `siq topic {word}` is not a sheet");
        }
    }
    // The device options that do not fit the reference are in the sheet.
    let targets = spec("topics/targets.md");
    for flag in ["--bundle-id", "--profile", "--sign"] {
        assert!(targets.contains(flag), "targets.md does not describe {flag}");
    }
}

/// Everything the 100 reference programs call that the full reference documents is in the core: the core is
/// enough for the tasks (the library names in them are the library's, so a name the core lacks would send a model
/// to a topic sheet for an everyday call).
#[test]
fn the_core_covers_the_reference_tasks() {
    let core = spec("core.md");
    let full = spec("siqod.llms.md");
    let words = |t: &str| -> std::collections::BTreeSet<String> {
        let mut set = std::collections::BTreeSet::new();
        let mut w = String::new();
        for c in t.chars().chain(std::iter::once(' ')) {
            if c.is_ascii_alphanumeric() || c == '_' {
                w.push(c);
            } else {
                if !w.is_empty() {
                    set.insert(std::mem::take(&mut w));
                }
            }
        }
        set
    };
    let core_words = words(&core);
    // The library part of the reference (its examples above it name functions of their own).
    let documented = words(&full[full.find("## Standard library").expect("the library section")..]);
    let dir = common::root().join("bench/gen/reference/siqod");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    assert!(files.len() >= 100, "{} references", files.len());
    let mut missing: Vec<String> = vec![];
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        // The names of methods (`.name`) and of calls (`name(`), without the text of strings.
        let mut code = String::new();
        let mut in_str = false;
        let mut prev = ' ';
        for c in src.chars() {
            if c == '"' && prev != '\\' {
                in_str = !in_str;
            }
            if !in_str {
                code.push(c);
            }
            prev = c;
        }
        let cs: Vec<char> = code.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            if cs[i].is_ascii_lowercase() || cs[i] == '_' {
                let start = i;
                while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '_') {
                    i += 1;
                }
                let name: String = cs[start..i].iter().collect();
                let after_dot = start > 0 && cs[start - 1] == '.';
                let called = i < cs.len() && cs[i] == '(';
                if (after_dot || called) && name.len() > 1 && documented.contains(&name) && !core_words.contains(&name) {
                    missing.push(format!("{name} ({})", f.file_name().unwrap().to_string_lossy()));
                }
            } else {
                i += 1;
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "the reference tasks use names the full reference documents but the core does not: {missing:?}");
}

/// `siq topic` prints the version/editions/spec-hash pin followed by the files, and the copy inside the compiler is current.
#[test]
fn siq_topic_prints_the_layers() {
    let dir = common::scratch("topic");
    let pin = common::pin_line();
    let pinned = |body: &str| format!("{pin}\n\n{body}");
    let core = spec("core.md");
    let o = common::siq_in(&dir, &["topic"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(o.stdout, pinned(&core), "`siq topic` is not pinned spec/core.md");
    assert_eq!(common::siq_in(&dir, &["ctx", "topic"]).stdout, pinned(&core));
    assert_eq!(common::siq_in(&dir, &["ctx", "topic", "ui"]).stdout, pinned(&spec("topics/ui.md")));
    assert_eq!(common::siq_in(&dir, &["ctx", "ui"]).stdout, pinned(&spec("topics/ui.md")));
    let full = common::siq_in(&dir, &["topic", "full"]);
    assert_eq!(full.stdout, pinned(&spec("siqod.llms.md")));
    let list = common::siq_in(&dir, &["topic", "list"]);
    assert_eq!(list.status, 0);
    assert_eq!(list.stdout.lines().next(), Some(pin.as_str()), "`siq topic list` lacks the pin header");
    for (name, text) in topics() {
        let o = common::siq_in(&dir, &["topic", &name]);
        assert_eq!(o.status, 0, "{name}: {}", o.stderr);
        assert_eq!(o.stdout, pinned(&text), "`siq topic {name}` is not pinned spec/topics/{name}.md; run `siq topicsrc spec selfhost/src/topicsrc.sq`");
        assert!(list.stdout.lines().any(|l| l.starts_with(&format!("{name}: "))), "`siq topic list` lacks {name}");
    }
    let bad = common::siq_in(&dir, &["topic", "nonsense"]);
    assert_eq!(bad.status, 1);
    assert!(bad.stderr.contains("no topic `nonsense`") && bad.stderr.contains("collections"), "{}", bad.stderr);
    // The source of the copy is what the generator writes now.
    let out = dir.join("topicsrc.sq");
    let g = common::siq_in(&common::root(), &["topicsrc", "spec", out.to_str().unwrap()]);
    assert_eq!(g.status, 0, "{}", g.stderr);
    let want = std::fs::read_to_string(&out).unwrap().replace("\r\n", "\n");
    let have = std::fs::read_to_string(common::root().join("selfhost/src/topicsrc.sq")).unwrap().replace("\r\n", "\n");
    assert!(want == have, "selfhost/src/topicsrc.sq is not spec/; run `siq topicsrc spec selfhost/src/topicsrc.sq`");
}

/// 9.123: the first lines of `llms.txt` hold the compiler version, edition list and spec hash; stale values fail this test.
#[test]
fn llms_txt_is_pinned_to_version_editions_and_spec_hash() {
    let pin = common::pin_line();
    let llms = std::fs::read_to_string(common::root().join("llms.txt")).unwrap().replace("\r\n", "\n");
    let head: Vec<&str> = llms.lines().take(5).collect();
    assert!(head.contains(&pin.as_str()), "the first lines of llms.txt do not hold `{pin}`:\n{}", head.join("\n"));
}

/// 9.123: changing one topic sheet changes the spec hash emitted by `siq topicsrc`.
#[test]
fn changing_a_topic_sheet_changes_the_spec_hash() {
    let dir = common::scratch("spec-hash-change");
    let spec_copy = dir.join("spec");
    let topics_copy = spec_copy.join("topics");
    std::fs::create_dir_all(&topics_copy).unwrap();
    std::fs::copy(common::root().join("spec/core.md"), spec_copy.join("core.md")).unwrap();
    std::fs::copy(common::root().join("spec/siqod.llms.md"), spec_copy.join("siqod.llms.md")).unwrap();
    for (name, _) in topics() {
        std::fs::copy(common::root().join(format!("spec/topics/{name}.md")), topics_copy.join(format!("{name}.md"))).unwrap();
    }
    let extract_hash = |path: &std::path::Path| -> String {
        let src = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let after = src.split("pub fn hash()->Str{\n\"").nth(1).expect("topicsrc.sq lacks pub fn hash()->Str");
        after.split('"').next().unwrap().to_string()
    };
    let out1 = dir.join("topicsrc1.sq");
    let g1 = common::siq_in(&dir, &["topicsrc", spec_copy.to_str().unwrap(), out1.to_str().unwrap()]);
    assert_eq!(g1.status, 0, "{}", g1.stderr);
    let h1 = extract_hash(&out1);
    assert_eq!(h1, common::spec_hash(), "topicsrc hash differs from canonical spec_hash");

    // Mutate one topic sheet and verify the hash changes.
    let err_sheet = topics_copy.join("errors.md");
    let mut text = std::fs::read_to_string(&err_sheet).unwrap();
    text.push_str("\n");
    std::fs::write(&err_sheet, text).unwrap();
    let out2 = dir.join("topicsrc2.sq");
    let g2 = common::siq_in(&dir, &["topicsrc", spec_copy.to_str().unwrap(), out2.to_str().unwrap()]);
    assert_eq!(g2.status, 0, "{}", g2.stderr);
    let h2 = extract_hash(&out2);
    assert_ne!(h1, h2, "changing one topic sheet did not change the spec hash: {h1}");
}

/// The httpserver sheet keeps its warning for a loop over `server.next`: giving up on any `Err` lets one client stop the server.
#[test]
fn the_server_sheet_warns_against_breaking_on_any_error() {
    let sheet = std::fs::read_to_string(common::root().join("spec/topics/httpserver.md")).unwrap();
    assert!(sheet.contains("`err(_) => break` ends the whole server at the first oversized upload"));
}

/// 9.123: `SKILL.md` at the repository root is generated by `siq skill` from the `start-task` prompt, never written by hand.
#[test]
fn skill_md_is_generated_from_start_task() {
    let dir = common::scratch("skill-gen");
    let pin = common::pin_line();
    let o = common::siq_in(&dir, &["skill"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.starts_with("---\nname: siqod\n"), "SKILL.md lacks YAML frontmatter:\n{}", &o.stdout[..o.stdout.len().min(200)]);
    assert!(o.stdout.contains(&pin), "SKILL.md lacks pin header `{pin}`");
    assert!(o.stdout.contains(&spec("core.md")), "SKILL.md lacks spec/core.md");
    assert!(o.stdout.contains("Write the program in Siqod."), "SKILL.md lacks start-task instructions");
    let on_disk = std::fs::read_to_string(common::root().join("SKILL.md")).expect("SKILL.md missing at repo root; run `siq skill SKILL.md`").replace("\r\n", "\n");
    assert_eq!(on_disk, o.stdout, "SKILL.md is stale; run `siq skill SKILL.md`");
}
