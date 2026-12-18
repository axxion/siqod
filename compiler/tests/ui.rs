//! `std.ui` (5.6f), the user interface toolkit: its unit tests (core, widgets, theme contrast) run on the interpreter, its gallery (every widget in
//! every state, in light, dark and high contrast, at 1x and 2x) is drawn natively and on the interpreter and must be the bytes of the golden PNGs
//! in `tests/ui/gallery` (checksums in `expected.txt`), and the core builds for a target with no operating system. `siq run src/gallery.sq` in the
//! package rewrites the PNGs: an update is a decision to be reviewed as images.

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/ui"), &dir);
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

fn expected() -> Vec<String> {
    let text = std::fs::read_to_string(common::root().join("compiler/tests/ui/expected.txt")).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

#[test]
fn the_unit_tests_hold() {
    let dir = package("ui-unit");
    for file in ["src/theme.sq", "src/core.sq", "src/widgets.sq", "src/lint.sq"] {
        let o = common::siq_in(&dir, &["test", file, "--jobs", "4"]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{file}: {}", o.stdout);
        assert!(o.stdout.contains(" passed, 0 failed"), "{file}: {}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_gallery_is_the_same_natively() {
    let dir = package("ui-native");
    let exe = dir.join(if cfg!(windows) { "gallery.exe" } else { "gallery" });
    let o = common::siq_in(&dir, &["build", "src/gallery.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = std::process::Command::new(&exe).args(["check", "files"]).current_dir(&dir).output().unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    let out = common::text(&ran.stdout);
    let (golden, pics): (Vec<&str>, Vec<&str>) = out.lines().partition(|l| l.contains(" golden "));
    assert_eq!(pics, expected().iter().map(String::as_str).collect::<Vec<_>>(), "the pictures differ from the reference");
    assert!(golden.iter().all(|l| l.ends_with("golden ok")), "{golden:?}");
    assert_eq!(golden.len(), pics.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lint (`std.ui_lint`, 5.6f10) finds no error on any scene of the gallery in any theme, and `siq ui check` runs it the way a model does: it builds the program, runs it
/// with `lint`, prints one line a finding and exits 0 when there is no error (the scenes show every state and so carry warnings: two primary buttons, six type sizes).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_gallery_passes_the_lint() {
    let dir = package("ui-lint");
    let o = common::siq_in(&dir, &["ui", "check", "src/gallery.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let out = o.stdout.clone();
    assert!(!out.lines().any(|l| l.contains(" error ")), "{out}");
    assert!(out.lines().any(|l| l.contains(" U0424 warning ")), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The interpreter draws the same bytes (one theme at 1x: it is slow).
#[test]
fn the_gallery_is_the_same_on_the_interpreter() {
    let dir = package("ui-interp");
    let o = common::siq_in(&dir, &["run", "src/gallery.sq", "--", "check", "1x", "light", "buttons", "fields", "menu"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let want: Vec<String> = expected().into_iter().filter(|l| l.contains("_light_1x") && (l.starts_with("buttons") || l.starts_with("fields") || l.starts_with("menu"))).collect();
    assert_eq!(o.stdout.lines().map(String::from).collect::<Vec<_>>(), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The core, the widgets and the painter use no operating system service: they build for `x86_64-none`.
#[test]
fn the_toolkit_builds_without_an_operating_system() {
    let dir = common::scratch("ui-none");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"ui_none\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"ui\"]\n").unwrap();
    std::fs::write(
        dir.join("src/main.sq"),
        "use std.ui\nuse std.ui_widgets\nuse std.ui_paint\npub fn main() -> Int !ui {\n    let u = ui.Ui.new(320, 200)\n    var n = 0\n    u.begin()\n    with u.col() {\n        u.title(\"Hi\")\n        if u.button(\"Go\") {\n            n += 1\n        }\n    }\n    u.finish()\n    u.render(1).width + n\n}\n",
    )
    .unwrap();
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "x86_64-none"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
