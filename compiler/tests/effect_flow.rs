//! What a value performs is charged where it goes, however it gets there: through a local, a branch, a field, a `with` block, an operator, a `dyn` or a
//! dependency. The core of the effect check (`selfhost/src/core_*.sq`) leaves out variables and branches that no check reads; none of these may be among them.

mod common;

/// The findings (`LINE:COL CODE`) of `siq check --brief` on `file`, in order.
fn findings(dir: &std::path::Path, file: &str) -> Vec<String> {
    let o = common::siq_in(dir, &["check", "--brief", file]);
    let text = o.stdout + &o.stderr;
    assert!(!text.lines().any(|l| l.starts_with("error: ")), "`siq check {file}` did not check:\n{text}");
    let mut found: Vec<(u32, u32, String)> = text
        .lines()
        .filter_map(|l| {
            let (place, rest) = l.split_once(' ')?;
            let code = rest.split(' ').next()?;
            let mut at = place.rsplit(':');
            let (col, line) = (at.next()?.parse().ok()?, at.next()?.parse().ok()?);
            Some((line, col, code.to_string()))
        })
        .collect();
    found.sort();
    found.iter().map(|(line, col, code)| format!("{line}:{col} {code}")).collect()
}

/// Programs whose function values pass through something on their way, and every finding of each.
const PASSED_ON: &[(&str, &str, &[&str])] = &[
    (
        "a_method_value_under_a_fake",
        r#"use std.fs

struct Box {
    name: Str
}

impl Box {
    fn written(self) -> Bool !fs {
        fs.exists(self.name)
    }
}

fn main() {
    let b = Box { name: "n" }
    var g: || -> Bool = || false
    with fs = fs.memory() {
        g = b.written
    }
    print(g())
}
"#,
        &["17:13 W0019", "17:15 E0425"],
    ),
    (
        "a_local",
        r#"use std.fs

fn make() -> || -> Bool !fs {
    || fs.exists("x")
}

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

pub fn caller() -> Bool {
    let g = make()
    apply(g)
}

fn main() {
    print(caller())
}
"#,
        &["13:11 E0440"],
    ),
    (
        "an_if",
        r#"use std.fs

fn make() -> || -> Bool !fs {
    || fs.exists("x")
}

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

pub fn caller(c: Bool) -> Bool {
    apply(if c { make() } else { make() })
}

fn main() {
    print(caller(true))
}
"#,
        &["12:11 E0440"],
    ),
    (
        "a_match",
        r#"use std.fs

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

fn disk() -> Bool !fs {
    fs.exists("x")
}

pub fn caller(c: Bool) -> Bool {
    let g = match c {
        true => disk,
        false => disk,
    }
    apply(g)
}

fn main() {
    print(caller(true))
}
"#,
        &["13:17 E0440"],
    ),
    (
        "a_local_spawned",
        r#"use std.task

fn main() {
    let f = || {
        task.yield_now()
        1
    }
    let t = task.spawn_thread(f)
    print(t.join())
}
"#,
        &["5:9 E0488"],
    ),
    (
        "a_result_spawned",
        r#"use std.task

fn waits() -> Int !async {
    task.yield_now()
    1
}

fn main() {
    let make = || waits
    let t = task.spawn_thread(make())
    print(t.join())
}
"#,
        &["10:31 E0488"],
    ),
    (
        "an_invariant",
        r#"use std.fs

fn holds(f: || -> Bool) -> Bool {
    f()
}

struct Named {
    name: Str
    invariant holds(|| fs.exists("x"))
}

fn main() {
    print(Named { name: "a" }.name)
}
"#,
        &["9:24 E0442"],
    ),
    (
        "a_local_from_a_field",
        r#"use std.fs

struct Holder {
    run: || -> Bool !fs
}

fn disk() -> Bool !fs {
    fs.exists("x")
}

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

pub fn caller() -> Bool {
    let h = Holder { run: disk }
    let r = h.run
    apply(r)
}

fn main() {
    print(caller())
}
"#,
        &["16:27 E0440"],
    ),
    (
        "helpers_that_read",
        r#"use std.fs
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

fn main() {
    var f: || -> Str = || ""
    var g: || -> Bool = || false
    let b = Box { name: "n" }
    with io = io.input("x\n") {
        f = || helper()
    }
    with io = io.input("x\n") {
        f = || deeper()
    }
    with io = io.input("x\n") {
        f = || b.read_it()
    }
    with io = io.input("x\n") {
        f = b.read_it
    }
    with io = io.input("x\n") {
        f = || own_fake()
    }
    with fs = fs.memory() {
        g = b.exists
    }
    with fs = fs.memory() {
        g = b.written
    }
    print(f())
    print(g())
}
"#,
        &["41:13 W0019", "44:13 W0019", "47:13 W0019", "50:13 W0019", "50:15 E0425", "56:13 W0019", "56:15 E0425", "59:13 W0019", "59:15 E0425"],
    ),
];

#[test]
fn a_function_value_is_followed_where_it_is_passed_on() {
    for (name, src, want) in PASSED_ON {
        let file = format!("{name}.sq");
        assert_eq!(findings(&common::program(&file, src), &file), *want, "{name}");
    }
}

/// An element of a list written in place is one of those written.
#[test]
fn an_element_of_a_written_list_is_one_of_those_written() {
    let src = "fn run(f: || -> () !fs) !fs {\n    f()\n}\n\nfn main() {\n    run([|| {\n        let _p = fs.exists(\"x\")\n    }][0])\n}\n";
    let dir = common::program("element.sq", src);
    assert_eq!(findings(&dir, "element.sq"), Vec::<String>::new());
}

/// A half of `fs` granted to a dependency: a closure it returns, and a method of its trait whose `impl` is the program's.
#[test]
fn the_effect_check_holds_a_dependency_to_its_half_of_fs() {
    let trait_ = "pub trait Wipe {\n    fn wipe(self) !fs\n}\n\n";
    let own = "use dep\nuse std.fs\n\nstruct W {}\n\nimpl dep.Wipe for W {\n    fn wipe(self) !fs {\n        let _ = fs.remove(\"a\")\n    }\n}\n\nfn main() {\n    dep.go(W{})\n}\n";
    for (name, lib, main) in [
        ("closure", "use std.fs\n\npub fn go() -> (|| -> () !fs) {\n    || {\n        let _ = fs.remove(\"a\")\n    }\n}\n".to_string(), "use dep\n\nfn main() {\n    dep.go()()\n}\n"),
        ("generic", format!("{trait_}pub fn go[T: Wipe](w: T) !fs {{\n    w.wipe()\n}}\n"), own),
    ] {
        let dir = common::scratch(&format!("half-fs-{name}"));
        for d in ["app/src", "dep/src"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let head = |n: &str| format!("[package]\nname = \"{n}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n");
        std::fs::write(dir.join("app/siq.toml"), format!("{}\n[caps]\nallow = [\"io\"]\n\n[deps]\ndep = {{ path = \"../dep\", caps = [\"fs:read\"] }}\n", head("app"))).unwrap();
        std::fs::write(dir.join("dep/siq.toml"), head("dep")).unwrap();
        std::fs::write(dir.join("dep/src/lib.sq"), lib).unwrap();
        std::fs::write(dir.join("app/src/main.sq"), main).unwrap();
        let o = common::siq_in(&dir, &["check", "--brief", "app"]);
        assert!(o.status != 0 && (o.stdout.clone() + &o.stderr).contains("E0214"), "{name}: {}{}", o.stdout, o.stderr);
    }
}

/// Values that are made by a `with` block or an operator and go into a function type that lists its effects, `comptime` in a
/// test and a waiting closure in a test.
#[test]
fn values_that_blocks_and_operators_make_are_judged() {
    let head = r#"use std.fs
use std.http
use std.net
use std.task

fn wrap[e](f: || -> () !e) -> (|| -> () !e) {
    f
}

fn hidden() {
    let _p = net.connect("127.0.0.1", 1)
}

fn all() -> List[|| -> ()] {
    [hidden]
}

fn count() -> Int {
    rand.int(1, 6)
}

fn pause() {
    task.sleep(1)
}

"#;
    let cases = [
        ("of_a_block", "E0488", "fn t() -> || -> () !fs {\n    let g = with net = net.fake([]) {\n        wrap(hidden)\n    }\n    g\n}\n\nfn main() {\n    t()()\n}\n"),
        ("of_a_sum", "E0488", "fn t() -> List[|| -> () !fs] {\n    let g = [hidden] + all()\n    g\n}\n\nfn main() {\n    print(t().len())\n}\n"),
        ("of_a_product", "E0488", "fn t() -> List[|| -> () !fs] {\n    all() * 2\n}\n\nfn main() {\n    print(t().len())\n}\n"),
        ("of_a_tuple", "E0488", "fn t(f: || -> () !fs) !fs {\n    f()\n}\n\nfn main() {\n    var f = || {}\n    var n = 0\n    (f, n) = (hidden, 1)\n    t(f)\n    print(n)\n}\n"),
        ("comptime_in_a_returned_closure", "E0443", "fn t() -> || -> Int !fs {\n    || comptime count()\n}\n\nfn main() {\n    print(t()())\n}\n"),
        ("comptime_in_a_test", "E0443", "fn main() {\n    print(count())\n}\n\ntest \"t\" {\n    let x = comptime count()\n    assert x > 0\n}\n"),
        (
            "a_wait_in_a_test",
            "E0485",
            "fn main() {\n    pause()\n}\n\ntest \"t\" {\n    var n = 0\n    match http.listen(\"127.0.0.1\", 0) {\n        ok(server) => {\n            let _ = server.serve(|req| {\n                n += 1\n                pause()\n                http.reply(200, req.path)\n            })\n        }\n        err(_) => {}\n    }\n    assert n == 0\n}\n",
        ),
    ];
    for (name, code, body) in cases {
        let file = format!("{name}.sq");
        let dir = common::program(&file, &format!("{head}{body}"));
        let found = findings(&dir, &file);
        assert!(found.iter().any(|l| l.ends_with(code)), "{name}: {found:?}");
    }
}

/// A function value that reaches the real system is not answered by the `with` block it is called in, wherever it was made (O6): `main` is charged for it, and
/// for the same program with a value that the replacement answers it is not.
#[test]
fn a_function_value_that_no_replacement_answers_is_charged() {
    let head = "use std.fs\nuse std.net\n\ntrait R {\n    fn rd(self, p: Str) -> Str !fs\n}\n\nstruct A {\n    v: Int\n}\n\nimpl R for A {\n    fn rd(self, p: Str) -> Str !fs {\n        READ\n    }\n}\n\n\
        struct Box {\n    f: |Str| -> Str !fs\n}\n\nimpl Box {\n    fn go(self, p: Str) -> Str !fs {\n        (self.f)(p)\n    }\n}\n\n\
        fn apply(f: |Str| -> Str !fs, p: Str) -> Str !fs {\n    f(p)\n}\n\nfn each[e](h: |Str| -> Str !e, p: Str) -> Str !e {\n    h(p)\n}\n\n\
        fn keep(r: dyn R) -> |Str| -> Str !fs {\n    |p| r.rd(p)\n}\n\nfn mk() -> |Str| -> Str !fs {\n    |p| READ\n}\n\nfn named(p: Str) -> Str !fs {\n    READ\n}\n\nfn mk2() -> |Str| -> Str !fs {\n    named\n}\n\n";
    let bodies = [
        "let f = mk()\n        print(f(\"x\"))",
        "print(mk2()(\"x\"))",
        "print(apply(mk(), \"x\"))",
        "print(each(mk2(), \"x\"))",
        "print([\"x\"].map(mk())[0])",
        "let l = [mk()]\n        print(l[0](\"x\"))",
        "print(Box { f: mk() }.go(\"x\"))",
        "let b = Box { f: mk() }\n        print((b.f)(\"x\"))",
        "let a: dyn R = A { v: 1 }.to[dyn R]()\n        print(a.rd(\"x\"))",
        "let a: dyn R = A { v: 1 }.to[dyn R]()\n        print(apply(keep(a), \"x\"))",
    ];
    for (read, charged) in [("net.sys_file(p).1", true), ("fs.read_text(p).unwrap_or(p)", false)] {
        for (k, body) in bodies.iter().enumerate() {
            let src = format!("{}fn main() {{\n    with fs = fs.memory() {{\n        {body}\n    }}\n}}\n", head.replace("READ", read));
            let name = format!("{}{k}", if charged { "raw" } else { "faked" });
            let file = format!("{name}.sq");
            let dir = common::program(&file, &src);
            let o = common::siq_in(&dir, &["check", "--effects", &file]);
            assert_eq!(o.status, 0, "{src}\n{}{}", o.stdout, o.stderr);
            assert_eq!(o.stdout.split([' ', '\n']).any(|w| w == "fs"), charged, "{src}\n{}", o.stdout);
        }
    }
}

/// A wait inside a private function that writes no effects is `!async` of whoever calls it, through any number of calls, a method and a cycle, and inside a `with`
/// block that replaces something else.
#[test]
fn a_wait_of_a_private_function_is_charged_to_its_callers() {
    let head = "use std.fs\nuse std.task\n\nstruct S {\n    n: Int\n}\n\nimpl S {\n    fn m(self) {\n        pause()\n    }\n}\n\nfn pause() {\n    task.sleep(1)\n}\n\nfn deeper() {\n    pause()\n}\n\nfn ping(n: Int) {\n    if n > 0 {\n        pong(n - 1)\n    }\n}\n\nfn pong(n: Int) {\n    pause()\n    ping(n)\n}\n\nfn still(n: Int) -> Int {\n    n + 1\n}\n\n";
    for (k, (call, waits)) in [("pause()", true), ("deeper()", true), ("S { n: 1 }.m()", true), ("ping(2)", true), ("with fs = fs.memory() {\n        deeper()\n    }", true), ("let _ = still(1)", false)].into_iter().enumerate() {
        let file = format!("wait{k}.sq");
        let dir = common::program(&file, &format!("{head}fn main() {{\n    {call}\n}}\n"));
        let o = common::siq_in(&dir, &["check", "--effects", &file]);
        assert_eq!((o.status, o.stdout.trim()), (0, if waits { "main: async" } else { "main: none" }), "{call}\n{}", o.stderr);
    }
}
