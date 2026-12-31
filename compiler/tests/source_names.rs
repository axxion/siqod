//! A source file is named `.sq`. A system that ignores case compiles `x.SQ` for `use pkg.x` while the lists of sources (the lock, the API
//! record, `fmt`, `test --changed`, the archive) take `.sq`, so every command that would leave a compiled file out refuses the name, the
//! same on every system.
mod common;

use std::path::Path;

fn write(root: &Path, at: &str, text: &str) {
    let path = root.join(at);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn manifest(name: &str, more: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"MIT\"\n{more}")
}

fn refused(dir: &Path, args: &[&str]) {
    let o = common::siq_in(dir, args);
    assert!(o.status != 0 && o.stderr.contains("refused (source name)"), "{args:?}: {} {}{}", o.status, o.stdout, o.stderr);
}

#[test]
fn a_source_extension_in_another_case_is_refused_by_every_command() {
    for name in ["extra.SQ", "extra.Sq", "deep/extra.sQ"] {
        let dir = common::scratch("source-ext");
        write(&dir, "siq.toml", &manifest("demo", ""));
        write(&dir, "src/main.sq", "fn main(){\n}\ntest \"t\"{\n}\n");
        // (`audit` reads the lock before the sources)
        let o = common::siq_in(&dir, &["lock"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        write(&dir, &format!("src/{name}"), "pub fn val()->Int{\n1\n}\n");
        for args in [&["check"][..], &["build"], &["test"], &["test", "--changed"], &["fmt"], &["fix"], &["lock", "--release"], &["audit"]] {
            refused(&dir, args);
        }
    }
}

#[test]
fn a_dependency_with_such_a_file_is_refused() {
    let dir = common::scratch("source-dep");
    write(&dir, "app/siq.toml", &manifest("app", "[deps]\ndep = { path = \"../dep\" }\n"));
    write(&dir, "app/src/main.sq", "use dep.lib\nfn main(){\nprint(lib.one())\n}\n");
    write(&dir, "dep/siq.toml", &manifest("dep", ""));
    write(&dir, "dep/src/lib.sq", "pub fn one()->Int{\n1\n}\n");
    write(&dir, "dep/src/extra.SQ", "pub fn two()->Int{\n2\n}\n");
    for args in [&["check"][..], &["check", "--locked"], &["lock"], &["build"]] {
        refused(&dir.join("app"), args);
    }
}

/// The run that was green before the name changed is not reported as unchanged.
#[test]
fn a_renamed_source_is_not_unchanged() {
    let dir = common::scratch("source-renamed");
    write(&dir, "siq.toml", &manifest("demo", ""));
    write(&dir, "src/main.sq", "use pkg.extra\nfn main(){\n}\ntest \"t\"{\nassert extra.val()==1\n}\n");
    write(&dir, "src/extra.sq", "pub fn val()->Int{\n1\n}\n");
    let o = common::siq_in(&dir, &["test", "--changed"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    std::fs::rename(dir.join("src/extra.sq"), dir.join("src/extra.tmp")).unwrap();
    std::fs::rename(dir.join("src/extra.tmp"), dir.join("src/extra.SQ")).unwrap();
    refused(&dir, &["test", "--changed"]);
}

/// Where case is ignored `use pkg.extra` opens `Extra.sq`: the file is listed under one name and compiled under another, and that is
/// refused. Elsewhere there is no such module.
#[test]
fn a_module_is_compiled_only_under_the_name_it_is_listed_by() {
    let dir = common::scratch("source-stem");
    write(&dir, "siq.toml", &manifest("demo", ""));
    write(&dir, "src/main.sq", "use pkg.extra\nfn main(){\nprint(extra.val())\n}\n");
    write(&dir, "src/Extra.sq", "pub fn val()->Int{\n1\n}\n");
    let o = common::siq_in(&dir, &["build"]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    if cfg!(windows) {
        assert!(o.stderr.contains("refused (source name)"), "{}", o.stderr);
    }
}

/// The directory is part of the name a module is listed by.
#[test]
fn a_module_directory_in_another_case_is_refused() {
    if !cfg!(windows) {
        return;
    }
    let dir = common::scratch("source-dir");
    write(&dir, "siq.toml", &manifest("demo", ""));
    write(&dir, "src/main.sq", "use pkg.net.wire\nfn main(){\nprint(wire.val())\n}\n");
    write(&dir, "src/Net/wire.sq", "pub fn val()->Int{\n1\n}\n");
    refused(&dir, &["build"]);
}

#[test]
fn such_a_file_is_not_published() {
    let dir = common::scratch("source-pack");
    write(&dir, "pkg/siq.toml", &manifest("demo", ""));
    write(&dir, "pkg/src/lib.sq", "pub fn one()->Int{\n1\n}\n");
    write(&dir, "pkg/src/extra.SQ", "pub fn two()->Int{\n2\n}\n");
    let o = common::siq_in(&dir.join("pkg"), &["pkg", "publish", "--registry", "../reg"]);
    assert!(o.status != 0 && o.stderr.contains("refused (source name)"), "{} {}{}", o.status, o.stdout, o.stderr);
}
