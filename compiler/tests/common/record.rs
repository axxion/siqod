//! Recorded outputs: what the compiler of record printed for a command, kept in `tests/expect/NAME.txt` as one
//! entry per label (`@@ label` and the text after it), so that a test compares against them instead of running
//! a second compiler. They were written by the Siqod compiler when it still agreed with the Rust one on every
//! command (R.2e1 in `docs/tasks.md`).
//!
//! An entry `@@ label @os` (`windows`, `linux`, `macos`) is used on that system instead of the plain one, for
//! the few outputs that differ by system. `SIQ_BLESS=1` writes the plain entries from the compiler under test
//! instead of comparing (keeping the entries of the other systems); `SIQ_BLESS=os` writes only the entries of
//! this system that differ from the plain ones. Review the difference before committing it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The name of this system in the labels.
pub fn os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// `SIQ_BLESS`: `Some(false)` writes the plain entries, `Some(true)` this system's.
pub fn blessing() -> Option<bool> {
    match std::env::var("SIQ_BLESS") {
        Ok(v) if v == "os" => Some(true),
        Ok(v) if !v.is_empty() => Some(false),
        _ => None,
    }
}

pub struct Recording {
    path: PathBuf,
    /// The plain entries, and the entries of each system, in the order of the file.
    plain: HashMap<String, String>,
    variants: Vec<(String, String, String)>,
    got: Vec<(String, String)>,
    seen: HashMap<String, usize>,
    failures: Vec<String>,
    /// Starts of the labels of commands this run leaves out on purpose (a program the machine cannot run).
    left_out: Vec<String>,
}

fn parse(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for line in text.split_inclusive('\n') {
        if let Some(label) = line.strip_prefix("@@ ") {
            out.push((label.trim_end_matches('\n').to_string(), String::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push_str(line.strip_prefix('\\').unwrap_or(line));
        }
    }
    out
}

fn entry(label: &str, text: &str) -> String {
    let mut out = format!("@@ {label}\n");
    for line in text.split_inclusive('\n') {
        if line.starts_with("@@") || line.starts_with('\\') {
            out.push('\\');
        }
        out.push_str(line);
    }
    out
}

/// The text as it is kept: `\n` line breaks, one at the end.
fn kept(text: &str) -> String {
    let mut t = text.replace("\r\n", "\n");
    if !t.is_empty() && !t.ends_with('\n') {
        t.push('\n');
    }
    t
}

/// The first line where two texts differ, with both versions of it.
pub fn first_difference(want: &str, got: &str) -> String {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
    format!("line {}\n  want: {}\n  got:  {}", at + 1, w.get(at).unwrap_or(&"(end)"), g.get(at).unwrap_or(&"(end)"))
}

impl Recording {
    /// The recording `tests/expect/NAME.txt`.
    pub fn open(name: &str) -> Recording {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/expect").join(format!("{name}.txt"));
        let text = std::fs::read_to_string(&path).map(|t| t.replace("\r\n", "\n")).unwrap_or_default();
        let mut plain = HashMap::new();
        let mut variants = vec![];
        for (label, body) in parse(&text) {
            match label.rsplit_once(" @") {
                Some((l, sys)) if ["windows", "linux", "macos"].contains(&sys) => variants.push((l.to_string(), sys.to_string(), body)),
                _ => {
                    plain.insert(label, body);
                }
            }
        }
        Recording { path, plain, variants, got: vec![], seen: HashMap::new(), failures: vec![], left_out: vec![] }
    }

    /// What this system should print for `label`.
    fn want(&self, label: &str) -> Option<&String> {
        self.variants.iter().find(|(l, s, _)| l == label && s == os()).map(|v| &v.2).or_else(|| self.plain.get(label))
    }

    /// Compare `text` with the entry `label` (a label given again gets ` (2)`, ` (3)`, ... after it).
    pub fn check(&mut self, label: &str, text: &str) {
        let n = self.seen.entry(label.to_string()).or_insert(0);
        *n += 1;
        let label = if *n == 1 { label.to_string() } else { format!("{label} ({n})") };
        let text = kept(text);
        match self.want(&label) {
            Some(w) if *w == text => {}
            Some(w) => {
                let d = first_difference(w, &text);
                self.failures.push(format!("{label}: {d}"));
            }
            None => self.failures.push(format!("{label}: not recorded")),
        }
        self.got.push((label, text));
    }

    /// How many outputs were compared.
    pub fn len(&self) -> usize {
        self.got.len()
    }

    /// A command this run leaves out on purpose (a program the machine cannot run, said in the run): the entries whose label starts with
    /// `label_start` are not reported as recorded but not asked for. Blessing is refused after it (the entry would be lost).
    pub fn leave_out(&mut self, label_start: &str) {
        self.left_out.push(label_start.to_string());
    }

    /// Write the file when blessing, else fail with every difference (and the entries never asked for).
    pub fn finish(self) {
        if let Some(own) = blessing() {
            assert!(self.left_out.is_empty(), "this system leaves programs out of {}: bless on one that runs them", self.path.display());
            let mut out = String::new();
            for (label, text) in &self.got {
                let base = match (own, self.plain.get(label)) {
                    (true, Some(p)) => p.clone(),
                    _ => text.clone(),
                };
                out.push_str(&entry(label, &base));
                for (l, sys, t) in &self.variants {
                    if l == label && sys != os() {
                        out.push_str(&entry(&format!("{l} @{sys}"), t));
                    }
                }
                if own && *text != base {
                    out.push_str(&entry(&format!("{label} @{}", os()), text));
                }
            }
            std::fs::create_dir_all(self.path.parent().unwrap()).unwrap();
            std::fs::write(&self.path, out).unwrap();
            return;
        }
        let mut failures = self.failures;
        let asked: HashSet<&str> = self.got.iter().map(|(l, _)| l.as_str()).collect();
        let mut unasked: Vec<&String> = self.plain.keys().filter(|l| !asked.contains(l.as_str()) && !self.left_out.iter().any(|s| l.starts_with(s.as_str()))).collect();
        unasked.sort();
        for l in unasked {
            failures.push(format!("{l}: recorded but not asked for"));
        }
        assert!(failures.is_empty(), "{} of {} outputs differ from {} (SIQ_BLESS=1 records the new ones):\n{}", failures.len(), self.got.len(), self.path.display(), failures.join("\n"));
    }
}

/// `text` with every spelling of the directories `dirs` (as given, canonical, with `/` for `\`) written as the
/// names after them (`$DIR`), longest first.
pub fn without_dirs(text: &str, dirs: &[(&Path, &str)]) -> String {
    let mut forms: Vec<(String, &str)> = vec![];
    for (d, name) in dirs {
        let mut spellings = vec![d.to_string_lossy().to_string()];
        if let Ok(c) = std::fs::canonicalize(d) {
            let c = c.to_string_lossy().to_string();
            spellings.push(c.trim_start_matches(r"\\?\").to_string());
            spellings.push(c);
        }
        for s in spellings.clone() {
            spellings.push(s.replace('\\', "/"));
        }
        for s in spellings {
            forms.push((s, name));
        }
    }
    forms.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let mut out = text.to_string();
    for (form, name) in forms {
        if !form.is_empty() {
            out = out.replace(&form, name);
        }
    }
    out
}
