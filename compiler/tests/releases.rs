//! 9.520: a release of a protected value is counted and is never a machine fix. `selfhost/src/releases.sq` holds the one table of the library functions that
//! hand a protected value out (`Secret.reveal` of `std.secret`, and the unescaped tag `[[raw x]]` of a template literal); `siq check --json` prints how many
//! release sites a package has, in each file and where, under `"releases"`; and no fix of any diagnostic writes a name of the table. The tests: the count
//! on a package (method calls, a tag in a literal, a module of the package, a library module that is not counted), the
//! count of a clean program (the object is there with 0), the static scan of the checker's own source for a fix text that holds a name of the table (and a
//! mutant that adds one is caught), and the check of every program of the diagnostic corpus and of the refusals of `Secret`: no `with` text names the table.

mod common;

use std::path::Path;

fn root() -> std::path::PathBuf {
    common::root()
}

/// The method names of the table of `releases.sq` (`method:"reveal"`).
fn table_names() -> Vec<String> {
    let text = std::fs::read_to_string(root().join("selfhost/src/releases.sq")).unwrap();
    let mut out = vec![];
    let mut rest = text.as_str();
    while let Some(i) = rest.find("method:\"") {
        rest = &rest[i + 8..];
        out.push(rest[..rest.find('"').unwrap()].to_string());
    }
    assert!(!out.is_empty(), "the table of releases.sq has no row");
    out
}

/// The `"releases"` object of a `--json` answer, as (count, [(file, count)], [(line, what)]).
fn releases_of(json: &str) -> (usize, Vec<(String, usize)>, Vec<(usize, String)>) {
    let at = json.find("\"releases\":{").unwrap_or_else(|| panic!("no `releases` in {json}"));
    let obj = &json[at + 11..];
    let num = |s: &str, key: &str| -> usize {
        let i = s.find(key).unwrap() + key.len();
        s[i..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap()
    };
    let count = num(obj, "\"count\":");
    if count == 0 {
        return (0, vec![], vec![]);
    }
    let fstart = obj.find("\"files\":[").unwrap() + 9;
    let fend = obj.find("],\"sites\":[").unwrap();
    let mut files = vec![];
    for f in obj[fstart..fend].split("},{").filter(|s| !s.is_empty()) {
        let name_at = f.find("\"file\":\"").unwrap() + 8;
        let name = f[name_at..name_at + f[name_at..].find('"').unwrap()].to_string();
        files.push((name, num(f, "\"count\":")));
    }
    let sites_text = &obj[fend + 11..];
    let mut sites = vec![];
    for s in sites_text.split("},{").take_while(|s| s.contains("\"line\":")) {
        let what_at = s.find("\"what\":\"").unwrap() + 8;
        sites.push((num(s, "\"line\":"), s[what_at..what_at + s[what_at..].find('"').unwrap()].to_string()));
    }
    (count, files, sites)
}

const MAIN: &str = "use std.secret\nuse pkg.other\nfn main() {\n  let a = secret.Secret.new(\"x\")\n  print(a.reveal().byte_len())\n  print(a.reveal().byte_len() + 1)\n  print(a.equal_text(a))\n  print(other.two())\n}\n";
const OTHER: &str = "use std.secret\npub fn two() -> Int {\n  let k = secret.Secret.new(\"yy\")\n  let t = \"<p>[[raw body]]</p>\"\n  k.reveal().byte_len() + t.byte_len()\n}\n";

fn package(tag: &str) -> std::path::PathBuf {
    let dir = common::scratch(tag);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"rel\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), MAIN).unwrap();
    std::fs::write(dir.join("src/other.sq"), OTHER).unwrap();
    dir
}

#[test]
fn the_check_counts_the_release_sites_of_a_package() {
    let dir = package("rel-count");
    let o = common::siq_in(&dir, &["check", "--json"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let (count, files, sites) = releases_of(&o.stdout);
    // main.sq: two `a.reveal()`; other.sq: `k.reveal()` and the tag `[[raw ` in a literal. `equal_text` is no release.
    assert_eq!(count, 4, "{}", o.stdout);
    let mut by: Vec<(String, usize)> = files.iter().map(|(f, n)| (f.replace('\\', "/").rsplit('/').next().unwrap().to_string(), *n)).collect();
    by.sort();
    assert_eq!(by, vec![("main.sq".to_string(), 2), ("other.sq".to_string(), 2)], "{}", o.stdout);
    let what: Vec<&str> = sites.iter().map(|s| s.1.as_str()).collect();
    assert_eq!(what.iter().filter(|w| **w == "secret.Secret.reveal").count(), 3, "{what:?}");
    assert_eq!(what.iter().filter(|w| **w == "template.raw").count(), 1, "{what:?}");
}

#[test]
fn a_program_without_a_release_reports_zero() {
    let dir = common::scratch("rel-zero");
    std::fs::write(dir.join("p.sq"), "fn main() {\n  print(\"hi\")\n}\n").unwrap();
    let o = common::siq_in(&dir, &["check", "--json", "p.sq"]);
    let (count, files, sites) = releases_of(&o.stdout);
    assert_eq!((count, files.len(), sites.len()), (0, 0, 0), "{}", o.stdout);
}

#[test]
fn the_count_of_a_program_that_uses_the_library_only_through_equal_is_zero() {
    let dir = common::scratch("rel-equal");
    std::fs::write(dir.join("p.sq"), "use std.secret\nfn main() {\n  let a = secret.Secret.new(\"x\")\n  print(a.equal_text(secret.Secret.new(\"x\")))\n  print(secret.releases())\n}\n").unwrap();
    let o = common::siq_in(&dir, &["check", "--json", "p.sq"]);
    assert_eq!(releases_of(&o.stdout).0, 0, "{}", o.stdout);
}

/// The lines of `source` that write a fix (a call that builds a `Fix`) and name one of `names`.
fn fix_lines_with(source: &str, names: &[String]) -> Vec<String> {
    source
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with("//") && (l.contains(".fix(") || l.contains("guess_fix(") || l.contains("fixed(") || l.contains("Fix{") || l.contains("Fix {") || l.contains("fixes.push"))
        })
        .filter(|l| names.iter().any(|n| l.contains(&format!("{n}(")) || l.contains(&format!(".{n}"))))
        .map(|l| l.to_string())
        .collect()
}

#[test]
fn no_fix_of_the_checker_writes_a_name_of_the_table() {
    let names = table_names();
    let mut seen = 0;
    for e in std::fs::read_dir(root().join("selfhost/src")).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !name.ends_with(".sq") || name == "stdsrc.sq" || name == "topicsrc.sq" {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap();
        seen += text.lines().filter(|l| l.contains(".fix(") || l.contains("guess_fix(")).count();
        let hit = fix_lines_with(&text, &names);
        assert!(hit.is_empty(), "{name} writes a release in a fix: {hit:?}");
    }
    assert!(seen > 100, "the scan saw only {seen} fix producers");
}

#[test]
fn a_fix_that_writes_a_release_is_caught() {
    let names = table_names();
    let clean = "d.fix(lo,hi,\"x\")\n";
    assert!(fix_lines_with(clean, &names).is_empty());
    for bad in ["d.fix(lo,hi,\"{x}.reveal()\")\n", "d.guess_fix(lo,hi,\"s.reveal()\")\n", "let f=Fix{lo:lo,hi:hi,text:\"k.reveal()\"}\n", "self.fixes.push(Fix{lo:0,hi:0,text:\"secret.Secret.reveal(k)\"})\n"] {
        assert_eq!(fix_lines_with(bad, &names).len(), 1, "the mutant `{bad}` is not caught");
    }
}

fn corpus_files(dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            corpus_files(&p, out);
        } else if p.extension().map(|x| x == "sq").unwrap_or(false) {
            out.push(p.to_string_lossy().to_string());
        }
    }
}

/// Every `"with":"..."` text of a `--json` answer.
fn with_texts(json: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = json;
    while let Some(i) = rest.find("\"with\":\"") {
        rest = &rest[i + 8..];
        let mut end = 0;
        let b = rest.as_bytes();
        while end < b.len() && !(b[end] == b'"' && (end == 0 || b[end - 1] != b'\\')) {
            end += 1;
        }
        out.push(rest[..end].to_string());
    }
    out
}

#[test]
fn no_fix_text_of_the_diagnostic_corpus_names_the_table() {
    let names = table_names();
    let mut files = vec![];
    corpus_files(&root().join("compiler/tests/diag"), &mut files);
    corpus_files(&root().join("compiler/tests/secret/refuse"), &mut files);
    assert!(files.len() > 200, "{} files", files.len());
    let dir = common::scratch("rel-corpus");
    let mut fixes = 0;
    for chunk in files.chunks(40) {
        let mut args: Vec<&str> = vec!["check", "--json"];
        args.extend(chunk.iter().map(|s| s.as_str()));
        let o = common::siq_in(&dir, &args);
        for w in with_texts(&o.stdout) {
            fixes += 1;
            for n in &names {
                assert!(!w.contains(&format!("{n}(")) && !w.contains(&format!(".{n}")), "a fix writes `{n}`: {w}");
            }
        }
    }
    assert!(fixes > 50, "only {fixes} fixes seen: the corpus scan checks nothing");
}
