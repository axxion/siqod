//! `GSUB` and `GPOS` in `std.ot` and `std.shape_ar.shape_font` (9.815 steps 3 and 4): the package `tests/shape_gsub` has the test blocks (`src/gsub_cases.sq`: fonts made byte by byte by `src/gsubgen.sq`, every lookup type and
//! format, the flags, the nested lookups; `src/shape_cases.sq`: the stages, the forms, the fallback to the Presentation Forms, the composites, the joiners, and a seeded fuzz of 2,000 changed fonts;
//! `src/gpos_cases.sq`: the positions on ten fonts made by a font library (`gpos_fonts.txt`) against the numbers of the reference shaper (`gpos_cases.txt`, `tools/gen_gpos_cases.py`), and a fuzz of those fonts;
//! `src/font_cases.sq`: two real faces and the golden files of the reference shaper, when `SIQ_ARABIC_FONTS`, `SIQ_ARABIC_GOLDEN`, `SIQ_ARABIC_GOLDEN2` and `SIQ_ARABIC_GOLDEN3` name them, else skipped). The font-free test T0 of the joining
//! forms and the order of marks is `tests/shape_ar/src/t0.sq` (run by `shape_ar.rs`). The tests that read faces run natively, where a fuzz of 2,000 copies of a 400 KB font takes a second.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/shape_gsub"), &dir);
    std::fs::copy(common::root().join("compiler/tests/shape_ar/t0.txt"), dir.join("t0.txt")).unwrap();
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

#[test]
fn the_lookups_pass_on_the_interpreter() {
    let dir = package("shape-gsub-cases");
    let o = common::siq_in(&dir, &["test", "src/gsub_cases.sq", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    // the positions of the made fonts, record by record, on the interpreter too (its fuzz is left to the native run)
    let o = common::siq_in(&dir, &["test", "src/gpos_cases.sq", "--filter", "every record", "--show-output"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed") && o.stdout.contains("records equal in all six numbers"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lookups_the_shaper_and_the_fuzz_pass_natively() {
    let dir = package("shape-gsub-native");
    for file in ["src/gsub_cases.sq", "src/shape_cases.sq", "src/gpos_cases.sq"] {
        let o = common::siq_in(&dir, &["test", "--native", file, "--jobs", "4"]);
        assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
        assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shaper on the small fonts on the interpreter too (the fuzz is left to the native run: 2,000 fonts take minutes there).
#[test]
fn the_shaper_passes_on_the_interpreter() {
    let dir = package("shape-gsub-shaper");
    let o = common::siq_in(&dir, &["test", "src/shape_cases.sq", "--filter", "without the form", "--filter", "composites", "--filter", "joiners", "--filter", "a font with init", "--filter", "the stages", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two real faces and the golden files of the reference shaper: skipped (the test blocks say so) when `SIQ_ARABIC_FONTS`, `SIQ_ARABIC_GOLDEN`, `SIQ_ARABIC_GOLDEN2` and `SIQ_ARABIC_GOLDEN3` are not set. With them: every sample has the
/// glyph ids, the clusters, the advances and the offsets of the reference (the files made with `tools/golden_to_tsv.py --pos` and `tools/gen_golden_random.py`), and a fuzz of 4,000 changed copies of the layout tables never traps.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn two_real_faces_and_the_golden_file() {
    let dir = package("shape-gsub-fonts");
    let o = common::siq_in(&dir, &["test", "--native", "src/font_cases.sq", "--show-output"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let ran = std::env::var_os("SIQ_ARABIC_FONTS").is_some();
    eprintln!("{}", o.stdout.lines().filter(|l| l.contains("golden:") || l.contains("fuzz:") || l.contains("sequences") || l.contains("skipped") || l.contains("positions:") || l.contains("random strings:")).collect::<Vec<_>>().join("\n"));
    if ran && std::env::var_os("SIQ_ARABIC_GOLDEN").is_some() {
        assert!(o.stdout.contains("golden: "), "{}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import unicodedata"]).output().is_ok_and(|o| o.status.success()))
}

/// The table of Presentation Forms in `std/shape_ar.sq` is what `gen_arabic_fb.py` prints (skipped without Python); with `SIQ_UCD` the script also compares it with UnicodeData.txt.
#[test]
fn the_presentation_forms_are_what_the_generator_prints() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    let o = common::output_within(Command::new(py).arg("-I").arg(common::root().join("compiler/tests/unicode/tools/gen_arabic_fb.py"))).unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let table = String::from_utf8_lossy(&o.stdout).trim().to_string();
    let src = std::fs::read_to_string(common::root().join("compiler/std/shape_ar.sq")).unwrap();
    assert_eq!(table.len(), 76 * 20);
    assert!(src.contains(&format!("\"{table}\"")), "fb_table in compiler/std/shape_ar.sq is not what compiler/tests/unicode/tools/gen_arabic_fb.py prints");
}

/// `t0.txt` is what `gen_t0.py` writes from the Unicode Character Database 16.0.0 (skipped without `SIQ_UCD` or Python).
#[test]
fn t0_is_what_the_generator_writes() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    if std::env::var_os("SIQ_UCD").is_none() {
        eprintln!("skipped: SIQ_UCD is not set");
        return;
    }
    let o = common::output_within(Command::new(py).arg("-I").arg(common::root().join("compiler/tests/shape_ar/tools/gen_t0.py")).arg("--check")).unwrap();
    if o.status.code() == Some(77) {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return;
    }
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let have = std::fs::read_to_string(common::root().join("compiler/tests/shape_ar/t0.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), have, "t0.txt is not what gen_t0.py writes");
}
