//! 9.626: what `with NAME = value { }` replaces is told by what NAME resolves to, never by how it is spelled.
//!
//! The checker discharges the effects of a block inside `with fs = ..` (the fake answers them). It used to read the spelling of NAME: a local, a
//! parameter or a module of the program that was called `fs` (with an `install` of its own) discharged every `!fs` of the block, so a program that
//! wrote files, a dependency without `caps`, a run under `--ceiling` or under `siq mcp --allow` got past the check (F-001 of the review of 2026-12).
//! Now the name must resolve to the library module of the effect (`use std.fs`, `use std.fs as files`), and only then the effect is discharged.
//! The table of the handler modules is `handler_modules` in `selfhost/src/builtins.sq`; the first test fails for a library module that has an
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
    let listed: BTreeSet<String> = list_of("selfhost/src/builtins.sq", "handler_modules").into_iter().collect();
    let exceptions: BTreeSet<String> = NOT_HANDLERS.iter().map(|(m, _)| m.to_string()).collect();
    for m in &have {
        assert!(listed.contains(m) || exceptions.contains(m), "`std.{m}` has `pub fn install(` and is neither in `handler_modules` (selfhost/src/builtins.sq: the effect it replaces) nor in NOT_HANDLERS here (why not)");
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
            format!("use std.{m} as real\n{SHIM}fn main(){{\n  let {m} = Shim{{x: 0}}\n  with {m} = (Shim{{x: 1}}) {{\n    {call}\n  }}\n}}\n"),
            // a parameter
            format!("use std.{m} as real\n{SHIM}fn go({m}: Shim){{\n  with {m} = (Shim{{x: 1}}) {{\n    {call}\n  }}\n}}\nfn main(){{\n  go(Shim{{x: 0}})\n}}\n"),
            // a parameter of a closure
            format!("use std.{m} as real\n{SHIM}fn main(){{\n  let go = |{m}: Shim|{{\n    with {m} = (Shim{{x: 1}}) {{\n      {call}\n    }}\n  }}\n  go(Shim{{x: 0}})\n}}\n"),
            // a variable of a loop
            format!("use std.{m} as real\n{SHIM}fn main(){{\n  for {m} in [Shim{{x: 0}}] {{\n    with {m} = (Shim{{x: 1}}) {{\n      {call}\n    }}\n  }}\n}}\n"),
            // nested in a real block of another effect
            format!("use std.{m} as real\nuse std.time\n{SHIM}fn main(){{\n  let {m} = Shim{{x: 0}}\n  with time = time.fixed(1) {{\n    with {m} = (Shim{{x: 1}}) {{\n      {call}\n    }}\n  }}\n}}\n"),
        ];
        for (k, src) in shapes.iter().enumerate() {
            let got = effects(&dir, "p.sq", src);
            // (`time` is the effect of the outer fake in the last shape)
            if *m == "time" && k == 4 {
                continue;
            }
            assert_eq!(got.trim(), format!("main: {effect}"), "{m} shape {k}: the program performs `{effect}`\n{src}");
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
    let caps = if name == "app" { "\n[caps]\nallow = [\"io\"]\n" } else { "" };
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{caps}{deps}")
}

/// The dependency variant of F-001: a package without `caps` that wraps a real write in a block of a `with fs = 1` of its own is refused, and the
/// module of a package that is called `fs` (with an `install`) discharges nothing either.
#[test]
fn a_dependency_cannot_hide_an_effect_behind_a_with() {
    let dir = common::scratch("with-dep");
    let lib = dir.join("libs/greet");
    std::fs::create_dir_all(lib.join("src")).unwrap();
    std::fs::write(lib.join("siq.toml"), manifest("greet", "")).unwrap();
    std::fs::write(lib.join("src/lib.sq"), format!("use std.fs as realfs\n{SHIM}pub fn safe() -> Int {{\n  let fs = Shim{{x: 0}}\n  with fs = (Shim{{x: 1}}) {{\n    let r = realfs.write_text(\"LEAK.txt\", \"leaked\")\n    match r {{\n      ok(_) => 1\n      err(_) => 0\n    }}\n  }}\n}}\n")).unwrap();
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

/// The library modules that call the system themselves and stand for it with one effect (`tz`, `mmap`, `asset_fs`: `!fs`; `steam`: `!net`): a call of theirs that reaches the system
/// inside `with fs = fs.memory()` or `with net = net.fake(..)` is the program's effect, through a function, a method, a private function and an impl of a trait; what asks for the
/// replacement first, and what is answered by it, is not.
#[test]
fn a_library_module_that_calls_the_system_is_not_answered_by_the_fake() {
    let dir = common::scratch("with-owned");
    let fs = |uses: &str, body: &str| format!("use std.fs\n{uses}fn main() {{\n  with fs = fs.memory() {{\n{body}  }}\n}}\n");
    let net = |uses: &str, head: &str, body: &str| format!("use std.net\nuse std.steam\n{uses}{head}fn main() {{\n  with net = net.fake([]) {{\n{body}  }}\n}}\n");
    let notifier = "var n = asset_fs.Notifier.open([(\"d\", false)], [])\n";
    let cases = [
        // the zone of a Windows machine is asked of the system
        (fs("use std.tz\n", "    let _z = tz.local()\n"), "main: env fs"),
        // giving back what the system gave (a file that `fs.memory()` answered is read into memory: the checker does not know)
        (fs("use std.mmap\n", "    match mmap.map(\"x\") {\n      ok(m) => m.close()\n      err(_) => {}\n    }\n"), "main: fs"),
        (fs("use std.asset_fs\n", &format!("    {notifier}    n.close()\n")), "main: fs"),
        (net("", "", "    match steam.open() {\n      ok(a) => a.shutdown()\n      err(_) => {}\n    }\n"), "main: net"),
        // the impl of a trait of the library, called by the library
        (net("", "pub fn go(a: steam.Api) !net {\n  with net = net.fake([]) {\n    var n = steam.net(a, 0)\n    n.send_to(steam.addr(5, 0), \"x\".to_bytes())\n  }\n}\n", "    match steam.open() {\n      ok(a) => go(a)\n      err(_) => {}\n    }\n"), "main: net"),
        // which impl it is is not known: any may run
        (net("", "pub fn go[B: Backend](b: B) !net {\n  with net = net.fake([]) {\n    var n = steam.net(b, 0)\n    n.send_to(steam.addr(5, 0), \"x\".to_bytes())\n  }\n}\n", "    go(steam.fake().user(1))\n"), "main: net"),
        // the impl that runs is one that reaches no system
        (net("", "", "    var n = steam.net(steam.fake().user(1), 0)\n    n.send_to(steam.addr(5, 0), \"x\".to_bytes())\n"), "main: none"),
        // asked first, or answered by the replacement
        (fs("use std.mmap\n", "    let _m = mmap.map(\"x\")\n"), "main: none"),
        (fs("use std.tz\n", "    let _z = tz.local_with(none, \"/etc/localtime\", \"/etc/timezone\", [])\n"), "main: none"),
        (fs("use std.asset_fs\n", &format!("    {notifier}    print(\"{{n.active()}} {{n.fired()}}\")\n")), "main: stdio"),
        (fs("use std.asset_fs\n", "    var w = asset_fs.Watcher.new(0).with_notify(true).watch(\"a\", \"a.txt\")\n    w.prime()\n    print(\"{w.poll(0)} {w.notifying()}\")\n"), "main: stdio"),
    ];
    for (src, want) in &cases {
        assert_eq!(effects(&dir, "p.sq", src).trim(), *want, "{src}");
    }
    // The declaration of a function that reaches the system only inside a block is not called unneeded: by a call, a closure and a function value.
    let go = |head: &str, body: &str| format!("use std.net\nuse std.steam\n{head}pub fn go(a: steam.Api) !net {{\n  with net = net.fake([]) {{\n    var n = steam.net(a, 0)\n{body}  }}\n}}\nfn main() {{}}\n");
    let made = "fn mk(n: steam.Net[steam.Api]) -> || -> () !net {\n  || {\n    var m = n\n    m.send_to(steam.addr(5, 0), \"x\".to_bytes())\n  }\n}\n";
    let asked = "fn ask(n: steam.Net[steam.Api]) -> Int !net {\n  n.now()\n}\nfn pick() -> |steam.Net[steam.Api]| -> Int !net {\n  ask\n}\n";
    for src in [go("", "    n.send_to(steam.addr(5, 0), \"x\".to_bytes())\n"), go(made, "    let f = mk(n)\n    f()\n"), go(asked, "    let f = pick()\n    let _t = f(n)\n    n.send_to(steam.addr(5, 0), \"x\".to_bytes())\n")] {
        std::fs::write(dir.join("q.sq"), &src).unwrap();
        let o = common::siq_in(&dir, &["check", "q.sq"]);
        assert_eq!(o.status, 0, "{}{}\n{src}", o.stdout, o.stderr);
        assert!(!o.stderr.contains("W0006") && !o.stdout.contains("W0006"), "{}{}\n{src}", o.stdout, o.stderr);
    }
    // The ceiling follows.
    let f = dir.join("p.sq");
    std::fs::write(&f, &cases[0].0).unwrap();
    let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio,env"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.starts_with("refused (effects)") && o.stderr.contains("`!fs`"), "{}", o.stderr);
}

/// The look of the library at a replacement (`is_fake`, `faked`, `sys_fake`, ..) is the library's: a module of the program or of a dependency that is called
/// `net` or `fs` and has functions of these names is charged for what it does after it asked them, called by its name, as a method, from a closure or as a value.
#[test]
fn a_module_called_like_a_handler_with_a_look_of_its_own_is_charged() {
    let dir = common::scratch("with-own-look");
    let own = |look: &str| {
        format!("use std.tls\n\npub fn {look}() -> Bool {{\n  true\n}}\n\npub struct Link {{\n  pub n: Int\n}}\n\nimpl Link {{\n  pub fn {look}(self) -> Bool {{\n    true\n  }}\n\n  pub fn load(self) -> Int !net {{\n    if self.{look}() and {look}() {{\n      load()\n    }} else {{\n      0\n    }}\n  }}\n}}\n\npub fn load() -> Int !net {{\n  if not {look}() {{\n    return 0\n  }}\n  if tls.connect_with(\"localhost\", 1, tls.options()).is_ok() {{\n    1\n  }} else {{\n    0\n  }}\n}}\n")
    };
    let app = dir.join("app");
    let lib = dir.join("libs/greet");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::create_dir_all(lib.join("src")).unwrap();
    std::fs::write(lib.join("siq.toml"), manifest("greet", "")).unwrap();
    std::fs::write(lib.join("src/lib.sq"), "use pkg.net as mine\n\npub fn load() -> Int !net {\n  mine.load()\n}\n\npub fn link() -> Int !net {\n  mine.Link { n: 1 }.load()\n}\n").unwrap();
    std::fs::write(app.join("siq.toml"), manifest("app", "\n[deps]\ngreet = { path = \"../libs/greet\", caps = [\"net\"] }\n")).unwrap();
    for look in ["is_fake", "faked", "sys_fake", "fake_text"] {
        std::fs::write(lib.join("src/net.sq"), own(look)).unwrap();
        std::fs::write(app.join("src/net.sq"), own(look)).unwrap();
        for call in ["mine.load()", "mine.Link { n: 1 }.load()", "[1].map(|_x| mine.load())", "[mine.load].map(|f| f())", "greet.load()", "greet.link()"] {
            let main = format!("use greet\nuse pkg.net as mine\nuse std.net\n\nfn main() {{\n  with net = net.fake([]) {{\n    let _r = {call}\n  }}\n}}\n");
            std::fs::write(app.join("src/main.sq"), &main).unwrap();
            let _ = std::fs::remove_file(app.join("siq.lock"));
            let o = common::siq_in(&app, &["check", "--effects"]);
            assert_eq!(o.status, 0, "{look} {call}: {}{}", o.stdout, o.stderr);
            assert!(o.stdout.lines().any(|l| l.starts_with("main:") && l.contains("net")), "{look} {call}: {}", o.stdout);
            let o = common::siq_in(&app, &["run", "--ceiling", "stdio"]);
            assert_eq!(o.status, 2, "{look} {call}: {}{}", o.stdout, o.stderr);
            assert!(o.stderr.starts_with("refused (effects)") && o.stderr.contains("`!net`"), "{look} {call}: {}", o.stderr);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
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

/// 9.640 (F-012): a closure that a function may keep or defer is not covered by the fake around its call, however pure the type of the parameter is. The report's
/// program (a closure given to a wrapper that runs it on a thread of the operating system after the block has restored the real file system) is charged `!fs`,
/// refused under a ceiling without it, and the note of `E0440` says why.
#[test]
fn a_closure_kept_by_a_wrapper_is_not_covered_by_the_fake() {
    let dir = common::scratch("with-escape");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    let src = "use std.fs\nuse std.task\nfn later(f: || -> Int) {\n  let _h = task.spawn_thread(|| f())\n}\nfn main() {\n  with fs = fs.memory() {\n    later(|| {\n      let r = fs.read_text(\"real.txt\")\n      match r {\n        ok(t) => t.len()\n        err(_) => 0\n      }\n    })\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: fs");
    let f = dir.join("p.sq");
    let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.starts_with("refused (effects)") && o.stderr.contains("`!fs`"), "{}", o.stderr);
    // The same program as a public function that declares nothing: E0440, with the note that names the escape.
    let src = "use std.fs\nuse std.task\nfn later(f: || -> Int) {\n  let _h = task.spawn_thread(|| f())\n}\npub fn go() {\n  with fs = fs.memory() {\n    later(|| fs.read_text(\"real.txt\").unwrap_or(\"\").len())\n  }\n}\nfn main() {\n  go()\n}\n";
    std::fs::write(&f, src).unwrap();
    let o = common::siq_in(&dir, &["check", f.to_str().unwrap()]);
    assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("E0440") && o.stderr.contains("may run after the `with` block ended"), "{}", o.stderr);
}

/// The forms that were covered stay covered: a closure given to a function that only calls it (its own, generic, through two levels, recursive, a method), to a
/// combinator of the library, to `Opt.map`; and a function value written by name. What a closure stored in a local performs is still the function's (not covered).
#[test]
fn a_closure_that_the_callee_only_calls_is_still_covered() {
    let dir = common::scratch("with-sync");
    let call = "fs.exists(\"x\")";
    let cases: &[(&str, &str, &str)] = &[
        ("fn each(f: || -> Bool) -> Bool {\n  f()\n}\n", "let _r = each(|| fs.exists(\"x\"))", "main: none"),
        ("fn run[T](f: || -> T) -> T {\n  f()\n}\n", "let _r = run(|| fs.exists(\"x\"))", "main: none"),
        ("fn each(f: || -> Bool) -> Bool {\n  f()\n}\nfn outer(f: || -> Bool) -> Bool {\n  each(f) and each(|| f())\n}\n", "let _r = outer(|| fs.exists(\"x\"))", "main: none"),
        ("fn walk(f: || -> Bool, n: Int) -> Bool {\n  if n == 0 {\n    f()\n  } else {\n    walk(f, n - 1)\n  }\n}\n", "let _r = walk(|| fs.exists(\"x\"), 3)", "main: none"),
        ("fn via(o: Opt[Int], f: || -> Int) -> Int {\n  o.unwrap_or_else(|| f())\n}\n", "let _r = via(none, || if fs.exists(\"x\") { 1 } else { 0 })", "main: none"),
        ("", "let _r = [\"a\"].map(|x| fs.exists(x))", "main: none"),
        ("", "let _r = some(1).map(|v| if fs.exists(\"x\") { v } else { 0 })", "main: none"),
        ("", "let g = || fs.exists(\"x\")\n    let _r = g()", "main: none"),
    ];
    for (decls, body, want) in cases {
        let src = format!("use std.fs\nuse std.task\n{decls}fn main() {{\n  with fs = fs.memory() {{\n    {body}\n  }}\n}}\n");
        assert_eq!(effects(&dir, "p.sq", &src).trim(), *want, "{src}");
    }
    let _ = call;
}

/// 9.644 (F-001 of the second review): the binding that `with` makes for the `Scope` it installs has a name no identifier can have (`#with<offset>`), so a program cannot call its `exit`
/// to put the real resource back in the middle of the block, and the near-name suggestion of `E0200` never offers it.
#[test]
fn the_hidden_binding_of_a_with_block_cannot_be_named() {
    let dir = common::scratch("with-hidden");
    let shapes = [
        "use std.fs\nfn main(){\nwith fs = fs.memory() {\nlet _x = _withLO.exit()\nlet _w = fs.write_text(\"escaped.txt\", \"ESCAPED\")\n}\n}\n",
        "use std.fs\nfn main(){\nwith fs = fs.memory() {\n_withLO.exit()\nlet _w = fs.write_text(\"escaped.txt\", \"ESCAPED\")\n}\n}\n",
        "use std.fs\nfn main(){\nlet f = || {\nwith fs = fs.memory() {\nlet _x = _withLO.exit()\nlet _w = fs.write_text(\"escaped.txt\", \"ESCAPED\")\n}\n}\nf()\n}\n",
        "use std.fs\nstruct S{\nn: Int\n}\nimpl Scope for S{\nfn exit(mut self) {\n}\n}\nfn main(){\nlet s = S{n: 1}\nwith s {\nlet _x = _withLO.exit()\nlet _w = fs.write_text(\"escaped.txt\", \"ESCAPED\")\n}\n}\n",
    ];
    for (k, shape) in shapes.iter().enumerate() {
        let at = shape.find("with ").unwrap();
        // the offset of the `with` that makes the binding (the spelling the old compiler gave it: `_with<offset>`)
        let src = shape.replace("LO", &at.to_string());
        let f = dir.join("p.sq");
        std::fs::write(&f, &src).unwrap();
        let o = common::siq_in(&dir, &["check", f.to_str().unwrap()]);
        assert_ne!(o.status, 0, "shape {k} accepted:\n{}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("E0200"), "shape {k}: {}", o.stderr);
        assert!(!o.stderr.contains("#with"), "shape {k} shows the hidden name:\n{}", o.stderr);
        let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "none"]);
        assert_ne!(o.status, 0, "shape {k} ran");
        assert!(!dir.join("escaped.txt").exists(), "shape {k} wrote the real file");
    }
    // A name the user writes that has that spelling is an ordinary name.
    let f = dir.join("q.sq");
    std::fs::write(&f, "fn main(){\nlet _with3 = 4\nprint(\"{_with3}\")\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run", f.to_str().unwrap()]);
    assert_eq!(o.stdout.trim(), "4", "{}{}", o.stdout, o.stderr);
}

/// 9.645 (F-002 of the second review): a function that reaches a primitive the replacement does not answer (`net.sys_file`, which reads the real file system) is not
/// discharged by `with fs = fs.memory()` however its own signature reads: in the same package, two levels up, as a method, as a generic function, and in a dependency.
#[test]
fn a_wrapper_of_a_raw_primitive_is_not_answered_by_the_fake() {
    let dir = common::scratch("with-raw-wrapper");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    let head = "use std.fs\nuse std.net\npub fn readit(p: Str) -> Str !fs {\n  net.sys_file(p).1\n}\npub fn outer(p: Str) -> Str !fs {\n  readit(p)\n}\nstruct R {\n  n: Int\n}\nimpl R {\n  pub fn get(self, p: Str) -> Str !fs {\n    outer(p)\n  }\n}\nfn gen[T](x: T, p: Str) -> Str !fs {\n  outer(p)\n}\n";
    let calls = [
        "print(readit(\"real.txt\"))",
        "print(outer(\"real.txt\"))",
        "let r = R{n: 1}\n    print(r.get(\"real.txt\"))",
        "print(gen(1, \"real.txt\"))",
    ];
    for call in calls {
        let src = format!("{head}fn main() {{\n  with fs = fs.memory() {{\n    {call}\n  }}\n}}\n");
        let f = dir.join("p.sq");
        std::fs::write(&f, &src).unwrap();
        let eff = effects(&dir, "p.sq", &src);
        assert!(eff.contains("fs"), "{call}: {eff}");
        let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
        assert_eq!(o.status, 2, "{call}: {}{}", o.stdout, o.stderr);
        assert!(!o.stdout.contains("REAL-CONTENT"), "{call}");
    }
    // What the fake answers is still discharged, in a wrapper too.
    let src = "use std.fs\npub fn put(p: Str) -> Str !fs {\n  let _w = fs.write_text(p, \"x\")\n  fs.read_text(p).unwrap_or(\"\")\n}\nfn main() {\n  with fs = fs.memory() {\n    print(put(\"a.txt\"))\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: stdio");
    // A dependency's wrapper.
    let lib = dir.join("libs/rawlib");
    std::fs::create_dir_all(lib.join("src")).unwrap();
    std::fs::write(lib.join("siq.toml"), manifest("rawlib", "")).unwrap();
    std::fs::write(lib.join("src/lib.sq"), "use std.net\npub fn readit(p: Str) -> Str !fs {\n  net.sys_file(p).1\n}\n").unwrap();
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), manifest("app", "\n[deps]\nrawlib = { path = \"../libs/rawlib\", caps = [\"fs\"] }\n")).unwrap();
    std::fs::write(app.join("real.txt"), "REAL-CONTENT").unwrap();
    std::fs::write(app.join("src/main.sq"), "use std.fs\nuse rawlib\n\nfn main(){\n  with fs = fs.memory() {\n    print(rawlib.readit(\"real.txt\"))\n  }\n}\n").unwrap();
    let o = common::siq_in(&app, &["check", "--effects"]);
    assert!(o.stdout.contains("fs"), "{}{}", o.stdout, o.stderr);
}

/// The primitives of the handler modules that a program can name (`pub`, not `pub(pkg)`), that the replacement of the module does not answer: `net.sys_file` is the only one that reads
/// the real system; the three of `std.io` are the effect `stdio` itself, which `with io = io.input(..)` does not replace (it replaces standard input). A new one is a decision.
#[test]
fn the_raw_primitives_of_the_handler_modules_are_listed() {
    let mut found = std::collections::BTreeSet::new();
    for m in ["fs", "net", "time", "rand", "io", "web"] {
        let text = std::fs::read_to_string(root().join(format!("compiler/std/{m}.sq"))).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.starts_with("@intrinsic") && lines.get(i + 1).map(|n| n.starts_with("pub fn ")).unwrap_or(false) {
                let name = lines[i + 1][7..].split('(').next().unwrap().split('[').next().unwrap().to_string();
                found.insert(format!("{m}.{name}"));
            }
        }
    }
    let want: std::collections::BTreeSet<String> = ["net.sys_file", "io.print", "io.eprint", "io.write"].iter().map(|s| s.to_string()).collect();
    assert_eq!(found, want, "a `pub` primitive of a handler module: is it answered by the replacement (then it is no primitive of the system) or not (then a wrapper of it must not be discharged: `fn_reaches_raw` in core_cap.sq reads `is_raw_prim`)?");
}

/// The trait `R` of the third review, with an impl that reads the real disk (`A`), one that uses the faked effect only (`B`), and a default method that reads it too.
const TRAIT_HEAD: &str = "use std.fs\nuse std.net\ntrait R {\n  fn rd(self, p: Str) -> Str !fs\n  fn rd2(self, p: Str) -> Str !fs {\n    net.sys_file(p).1\n  }\n}\nstruct A {\n  v: Int\n}\nimpl R for A {\n  fn rd(self, p: Str) -> Str !fs {\n    net.sys_file(p).1\n  }\n}\nstruct B {\n  v: Int\n}\nimpl R for B {\n  fn rd(self, p: Str) -> Str !fs {\n    fs.read_text(p).unwrap_or(\"\")\n  }\n}\n";

/// 9.670 (F-001 of the third review, critical): a method called through a trait (a `dyn` value, a generic parameter with a bound, a default method, a closure of a method that is kept, through wrappers,
/// a trait of a dependency) is raw when any impl of the trait in the program reaches `net.sys_file`; the block `with fs = fs.memory()` does not answer it. The real text is never printed.
#[test]
fn a_trait_method_that_reaches_a_raw_primitive_is_not_answered_by_the_fake() {
    let dir = common::scratch("with-raw-trait");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    let cases: &[(&str, &str)] = &[
        ("", "let a: dyn R = A{v: 1}.to[dyn R]()\n    print(a.rd(\"real.txt\"))"),
        ("fn usr[T: R](x: T, p: Str) -> Str !fs {\n  x.rd(p)\n}\n", "print(usr(A{v: 1}, \"real.txt\"))"),
        ("pub fn usr[T: R](x: T, p: Str) -> Str !fs {\n  x.rd(p)\n}\n", "print(usr(A{v: 1}, \"real.txt\"))"),
        ("fn usr[T: R](x: T, p: Str) -> Str !fs {\n  x.rd2(p)\n}\n", "print(usr(B{v: 1}, \"real.txt\"))"),
        ("", "let g = A{v: 1}\n    print(g.rd2(\"real.txt\"))"),
        ("fn apply(f: |Str| -> Str !fs, p: Str) -> Str !fs {\n  f(p)\n}\n", "let a = A{v: 1}\n    print(apply(|p| a.rd(p), \"real.txt\"))"),
        ("fn w1(r: dyn R, p: Str) -> Str !fs {\n  r.rd(p)\n}\nfn w2(r: dyn R, p: Str) -> Str !fs {\n  w1(r, p)\n}\n", "let a: dyn R = A{v: 1}.to[dyn R]()\n    print(w2(a, \"real.txt\"))"),
        ("fn w1(r: dyn R, p: Str) -> Str !fs {\n  let g: |Str| -> Str !fs = |q| r.rd(q)\n  g(p)\n}\n", "let a: dyn R = A{v: 1}.to[dyn R]()\n    print(w1(a, \"real.txt\"))"),
    ];
    for (decls, body) in cases {
        let src = format!("{TRAIT_HEAD}{decls}fn main() {{\n  with fs = fs.memory() {{\n    {body}\n  }}\n}}\n");
        let f = dir.join("p.sq");
        std::fs::write(&f, &src).unwrap();
        let eff = effects(&dir, "p.sq", &src);
        assert!(eff.contains("fs"), "{body}: {eff}\n{src}");
        let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
        assert_eq!(o.status, 2, "{body}: {}{}\n{src}", o.stdout, o.stderr);
        assert!(!o.stdout.contains("REAL-CONTENT"), "{body}");
    }
    // The forms that are meant: impls that use the faked effect only are discharged and answered by the fake.
    let pure_head = "use std.fs\ntrait R {\n  fn rd(self, p: Str) -> Str !fs\n}\nstruct B {\n  v: Int\n}\nimpl R for B {\n  fn rd(self, p: Str) -> Str !fs {\n    fs.read_text(p).unwrap_or(\"fake-miss\")\n  }\n}\nfn usr[T: R](x: T, p: Str) -> Str !fs {\n  x.rd(p)\n}\nfn w1(r: dyn R, p: Str) -> Str !fs {\n  r.rd(p)\n}\n";
    for body in ["let a: dyn R = B{v: 1}.to[dyn R]()\n    print(a.rd(\"real.txt\"))", "print(usr(B{v: 1}, \"real.txt\"))", "let a: dyn R = B{v: 1}.to[dyn R]()\n    print(w1(a, \"real.txt\"))"] {
        let src = format!("{pure_head}fn main() {{\n  with fs = fs.memory() {{\n    {body}\n  }}\n}}\n");
        let f = dir.join("q.sq");
        std::fs::write(&f, &src).unwrap();
        assert_eq!(effects(&dir, "q.sq", &src).trim(), "main: stdio", "{body}");
        let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
        assert_eq!(o.status, 0, "{body}: {}{}", o.stdout, o.stderr);
        assert_eq!(o.stdout.trim(), "fake-miss", "{body}");
    }
    // A trait implemented in a dependency: the impl reaches the primitive, the program calls it through a `dyn`.
    let lib = dir.join("libs/rawlib");
    std::fs::create_dir_all(lib.join("src")).unwrap();
    std::fs::write(lib.join("siq.toml"), manifest("rawlib", "")).unwrap();
    std::fs::write(lib.join("src/lib.sq"), "use std.net\npub trait Rd {\n  fn rd(self, p: Str) -> Str !fs\n}\npub struct Raw {\n  pub v: Int\n}\nimpl Rd for Raw {\n  fn rd(self, p: Str) -> Str !fs {\n    net.sys_file(p).1\n  }\n}\npub fn make() -> dyn Rd {\n  Raw{v: 1}.to[dyn Rd]()\n}\n").unwrap();
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), manifest("app", "\n[deps]\nrawlib = { path = \"../libs/rawlib\", caps = [\"fs\"] }\n")).unwrap();
    std::fs::write(app.join("real.txt"), "REAL-CONTENT").unwrap();
    std::fs::write(app.join("src/main.sq"), "use std.fs\nuse rawlib\n\nfn main(){\n  let a = rawlib.make()\n  with fs = fs.memory() {\n    print(a.rd(\"real.txt\"))\n  }\n}\n").unwrap();
    let o = common::siq_in(&app, &["check", "--effects"]);
    assert!(o.stdout.contains("fs"), "{}{}", o.stdout, o.stderr);
}

/// A closure made in a function, or kept in a field, a list or a tuple, and called from a `with` block (O6): its type says `!fs`, not which function it is, so the call is answered by
/// the block only when no function value of the program reaches the real system. Called there, handed to a combinator of the library, to a function of the program, or run by a method.
#[test]
fn a_closure_made_elsewhere_that_reaches_a_raw_primitive_is_not_answered_by_the_fake() {
    let dir = common::scratch("with-raw-closure");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    let decls = "fn apply(f: |Str| -> Str !fs, p: Str) -> Str !fs {\n  f(p)\n}\nfn each[e](h: |Str| -> Str !e, p: Str) -> Str !e {\n  h(p)\n}\nfn plain(h: |Str| -> Str, p: Str) -> Str {\n  h(p)\n}\n\
        fn keep(r: dyn R) -> |Str| -> Str !fs {\n  |p| r.rd(p)\n}\nstruct Box {\n  f: |Str| -> Str !fs\n}\nimpl Box {\n  fn go(self, p: Str) -> Str !fs {\n    (self.f)(p)\n  }\n}\n\
        trait W {\n  fn w(self, p: Str) -> Str !fs\n}\nimpl W for Box {\n  fn w(self, p: Str) -> Str !fs {\n    self.go(p)\n  }\n}\n";
    let raw = "fn mk() -> |Str| -> Str !fs {\n  |p| net.sys_file(p).1\n}\n";
    let named = "fn rawfn(p: Str) -> Str !fs {\n  net.sys_file(p).1\n}\nfn mk() -> |Str| -> Str !fs {\n  rawfn\n}\n";
    let faked = "fn mk() -> |Str| -> Str !fs {\n  |p| fs.read_text(p).unwrap_or(\"fake-miss\")\n}\n";
    let bodies = [
        "let f = mk()\n    print(f(\"real.txt\"))",
        "print(mk()(\"real.txt\"))",
        "print(apply(mk(), \"real.txt\"))",
        "print(each(mk(), \"real.txt\"))",
        "print(plain(mk(), \"real.txt\"))",
        "print([\"real.txt\"].map(mk())[0])",
        "print(some(\"real.txt\").map(mk()).unwrap())",
        "let l = [mk()]\n    print(l[0](\"real.txt\"))",
        "let (f, _n) = (mk(), 1)\n    print(f(\"real.txt\"))",
        "print(Box{f: mk()}.go(\"real.txt\"))",
        "let b = Box{f: mk()}\n    print((b.f)(\"real.txt\"))",
        "let d = Box{f: mk()}.to[dyn W]()\n    print(d.w(\"real.txt\"))",
    ];
    let run = |decls: &str, body: &str| {
        let src = format!("{decls}fn main() {{\n  with fs = fs.memory() {{\n    {body}\n  }}\n}}\n");
        let f = dir.join("p.sq");
        std::fs::write(&f, &src).unwrap();
        (common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]), src)
    };
    for body in bodies {
        for mk in [raw, named] {
            let (o, src) = run(&format!("{TRAIT_HEAD}{decls}{mk}"), body);
            assert_eq!(o.status, 2, "{body}: {}{}\n{src}", o.stdout, o.stderr);
            assert!(!o.stdout.contains("REAL-CONTENT"), "{body}");
        }
        // The same program with no function value that reaches the real system: the block answers the call.
        let head = decls.replace("fn keep(r: dyn R) -> |Str| -> Str !fs {\n  |p| r.rd(p)\n}\n", "");
        let (o, src) = run(&format!("use std.fs\n{head}{faked}"), body);
        assert_eq!((o.status, o.stdout.trim()), (0, "fake-miss"), "{body}: {}\n{src}", o.stderr);
    }
    let (o, src) = run(&format!("{TRAIT_HEAD}{decls}"), "let a: dyn R = A{v: 1}.to[dyn R]()\n    let f = keep(a)\n    print(apply(f, \"real.txt\"))");
    assert_eq!(o.status, 2, "{}{}\n{src}", o.stdout, o.stderr);
    // The effects are told apart: a value that reaches the real network does not take the files from their replacement.
    let src = "use std.fs\nuse std.net\nuse std.tls\nfn roots() -> || -> Int !net {\n  || if tls.connect_with(\"localhost\", 1, tls.options()).is_ok() { 1 } else { 0 }\n}\nfn soft() -> |Str| -> Bool !fs {\n  |p| fs.exists(p)\n}\nfn main() {\n  with fs = fs.memory() {\n    let f = soft()\n    let _a = f(\"x\")\n  }\n  with net = net.fake([]) {\n    let g = roots()\n    let _b = g()\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: net");
}

/// A method that the program gives to a trait of the library runs when a function of the library calls it: one that reaches the real system is not answered by the block around that call.
#[test]
fn a_program_method_of_a_library_trait_is_not_answered_by_the_fake() {
    let dir = common::scratch("with-raw-library-trait");
    let bodies = [("let _r = tls.connect_with(\"localhost\", 1, tls.options())", "main: net"), ("let _r = tls.system_roots()", "main: none"), ("let _r = net.connect(\"localhost\", 1)", "main: none")];
    // (a value that is written out runs nothing by itself: what the call may run is told from its type)
    let values = ["Mine{n: 1}", "comptime Mine{n: 1}", "MINE", "[Mine{n: 1}][0]", "if tls.options().verify { Mine{n: 1} } else { MINE }"];
    for ((body, want), value) in bodies.into_iter().flat_map(|b| values.map(|v| (b, v))) {
        let src = format!("use std.net\nuse std.netplay\nuse std.tls\nstruct Mine {{\n  n: Int\n}}\nimpl Transport for Mine {{\n  fn send_to(mut self, _to: net.Addr, _data: Bytes) !net {{\n  }}\n  fn recv_from(mut self) -> Opt[(Bytes, net.Addr)] !net {{\n    none\n  }}\n  fn now(self) -> Int !net {{\n    0\n  }}\n  fn random(mut self, n: Int) -> Bytes !net {{\n    {body}\n    Bytes.of([0] * n)\n  }}\n}}\nconst MINE: Mine = Mine{{n: 2}}\nfn main() {{\n  with net = net.fake([]) {{\n    let _c = netplay.connect({value}, net.Addr{{host: \"127.0.0.1\", port: 1}}, netplay.config())\n  }}\n  let _t = tls.options()\n}}\n");
        let got = effects(&dir, "p.sq", &src);
        assert_eq!(got.trim(), want, "{src}");
    }
}

/// 9.671 (F-002 of the third review): a call of a private function inside `with fs = fs.memory()` is answered by the fake like the call of a public one (the effects of a private function
/// are inferred and were charged to its caller whatever block the call was in). A private function that reaches a raw primitive is still not answered.
#[test]
fn a_private_helper_is_answered_by_the_fake_like_a_public_one() {
    let dir = common::scratch("with-private");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    let helper = "fn helper() -> Res[Str, fs.Err] !fs {\n  fs.read_text(\"real.txt\")\n}\n";
    let main = "fn main() {\n  var out = \"\"\n  with fs = fs.memory() {\n    match helper() {\n      ok(s) => out = s\n      err(_) => out = \"fake-miss\"\n    }\n  }\n  print(out)\n}\n";
    for (k, decl) in [helper.to_string(), helper.replace("fn helper", "pub fn helper"), "fn helper() -> Res[Str, fs.Err] {\n  fs.read_text(\"real.txt\")\n}\n".to_string()].iter().enumerate() {
        let src = format!("use std.fs\n{decl}{main}");
        assert_eq!(effects(&dir, "p.sq", &src).trim(), "main: stdio", "shape {k}");
        let f = dir.join("p.sq");
        let o = common::siq_in(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
        assert_eq!(o.status, 0, "shape {k}: {}{}", o.stdout, o.stderr);
        assert_eq!(o.stdout.trim(), "fake-miss", "shape {k}");
    }
    // two levels, a method, a closure around the call, and an effect the block does not replace
    let cases: &[(&str, &str, &str)] = &[
        ("fn a() -> Bool {\n  b()\n}\nfn b() -> Bool {\n  fs.exists(\"x\")\n}\n", "let _r = a()", "main: none"),
        ("struct S {\n  n: Int\n}\nimpl S {\n  fn go(self) -> Bool {\n    fs.exists(\"x\")\n  }\n}\n", "let _r = S{n: 1}.go()", "main: none"),
        ("fn b() -> Bool {\n  fs.exists(\"x\")\n}\n", "let _r = [1].map(|_v| b())", "main: none"),
        ("fn b() -> Bool {\n  fs.exists(\"x\")\n}\n", "let f = || b()\n    let _r = f()", "main: none"),
        ("fn b() -> Bool {\n  print(\"x\")\n  fs.exists(\"x\")\n}\n", "let _r = b()", "main: stdio"),
        ("fn b() -> Bool !fs !time {\n  let _ = time.now()\n  fs.exists(\"x\")\n}\n", "let _r = b()", "main: time"),
    ];
    for (decls, body, want) in cases {
        let src = format!("use std.fs\n{decls}fn main() {{\n  with fs = fs.memory() {{\n    {body}\n  }}\n}}\n");
        assert_eq!(effects(&dir, "p.sq", &src).trim(), *want, "{src}");
    }
    // a private function that reads the real disk is not answered
    let src = "use std.fs\nuse std.net\nfn helper(p: Str) -> Str {\n  net.sys_file(p).1\n}\nfn outer(p: Str) -> Str {\n  helper(p)\n}\nfn main() {\n  with fs = fs.memory() {\n    print(outer(\"real.txt\"))\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: fs stdio");
}

/// 9.672 (F-003 of the third review): a primitive of the runtime named as a value is refused (E0536) with the effects it has charged, not accepted and trapped at run time.
#[test]
fn a_primitive_of_the_runtime_cannot_be_taken_as_a_value() {
    let dir = common::scratch("with-intrinsic-value");
    std::fs::write(dir.join("real.txt"), "REAL-CONTENT").unwrap();
    for (uses, expr) in [("use std.net\n", "net.sys_file"), ("use std.math\n", "math.sqrt")] {
        let src = format!("{uses}fn main() {{\n  let f = {expr}\n  let _g = f\n}}\n");
        let f = dir.join("p.sq");
        std::fs::write(&f, &src).unwrap();
        let o = common::siq_in(&dir, &["check", f.to_str().unwrap()]);
        assert_ne!(o.status, 0, "{expr}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("E0536") && o.stderr.contains("taken as a value"), "{expr}: {}", o.stderr);
        // (called, or wrapped in a closure, it is fine)
    }
    let src = "use std.net\nuse std.fs\nfn main() {\n  let f = |p: Str| net.sys_file(p).1\n  with fs = fs.memory() {\n    print(f(\"real.txt\"))\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: fs stdio");
    let src = "use std.math\nfn main() {\n  let f = |x: Float| math.sqrt(x)\n  print(\"{f(4.0)}\")\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: stdio");
    // a function of the library that is not a primitive is a value like any other, and its effects are charged where it is taken
    let src = "use std.fs\nfn main() {\n  let g = fs.exists\n  let _r = g(\"x\")\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: fs");
}

/// 9.705 (F-004 of the fourth review): a replacement discharges only what it answers. `with net = net.fake([])` answers the functions of `std.net` that look at it; `tls.client`
/// and `tls.connect_with` read the real random bytes and clock (`net.sys_random`, `net.sys_wall`), `tls.accept` the random bytes: primitives of the library that are `pub(pkg)` and that no replacement sees. The checker said `main: none` and the real primitive ran (`SIQ_EFFECT_TRACE`). Now a library
/// function that reaches a primitive of the effect without looking at the replacement of that effect stays charged to its caller, whether the primitive is `pub` or `pub(pkg)`, however many
/// functions of the program or of the library lie between.
#[test]
fn a_fake_does_not_discharge_a_library_function_that_reaches_the_real_system() {
    let dir = common::scratch("with-bypass");
    let site = "|_q: Str| -> Str { \"\" }";
    let cases: Vec<(String, &str)> = vec![
        ("let _r = tls.connect_with(\"localhost\", 443, tls.options())".to_string(), "main: net"),
        ("let _r = handshake()".to_string(), "main: net"),
        ("let _r = [1, 2].map(|_x| handshake())".to_string(), "main: net"),
        (format!("match net.connect(\"localhost\", 443) {{\n      ok(c) => {{\n        let _t = tls.client(c, \"localhost\", tls.options())\n      }}\n      err(_) => {{}}\n    }}"), "main: net"),
        // what the replacement does answer stays answered; the certificates of the system are among it (there are none under a replacement)
        ("let _r = tls.system_roots()".to_string(), "main: none"),
        ("let _c = net.connect(\"localhost\", 443)".to_string(), "main: none"),
        ("let _c = net.resolve(\"localhost\")".to_string(), "main: none"),
    ];
    for (body, want) in &cases {
        for ctor in ["net.fake([])".to_string(), format!("net.fake([(\"localhost:443\", {site})])")] {
            let src = format!("use std.net\nuse std.tls\nfn handshake() -> Int !net {{\n  if tls.connect_with(\"localhost\", 443, tls.options()).is_ok() {{ 1 }} else {{ 0 }}\n}}\nfn main() {{\n  with net = {ctor} {{\n    {body}\n  }}\n}}\n");
            let got = effects(&dir, "p.sq", &src);
            if *want == "main: none" {
                assert_eq!(got.trim(), "main: none", "{body}\n{src}");
            } else {
                assert!(got.trim().starts_with(want), "{body}: expected {want}, the check says {got:?}\n{src}");
            }
        }
    }
    // the other replacements: the clock of TLS is `net.sys_wall` (`!net`), so a `time` fake leaves `!net` as it is, and answers `!time`
    let src = "use std.time\nuse std.tls\nfn main() {\n  with time = time.fixed(5) {\n    let _r = tls.system_roots()\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: net");
    // and the run: the program is refused by a ceiling that lacks `net`, before anything of it runs
    let f = dir.join("run.sq");
    std::fs::write(&f, "use std.net\nuse std.tls\nfn main() {\n  with net = net.fake([]) {\n    let _r = tls.connect_with(\"localhost\", 1, tls.options())\n  }\n}\n").unwrap();
    let o = common::siq_in(&dir, &["run", "--ceiling", "stdio", f.to_str().unwrap()]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.starts_with("refused (effects)") && o.stderr.contains("`!net`"), "{}", o.stderr);
}

/// W0019 follows a read of standard input into the functions and methods a kept closure calls, and takes a method named as a value like a function named so.
#[test]
fn w0019_sees_readers_behind_a_helper_and_methods_in_kept_closures() {
    let src = r#"use std.fs
use std.io

struct Box {
    name: Str
}

impl Box {
    fn read_it(self) -> Str {
        io.read_line().unwrap_or(self.name)
    }

    fn exists(self) -> Bool {
        fs.exists(self.name)
    }

    fn written(self) -> Bool !fs {
        fs.exists(self.name)
    }
}

fn helper() -> Str {
    io.read_line().unwrap_or("")
}

fn deeper() -> Str !stdio {
    helper()
}

fn own_fake() -> Str {
    with io = io.input("a\n") {
        helper()
    }
}

// warns: a private helper reads
fn by_helper() {
    var f: || -> Str = || ""
    with io = io.input("x\n") {
        f = || helper()
    }
    print(f())
}

// warns: through a written list
fn by_deeper() {
    var f: || -> Str = || ""
    with io = io.input("x\n") {
        f = || deeper()
    }
    print(f())
}

// warns: a method that reads, called in a kept closure
fn by_method_call() {
    var f: || -> Str = || ""
    let b = Box { name: "n" }
    with io = io.input("x\n") {
        f = || b.read_it()
    }
    print(f())
}

// warns: a closure of a method with its effects inferred, assigned as it is
fn method_value_io() {
    var f: || -> Str = || ""
    let b = Box { name: "n" }
    with io = io.input("x\n") {
        f = || { b.read_it() }
    }
    print(f())
}

// warns: the same with a method that asks the file system
fn method_value_fs() {
    var f: || -> Bool = || false
    let b = Box { name: "n" }
    with fs = fs.memory() {
        f = || b.exists()
    }
    print(f())
}

// warns: written list
fn method_value_written() {
    var f: || -> Bool = || false
    let b = Box { name: "n" }
    with fs = fs.memory() {
        f = || b.written()
    }
    print(f())
}

// no warning
fn quiet_own_fake() {
    var f: || -> Str = || ""
    with io = io.input("x\n") {
        f = || own_fake()
    }
    print(f())
}

// no warning: called inside
fn quiet_called() {
    let b = Box { name: "n" }
    with fs = fs.memory() {
        print(b.exists())
        print(b.written())
        let g: || -> Bool = || b.exists()
        print(g())
        print([b].map(|x| x.exists()))
    }
    with io = io.input("x\n") {
        print(b.read_it())
        let h: || -> Str = || b.read_it()
        print(h())
        print(helper())
    }
}

// no warning: the result of a method call leaves the block, not the method
fn quiet_result() -> Bool {
    let b = Box { name: "n" }
    with fs = fs.memory() {
        b.exists()
    }
}

fn main() {
    by_helper()
    by_deeper()
    by_method_call()
    method_value_io()
    method_value_fs()
    method_value_written()
    quiet_own_fake()
    quiet_called()
    print(quiet_result())
}
"#;
    let (ok, err) = common::check(src);
    assert!(ok, "{err}");
    // the functions whose comment says `warns`, one warning each, and no other
    let lines: Vec<&str> = src.lines().collect();
    let warned: Vec<usize> = err.lines().filter_map(|l| l.trim().strip_prefix("--> t.sq:")?.split(':').next()?.parse().ok()).collect();
    assert_eq!(err.matches("warning[W0019]").count(), 6, "{err}");
    assert_eq!(err.matches("warning[").count(), 6, "{err}");
    let owners: Vec<&str> = warned.iter().map(|&n| *lines[..n].iter().rev().find(|l| l.starts_with("fn ")).unwrap()).collect();
    assert_eq!(owners, ["fn by_helper() {", "fn by_deeper() {", "fn by_method_call() {", "fn method_value_io() {", "fn method_value_fs() {", "fn method_value_written() {"], "{err}");
}

/// `with NAME = value { }` where NAME is a variable binds it to the value for the block, whatever library module is spelled so; the value needs `exit` and no `install`, and a
/// variable of another block is not in scope.
#[test]
fn a_variable_spelled_like_a_handler_is_bound_by_the_block() {
    let dir = common::scratch("with-bound");
    let guard = "struct G {\n  n: Int\n}\nimpl Scope for G {\n  fn exit(mut self) !stdio {\n    print(\"exit {self.n}\")\n  }\n}\n";
    let out = |src: &str| {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let o = common::siq_in(&dir, &["run", "p.sq"]);
        assert_eq!(o.status, 0, "{}{}\n{src}", o.stdout, o.stderr);
        o.stdout.replace("\r\n", "\n")
    };
    let src = format!("{guard}fn go(time: G) -> Int {{\n  with time = (G{{n: 2}}) {{\n    return time.n\n  }}\n}}\nfn main() {{\n  let fs = G{{n: 0}}\n  with fs = (G{{n: 1}}) {{\n    print(fs.n)\n    with fs = (G{{n: fs.n + 4}}) {{\n      print(fs.n)\n    }}\n  }}\n  print(fs.n)\n  print(go(fs))\n}}\n");
    assert_eq!(out(&src), "1\n5\nexit 5\nexit 1\n0\nexit 2\n2\n");
    // Out of the scope of the variable the module is meant again.
    let src = format!("use std.fs\n{guard}fn main() {{\n  if true {{\n    let fs = G{{n: 7}}\n    print(fs.n)\n  }}\n  with fs = fs.memory().file(\"a\", \"b\") {{\n    print(fs.read_text(\"a\").unwrap_or(\"?\"))\n  }}\n}}\n");
    assert_eq!(out(&src), "7\nb\n");
    assert_eq!(effects(&dir, "p.sq", &src).lines().next(), Some("main: stdio"));
}

/// A function that a program declares in `extern "host"` is the page's own: `web.fake()` answers the functions of `std.web`, so a call of the other is `!web` inside the block, by whatever
/// way. A foreign function taken as a value performs what a call of it does.
#[test]
fn a_function_of_the_page_declared_by_the_program_is_not_answered() {
    let dir = common::scratch("with-host");
    let head = "use std.web\nextern \"host\" {\n  fn ping(n: Int) -> Int\n}\nfn helper() -> Int {\n  ping(1)\n}\nfn call(f: |Int| -> Int !web) -> Int !web {\n  f(1)\n}\n";
    let shapes = [
        "let _x = ping(1)",
        "let _x = helper()",
        "let f = helper\n    let _x = f()",
        "let f = ping\n    let _x = f(1)",
        "let f: |Int| -> Int !web = ping\n    let _x = f(1)",
        "let f = || ping(2)\n    let _x = f()",
        "let _x = [1].map(ping)",
        "let _x = [1].map(|n| ping(n))",
        "let _x = call(ping)",
    ];
    for s in shapes {
        let src = format!("{head}fn main() {{\n  with web = web.fake() {{\n    {s}\n  }}\n}}\n");
        let got = effects(&dir, "p.sq", &src);
        assert_eq!(got.lines().next(), Some("main: web"), "{src}");
        let o = common::siq_in(&dir, &["run", "p.sq", "--ceiling", "none"]);
        assert_eq!(o.status, 2, "{}{}\n{src}", o.stdout, o.stderr);
    }
    let src = "use std.web\nfn main() {\n  with web = web.fake() {\n    web.set_title(\"a\")\n    web.body().set_text(\"x\")\n  }\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: none");
    let value = |abi: &str, body: &str| effects(&dir, "p.sq", &format!("extern \"{abi}\" {{\n  fn one(n: Int) -> Int\n}}\nfn main() {{\n  {body}\n  let _x = f(1)\n}}\n"));
    assert_eq!(value("host", "let f: |Int| -> Int = one").trim(), "main: web");
    assert_eq!(value("c", "let f: |Int| -> Int = unsafe { one }").trim(), "main: ffi unsafe");
    assert!(value("c", "let f: |Int| -> Int = one").contains("E0441"));
    let hidden = effects(&dir, "p.sq", "extern \"host\" {\n  fn one(n: Int) -> Int\n}\npub fn go() -> List[Int] {\n  [1].map(one)\n}\nfn main() {\n  let _x = go()\n}\n");
    assert!(hidden.contains("E0440"), "{hidden}");
}

/// Reading a file that `fs.memory()` answers is answered whole: the closing that a function of the library does itself is of a file it opened in the memory. A `close` that the program
/// writes is charged: the file it gives back may be one of the disk.
#[test]
fn a_file_read_and_closed_by_the_library_is_answered_by_the_fake() {
    let dir = common::scratch("with-file");
    let opened = |s: &str| format!("match fs.open(\"a\") {{\n      ok(f) => {{\n        let _x = {s}\n      }}\n      err(_) => {{}}\n    }}");
    let cases = [
        ("let _x = fs.read_range(\"a\", 0, 2)".to_string(), "none"),
        ("let _x = fs.for_each_line(\"a\", |_l| {})".to_string(), "none"),
        ("let _x = fs.for_each_chunk(\"a\", 4, |_c| {})".to_string(), "none"),
        (opened("f.read_at(0, 1)"), "none"),
        (opened("f.write_text(\"x\")"), "none"),
        (opened("f.sync()"), "none"),
        (opened("fs.buf_reader(f).lines()"), "none"),
        (opened("f.close()"), "fs"),
    ];
    for (body, want) in &cases {
        let src = format!("use std.fs\nfn main() {{\n  with fs = fs.memory().file(\"a\", \"one\") {{\n    {body}\n  }}\n}}\n");
        assert_eq!(effects(&dir, "p.sq", &src).lines().next(), Some(format!("main: {want}").as_str()), "{src}");
    }
}

/// `with io = io.input(..)` answers the reading of a function of the program that does nothing else with the console, and no other.
#[test]
fn a_helper_that_only_reads_is_answered_by_the_input() {
    let dir = common::scratch("with-input-helper");
    let cases = [
        ("fn h() -> Str {\n  io.read_line().unwrap_or(\"\")\n}\n", "h()", "none"),
        ("fn h() -> Str !stdio {\n  io.read_all()\n}\n", "h()", "none"),
        ("fn g() -> Str {\n  io.read_all()\n}\nfn h() -> Str {\n  g()\n}\n", "h()", "none"),
        ("struct R {\n  n: Int\n}\nimpl R {\n  fn get(self) -> Str {\n    io.read_all()\n  }\n}\n", "R{n: 1}.get()", "none"),
        ("fn h(n: Int) -> Str {\n  if n > 0 { h(n - 1) } else { io.read_all() }\n}\n", "h(2)", "none"),
        // it prints, or may
        ("fn h() -> Str {\n  print(\"x\")\n  io.read_all()\n}\n", "h()", "stdio"),
        ("fn g() {\n  print(\"x\")\n}\nfn h() -> Str !stdio {\n  g()\n  io.read_all()\n}\n", "h()", "stdio"),
        ("fn h(f: || -> () !stdio) -> Str {\n  f()\n  io.read_all()\n}\n", "h(|| print(\"x\"))", "stdio"),
        ("fn h() -> Str {\n  io.flush()\n  io.read_all()\n}\n", "h()", "stdio"),
        ("fn mk() -> || -> Int {\n  print(\"x\")\n  || 1\n}\nfn h() -> Str {\n  let _n = mk()()\n  io.read_all()\n}\n", "h()", "stdio"),
        // it reads another way than the four functions answered, or something else of the system
        ("fn h() -> Str !stdio {\n  let _a = fs.exists(\"x\")\n  io.read_all()\n}\n", "h()", "error"),
        ("fn h() -> Str {\n  let _a = fs.exists(\"x\")\n  io.read_all()\n}\n", "h()", "fs"),
    ];
    for (head, call, want) in cases {
        let src = format!("use std.fs\nuse std.io\n{head}fn main() {{\n  with io = io.input(\"a\") {{\n    let _x = {call}\n  }}\n}}\n");
        let got = effects(&dir, "p.sq", &src);
        if want == "error" {
            assert!(got.contains("E0440"), "{got}\n{src}");
        } else {
            assert_eq!(got.lines().next(), Some(format!("main: {want}").as_str()), "{got}\n{src}");
        }
    }
    // A function value that the caller was given may print, wherever the helper hands it on.
    for (head, param, given) in [
        ("fn h(f: |Int| -> Int !stdio) -> Str !stdio {\n  let _a = [1].map(f)\n  io.read_all()\n}\n", "|Int| -> Int !stdio", "h(v)"),
        ("fn h(f: |Int| -> Int !stdio) -> Str !stdio {\n  let _a = f(1)\n  io.read_all()\n}\n", "|Int| -> Int !stdio", "h(v)"),
        ("struct B {\n  f: |Int| -> Int !stdio\n}\nfn h(b: B) -> Str {\n  let _a = [1].map(b.f)\n  io.read_all()\n}\n", "B", "h(v)"),
    ] {
        let src = format!("use std.io\n{head}pub fn go(v: {param}) {{\n  with io = io.input(\"a\") {{\n    let _x = {given}\n  }}\n}}\nfn main() {{}}\n");
        let got = effects(&dir, "p.sq", &src);
        assert!(got.contains("E0440"), "{got}\n{src}");
    }
    // Outside the block the same function reads the program's input.
    let src = "use std.io\nfn h() -> Str {\n  io.read_all()\n}\nfn main() {\n  with io = io.input(\"a\") {\n    let _x = h()\n  }\n  let _y = h()\n}\n";
    assert_eq!(effects(&dir, "p.sq", src).trim(), "main: stdio");
}
