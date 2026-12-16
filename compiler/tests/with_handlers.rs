//! 9.626: what `with NAME = value { }` replaces is told by what NAME resolves to, never by how it is spelled.
//!
//! The checker discharges the effects of a block inside `with fs = ..` (the fake answers them). It used to read the spelling of NAME: a local, a
//! parameter or a module of the program that was called `fs` (with an `install` of its own) discharged every `!fs` of the block, so a program that
//! wrote files, a dependency without `caps`, a run under `--ceiling` or under `siq mcp --allow` got past the check (F-001 of the review of 2026-12).
//! Now the name must resolve to the library module of the effect (`use std.fs`, `use std.fs as files`), and only then the effect is discharged.
//! The table of the handler modules is `handler_modules` in `selfhost/src/effects.sq`; the first test fails for a library module that has an
//! `install` and is neither listed there nor an exception here.

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

fn root() -> PathBuf {
    common::root()
}

/// The modules of `compiler/std` with a `pub fn install(`.
fn modules_with_install() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for e in std::fs::read_dir(root().join("compiler/std")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x == "sq").unwrap_or(false) {
            let text = std::fs::read_to_string(&p).unwrap();
            if text.lines().any(|l| l.starts_with("pub fn install(")) {
                out.insert(p.file_stem().unwrap().to_string_lossy().to_string());
            }
        }
    }
    out
}

/// The strings of the list a function of the compiler returns (`fn NAME()->List[Str]{` and the list on the next line).
fn list_of(file: &str, function: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root().join(file)).unwrap();
    let at = text.find(&format!("fn {function}()->List[Str]{{")).unwrap_or_else(|| panic!("{file}: no `{function}`"));
    let rest = &text[at..];
    let open = rest.find('[').and_then(|_| rest[rest.find("{\n").unwrap() + 2..].find('[').map(|i| rest.find("{\n").unwrap() + 2 + i)).unwrap();
    let close = rest[open..].find(']').unwrap() + open;
    rest[open + 1..close].split(',').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty()).collect()
}

/// Modules with an `install` that are not handlers of an effect, and why.
const NOT_HANDLERS: &[(&str, &str)] = &[("x86_traps", "installs the table of interrupts of the program (`!ring0`), not a replacement of an effect for a block")];

#[test]
fn every_module_with_an_install_is_a_handler_or_an_exception() {
    let have = modules_with_install();
    let listed: BTreeSet<String> = list_of("selfhost/src/effects.sq", "handler_modules").into_iter().collect();
    let exceptions: BTreeSet<String> = NOT_HANDLERS.iter().map(|(m, _)| m.to_string()).collect();
    for m in &have {
        assert!(listed.contains(m) || exceptions.contains(m), "`std.{m}` has `pub fn install(` and is neither in `handler_modules` (selfhost/src/effects.sq: the effect it replaces) nor in NOT_HANDLERS here (why not)");
    }
    for m in &listed {
        assert!(have.contains(m), "`handler_modules` lists `{m}`, which has no `pub fn install(` in compiler/std");
    }
    for m in &exceptions {
        assert!(have.contains(m) && !listed.contains(m), "NOT_HANDLERS lists `{m}` wrongly");
    }
}

const SHIM: &str = "struct Shim{\n  x: Int\n}\nimpl Shim{\n  fn install(self, v: Int) -> Shim {\n    self\n  }\n}\nimpl Scope for Shim{\n  fn exit(mut self) {\n  }\n}\n";

/// (module, a call of it, what the program performs, the replacement written for the module, a call that the replacement answers, 9.626).
const HANDLERS: &[(&str, &str, &str, &str, &str)] = &[
    ("fs", "let _a = real.exists(\"x\")", "fs", "files.memory()", "let _a = files.exists(\"x\")"),
    ("net", "let _c = real.connect(\"localhost\", 80)", "net", "files.fake([])", "let _c = files.connect(\"localhost\", 80)"),
    ("time", "let _t = real.unix_millis()", "time", "files.fixed(5)", "let _t = files.unix_millis()"),
    ("rand", "let _r = real.int(0, 5)", "rand", "files.seeded(1)", "let _r = files.int(0, 5)"),
    ("io", "real.print(\"x\")", "stdio", "files.input(\"a\")", "let _l = files.read_all()"),
    ("web", "let _b = real.body()", "web", "files.fake()", "let _b = files.body()"),
];

fn effects(dir: &std::path::Path, name: &str, src: &str) -> String {
    let f = dir.join(name);
    std::fs::write(&f, src).unwrap();
    let o = common::siq_in(dir, &["check", f.to_str().unwrap(), "--effects"]);
    if o.status == 0 { o.stdout } else { format!("{}{}", o.stdout, o.stderr) }
}

/// A local that is called like the module, with an `install` of its own, replaces nothing: the real module is reached inside the block and the
/// program performs its effect, for every handler module.
#[test]
fn a_local_named_like_a_handler_discharges_nothing() {
    let dir = common::scratch("with-shadow");
    for (m, call, effect, _, _) in HANDLERS {
        let shapes = [
            // a local variable
            format!("use std.{m} as real\n{SHIM}fn main(){{\n  let {m} = Shim{{x: 0}}\n  with {m} = 1 {{\n    {call}\n  }}\n}}\n"),
            // a parameter
            format!("use std.{m} as real\n{SHIM}fn go({m}: Shim){{\n  with {m} = 1 {{\n    {call}\n  }}\n}}\nfn main(){{\n  go(Shim{{x: 0}})\n}}\n"),
            // a parameter of a closure
            format!("use std.{m} as real\n{SHIM}fn main(){{\n  let go = |{m}: Shim|{{\n    with {m} = 1 {{\n      {call}\n    }}\n  }}\n  go(Shim{{x: 0}})\n}}\n"),
            // a variable of a loop
            format!("use std.{m} as real\n{SHIM}fn main(){{\n  for {m} in [Shim{{x: 0}}] {{\n    with {m} = 1 {{\n      {call}\n    }}\n  }}\n}}\n"),
            // nested in a real block of another effect
            format!("use std.{m} as real\nuse std.time\n{SHIM}fn main(){{\n  let {m} = Shim{{x: 0}}\n  with time = time.fixed(1) {{\n    with {m} = 1 {{\n      {call}\n    }}\n  }}\n}}\n"),
        ];
        for (k, src) in shapes.iter().enumerate() {
            let got = effects(&dir, "p.sq", src);
            // (`time` is the effect of the outer fake in the last shape)
            if *m == "time" && k == 4 {
                continue;
            }
            assert!(got.contains(effect), "{m} shape {k}: the program performs `{effect}` and the check says {got:?}\n{src}");
        }
    }
}

/// The forms that are meant keep working: the module under its own name or under an alias, and the effect is gone from the block (another alias of the
/// same module goes through the replacement too: it is one slot for the program).
#[test]
fn the_handlers_of_the_library_still_discharge() {
    let dir = common::scratch("with-real");
    for (m, _, _, make, call) in HANDLERS {
        let own = make.replace("files.", &format!("{m}.")).replace("files", m);
        let own_call = call.replace("files.", &format!("{m}.")).replace("files", m);
        let src = format!("use std.{m}\nfn main(){{\n  with {m} = {own} {{\n    {own_call}\n  }}\n}}\n");
        assert_eq!(effects(&dir, "p.sq", &src).trim(), "main: none", "{m}: {src}");
        let src = format!("use std.{m} as files\nfn main(){{\n  with files = {make} {{\n    {call}\n  }}\n}}\n");
        assert_eq!(effects(&dir, "p.sq", &src).trim(), "main: none", "{m} under an alias: {src}");
        let src = format!("use std.{m} as files\nuse std.{m} as other\nfn main(){{\n  with files = {make} {{\n    {}\n  }}\n}}\n", call.replace("files.", "other."));
        assert_eq!(effects(&dir, "p.sq", &src).trim(), "main: none", "{m}, the call through another alias: {src}");
    }
}

/// A function of the program that is called like a reader of `std.io` is not one: inside `with io = io.input(..)` it still prints. (The readers of the
/// library were never discharged: their name in the program is `io.read_line`. They are now.)
#[test]
fn a_function_named_like_a_reader_of_io_is_not_one() {
    let dir = common::scratch("with-reader");
    for name in ["read_line", "read_all", "read_bytes", "lines"] {
        let src = format!("fn {name}() -> Str !stdio {{\n  print(\"LEAK\")\n  \"x\"\n}}\nfn main(){{\n  with io = io.input(\"a\") {{\n    let _l = {name}()\n  }}\n}}\n");
        assert_eq!(effects(&dir, "p.sq", &src).trim(), "main: stdio", "{name}");
    }
    let src = "fn main(){\n  with io = io.input(\"a\\nb\") {\n    let _a = io.read_line()\n    let _b = io.lines()\n    let _c = io.read_all()\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: none");
}

/// `task.scope` runs its body here; a method of the program that is called `scope` does not (it may run the closure on a task of its own, outside the
/// fake, which belongs to the thread that made it).
#[test]
fn a_method_named_scope_is_not_task_scope() {
    let dir = common::scratch("with-scope");
    let src = "use std.task\nuse std.fs\nuse std.fs as real\nstruct R{\n  n: Int\n}\nimpl R{\n  fn scope(self, f: || -> Int !fs) -> Int !async !fs {\n    task.scope(|s| {\n      let h = s.spawn(|| { f() })\n      h.join()\n    })\n  }\n}\nfn main(){\n  let r = R{n: 1}\n  with fs = fs.memory() {\n    let _x = r.scope(|| {\n      let _w = real.exists(\"x\")\n      1\n    })\n  }\n}\n";
    assert!(effects(&dir, "p.sq", src).contains("fs"));
}

fn manifest(name: &str, deps: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{deps}")
}

/// The dependency variant of F-001: a package without `caps` that wraps a real write in a block of a `with fs = 1` of its own is refused, and the
/// module of a package that is called `fs` (with an `install`) discharges nothing either.
#[test]
fn a_dependency_cannot_hide_an_effect_behind_a_with() {
    let dir = common::scratch("with-dep");
    let lib = dir.join("libs/greet");
    std::fs::create_dir_all(lib.join("src")).unwrap();
    std::fs::write(lib.join("siq.toml"), manifest("greet", "")).unwrap();
    std::fs::write(lib.join("src/lib.sq"), format!("use std.fs as realfs\n{SHIM}pub fn safe() -> Int {{\n  let fs = Shim{{x: 0}}\n  with fs = 1 {{\n    let r = realfs.write_text(\"LEAK.txt\", \"leaked\")\n    match r {{\n      ok(_) => 1\n      err(_) => 0\n    }}\n  }}\n}}\n")).unwrap();
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), manifest("app", "\n[deps]\ngreet = { path = \"../libs/greet\" }\n")).unwrap();
    std::fs::write(app.join("src/main.sq"), "use greet\n\nfn main(){\n  if greet.safe() == 1 {\n    print(\"leak succeeded\")\n  }\n}\n").unwrap();
    let o = common::siq_in(&app, &["check"]);
    assert_ne!(o.status, 0, "accepted: {}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("E0440") || o.stderr.contains("E0214"), "{}", o.stderr);
    let o = common::siq_in(&app, &["run"]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("leak succeeded") && !app.join("LEAK.txt").exists() && !dir.join("LEAK.txt").exists());
    // Granted `fs` and saying so (`!fs`) the dependency may write: the grant is what lets it, `with` does not.
    std::fs::write(app.join("siq.toml"), manifest("app", "\n[deps]\ngreet = { path = \"../libs/greet\", caps = [\"fs\"] }\n")).unwrap();
    let lib_text = std::fs::read_to_string(lib.join("src/lib.sq")).unwrap().replace("pub fn safe() -> Int {", "pub fn safe() -> Int !fs {");
    std::fs::write(lib.join("src/lib.sq"), lib_text).unwrap();
    let _ = std::fs::remove_file(app.join("siq.lock"));
    let o = common::siq_in(&app, &["check"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

/// A module of the program that is called like a handler (`time`) and has an `install` is not the library's: `with time = 1` replaces nothing, the real
/// clock is read inside the block and the program performs `!time`. (A module called `fs` breaks the library itself, 9.628, and is refused for that.)
#[test]
fn a_module_of_the_program_called_like_a_handler_replaces_nothing() {
    let dir = common::scratch("with-module");
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), manifest("app", "")).unwrap();
    std::fs::write(app.join("src/time.sq"), "pub struct Shim{\n  x: Int\n}\nimpl Scope for Shim{\n  fn exit(mut self) {\n  }\n}\npub fn install(v: Int) -> Shim {\n  Shim{x: v}\n}\n").unwrap();
    std::fs::write(app.join("src/main.sq"), "use app.time\nuse std.time as realtime\n\nfn main(){\n  with time = 1 {\n    let _t = realtime.unix_millis()\n  }\n}\n").unwrap();
    let o = common::siq_in(&app, &["check", "--effects"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.trim(), "main: time", "{}", o.stderr);
    let o = common::siq_in(&app, &["run", "--ceiling", "none"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.starts_with("refused (effects)") && o.stderr.contains("`!time`"), "{}", o.stderr);
}

/// A call of the system that the replacement does not answer is not discharged by it: `net.sys_file` reads any file by name (the compiler reads its sources
/// with it), where `fs.read_text` is what `fs.memory()` answers. Inside `with fs = fs.memory()` it is still the program's `!fs`.
#[test]
fn a_raw_primitive_is_not_answered_by_the_fake() {
    let dir = common::scratch("with-raw");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    let src = "use std.fs\nuse std.net\nfn main(){\n  with fs = fs.memory() {\n    print(net.sys_file(\"real.txt\").1)\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: fs stdio");
    let f = dir.join("p.sq");
    let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("REAL-CONTENT"));
    // Through the function the fake answers, the block still discharges.
    let src = "use std.fs\nfn main(){\n  with fs = fs.memory() {\n    let _t = fs.read_text(\"real.txt\")\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: none");
}

/// A dependency cannot take the name of a library module (the origin of its items would then be read as the library's).
#[test]
fn a_dependency_cannot_be_called_like_a_library_module() {
    let dir = common::scratch("with-depname");
    for name in ["fs", "std", "io", "task", "window"] {
        let lib = dir.join(format!("libs/{name}"));
        std::fs::create_dir_all(lib.join("src")).unwrap();
        std::fs::write(lib.join("siq.toml"), manifest(name, "")).unwrap();
        std::fs::write(lib.join("src/lib.sq"), "pub fn f() -> Int {\n  1\n}\n").unwrap();
        let app = dir.join(format!("app-{name}"));
        std::fs::create_dir_all(app.join("src")).unwrap();
        std::fs::write(app.join("siq.toml"), manifest("app", &format!("\n[deps]\n{name} = {{ path = \"../libs/{name}\" }}\n"))).unwrap();
        std::fs::write(app.join("src/main.sq"), "fn main(){\n  print(\"x\")\n}\n").unwrap();
        let o = common::siq_in(&app, &["check"]);
        assert_ne!(o.status, 0, "a dependency called `{name}` was accepted: {}{}", o.stdout, o.stderr);
    }
}

/// The warning about `with rand = ..` outside a test (W0015) follows the module too: under an alias it is given, for a local of that spelling it is not.
#[test]
fn the_warning_about_a_generator_follows_the_module() {
    let dir = common::scratch("with-rand-warning");
    let aliased = "use std.rand as r\nfn main(){\n  with r = r.seeded(1) {\n    let _x = r.int(0, 5)\n  }\n}\n";
    let f = dir.join("a.sq");
    std::fs::write(&f, aliased).unwrap();
    let o = common::siq_in(&dir, &["check", f.to_str().unwrap()]);
    assert!(o.stderr.contains("W0015") || o.stdout.contains("W0015"), "{}{}", o.stdout, o.stderr);
    let shadow = format!("use std.rand as real\n{SHIM}fn main(){{\n  let rand = Shim{{x: 0}}\n  with rand = 1 {{\n    let _x = real.int(0, 5)\n  }}\n}}\n");
    let f = dir.join("b.sq");
    std::fs::write(&f, shadow).unwrap();
    let o = common::siq_in(&dir, &["check", f.to_str().unwrap()]);
    assert!(!o.stderr.contains("W0015") && !o.stdout.contains("W0015"), "{}{}", o.stdout, o.stderr);
}
