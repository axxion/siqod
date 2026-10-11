//! The compiler written in Siqod (`selfhost/`) against the compiler written in Rust: on every
//! source file of the repository, and on mutated copies of them (broken programs), the Siqod
//! lexer must print exactly what the Rust lexer does.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

use std::path::{Path, PathBuf};

use siqod::driver;
use siqod::lower::Options;
use siqod::source::SourceFile;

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

/// Build the Siqod lexer into an executable and return its path.
fn build(name: &str, entry: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join(entry)).unwrap();
    let file = SourceFile::new(entry, src);
    let mut diags = vec![];
    let (prog, mut cx) = driver::build(&file, &mut diags, Options::default()).unwrap_or_else(|| panic!("{}", siqod::diag::render_human(&diags, &file)));
    let opts = siqod::runtime::RuntimeOptions { check_leaks: false };
    #[cfg(windows)]
    let bytes = siqod::pe::build_exe(&prog, &mut cx, opts).unwrap();
    #[cfg(target_os = "linux")]
    let bytes = siqod::elf::build_elf(&prog, &mut cx, opts).unwrap();
    let exe = std::env::temp_dir().join(format!("siqod-{name}-{}.exe", std::process::id()));
    std::fs::write(&exe, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    exe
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

fn run(exe: &Path, input: &Path) -> String {
    let out = std::process::Command::new(exe).arg(input).output().unwrap();
    String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").trim_end().to_string()
}

#[test]
fn the_lexer_in_siqod_matches_the_lexer_in_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let exe = build("lexer", "selfhost/lexer.sq");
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
        assert_eq!(run(&exe, &plain), siqod::lexer::dump(&text).trim_end(), "{}", path.display());
        // Every fifth file is also checked in a few broken forms.
        if n % 5 == 0 {
            for round in 0..4 {
                let broken = mutate(&text, &mut rng);
                let file = scratch.join("broken.sq");
                std::fs::write(&file, &broken).unwrap();
                assert_eq!(run(&exe, &file), siqod::lexer::dump(&broken).trim_end(), "{} (mutant {round}):\n{broken}", path.display());
                checked += 1;
            }
        }
    }
    assert!(checked > 50);
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::remove_file(&exe);
}
