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
    for file in ["src/theme.sq", "src/core.sq", "src/widgets.sq", "src/lint.sq", "src/robust.sq", "src/canvas.sq", "src/area.sq", "src/agent.sq"] {
        let o = common::siq_in(&dir, &["test", file, "--jobs", "4"]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{file}: {}", o.stdout);
        assert!(o.stdout.contains(" passed, 0 failed"), "{file}: {}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_gallery_is_the_same_natively() {
    let dir = package("ui-native");
    let exe = dir.join(if cfg!(windows) { "gallery_app.exe" } else { "gallery_app" });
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

/// The interface font inside the library (`ui_font.sq`, Base64) is the two font files next to their licence (`compiler/fonts`), and weighs what the budget says.
#[test]
fn the_interface_font_is_the_font_files() {
    let text = std::fs::read_to_string(common::root().join("compiler/std/ui_font.sq")).unwrap();
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (k, file) in ["Inter-Regular-subset.ttf", "Inter-SemiBold-subset.ttf", "NotoSansHebrew-Regular-subset.ttf"].into_iter().enumerate() {
        let ttf = std::fs::read(common::root().join("compiler/fonts").join(file)).unwrap();
        let quoted = text.split('"').nth(1 + 2 * k).unwrap();
        let mut want = String::new();
        for chunk in ttf.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
            for i in 0..4 {
                want.push(if i <= chunk.len() { alphabet[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
            }
        }
        assert!(quoted == want, "compiler/std/ui_font.sq is not compiler/fonts/{file}; run `python -I compiler/fonts/subset_ui.py Inter-Variable.ttf NotoSansHebrew-Variable.ttf`");
        assert!(ttf.len() < 80_000, "{file}: {}", ttf.len());
    }
    for licence in ["Inter-OFL.txt", "NotoSansHebrew-OFL.txt"] {
        assert!(std::fs::read_to_string(common::root().join("compiler/fonts").join(licence)).unwrap().contains("SIL OPEN FONT LICENSE Version 1.1"));
    }
}

/// The interface font is linked into the programs that use `std.ui` and into no other: a program that prints and one that draws with `gfx.Font.default()` do not carry it,
/// and one that opens a `Ui` does (the data is a function of its module, which a program that does not call it does not link).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn only_a_program_that_uses_the_ui_carries_the_interface_font() {
    let text = std::fs::read_to_string(common::root().join("compiler/std/ui_font.sq")).unwrap();
    let probe = text.split('"').nth(1).unwrap()[3000..3060].to_string();
    let dir = common::scratch("ui-font-size");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"font_size\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"ui\"]\n").unwrap();
    let progs = [
        ("plain", "use std.io\npub fn main() !io {\n    io.print(\"hi\")\n}\n", false),
        ("noto", "use std.gfx\nuse std.io\npub fn main() !io {\n    io.print(\"{gfx.Font.default().measure(\"hi\", 16.0)}\")\n}\n", false),
        ("ui", "use std.ui\nuse std.ui_widgets\nuse std.io\npub fn main() !io !ui {\n    let u = ui.Ui.new(100, 100)\n    u.begin()\n    u.label(\"hi\")\n    u.finish()\n    io.print(u.dump())\n}\n", true),
    ];
    for (name, src, carries) in progs {
        std::fs::write(dir.join(format!("src/{name}.sq")), src).unwrap();
        let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
        let o = common::siq_in(&dir, &["build", &format!("src/{name}.sq"), "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{name}: {}", o.stderr);
        let bytes = std::fs::read(&exe).unwrap();
        let has = bytes.windows(probe.len()).any(|w| w == probe.as_bytes());
        assert_eq!(has, carries, "{name}: the interface font is {} the program", if has { "in" } else { "not in" });
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that opens a `ui.Ui.lean` carries the Regular face and neither SemiBold nor the Hebrew face (9.750: the image of a program for a kernel of its own is 90 KB smaller), one that opens
/// a `ui.Ui.new` carries all three.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_lean_ui_carries_one_face() {
    let text = std::fs::read_to_string(common::root().join("compiler/std/ui_font.sq")).unwrap();
    let mut parts = text.split('"');
    let regular = parts.nth(1).unwrap()[3000..3060].to_string();
    let semibold = parts.nth(1).unwrap()[3000..3060].to_string();
    let hebrew = parts.nth(1).unwrap()[1000..1060].to_string();
    let deflated = parts.nth(1).unwrap()[3000..3060].to_string();
    let dir = common::scratch("ui-lean-size");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"lean_size\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"ui\"]\n").unwrap();
    let progs = [("lean", "lean", false), ("full", "new", true)];
    for (name, ctor, all) in progs {
        let src = format!("use std.ui\nuse std.ui_widgets\nuse std.io\npub fn main() !io !ui {{\n    let u = ui.Ui.{ctor}(100, 100)\n    u.begin()\n    u.title(\"hi\")\n    u.finish()\n    io.print(u.dump())\n}}\n");
        std::fs::write(dir.join(format!("src/{name}.sq")), src).unwrap();
        let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
        let o = common::siq_in(&dir, &["build", &format!("src/{name}.sq"), "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{name}: {}", o.stderr);
        let bytes = std::fs::read(&exe).unwrap();
        let has = |p: &str| bytes.windows(p.len()).any(|w| w == p.as_bytes());
        assert_eq!(has(&deflated), !all, "{name}: the Regular face as deflated text");
        assert_eq!(has(&regular), all, "{name}: Regular face as the full text");
        assert_eq!(has(&semibold), all, "{name}: SemiBold");
        assert_eq!(has(&hebrew), all, "{name}: Hebrew");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lint (`std.ui_lint`, 5.6f10) finds no error on any scene of the gallery in any theme, and `siq ui check` runs it the way a model does: it builds the program, runs it
/// with `lint`, prints one line a finding and exits 0 when there is no error (the scenes show every state and so carry warnings: two primary buttons, six type sizes).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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
    let o = common::siq_in(&dir, &["run", "src/gallery.sq", "--", "check", "1x", "light", "buttons", "fields", "menu", "canvas", "area"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let want: Vec<String> = expected().into_iter().filter(|l| l.contains("_light_1x") && (l.starts_with("buttons") || l.starts_with("fields") || l.starts_with("menu") || l.starts_with("canvas") || l.starts_with("area"))).collect();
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
        "use std.ui\nuse std.ui_widgets\nuse std.ui_paint\npub fn main() -> Int !ui {\n    let u = ui.Ui.new(320, 200)\n    var n = 0\n    u.begin()\n    with u.col() {\n        u.title(\"Hi\")\n        if u.button(\"Go\") {\n            n += 1\n        }\n        let _e = u.canvas(\"C\", \"a canvas\", |mut _cv, _v| {})\n        var t = \"a\\nb\"\n        if u.area(\"Body\", mut t) {\n            n += 1\n        }\n    }\n    u.finish()\n    u.render(1).width + n\n}\n",
    )
    .unwrap();
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "x86_64-none"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Regular face a `ui.Ui.lean` program carries (deflated text, a small inflater of `std.ui_font`: the image of a program for a kernel of its own is about 40 KB smaller than with the Base64 of the
/// whole face) is the face of `ui.Ui.new`: every letter of the subset has the same advance and the same picture (9.785).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_deflated_lean_face_is_the_regular_face() {
    let dir = common::scratch("ui-lean-face");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"lean_face\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n").unwrap();
    let src = "use std.ui_font\nuse std.gfx\nuse std.io\npub fn main() !io {\n    let a = ui_font.regular()\n    let b = ui_font.regular_lean()\n    var bad = 0\n    var n = 0\n    var img_a = gfx.Image.new(40, 24)\n    var img_b = gfx.Image.new(40, 24)\n    for code in 32..1280 {\n        let s = \"{Char.from_code(code)}\"\n        n += 1\n        if a.measure(s, 16.0) != b.measure(s, 16.0) {\n            bad += 1\n        }\n        var ca = gfx.Canvas.on(img_a)\n        let _x = ca.text(a, 18.0, 4.0, 18.0, s, gfx.Color.rgb(0, 0, 0))\n        var cb = gfx.Canvas.on(img_b)\n        let _y = cb.text(b, 18.0, 4.0, 18.0, s, gfx.Color.rgb(0, 0, 0))\n        img_a = ca.image()\n        img_b = cb.image()\n        if img_a.px != img_b.px {\n            bad += 1\n        }\n    }\n    io.print(\"letters {n} different {bad}\")\n}\n";
    std::fs::write(dir.join("src/main.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stdout.trim()), (0, "letters 1248 different 0"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
