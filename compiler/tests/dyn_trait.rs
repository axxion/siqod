//! `dyn Trait` (6.3b4a): a value of a type that implements a trait is made a `dyn Trait` with `x.to[dyn Trait]()`, and a call
//! on it goes to the method of the type it was made from. A `dyn` is a closed enum over the types that were made one (the
//! program is whole and every generic is instantiated), so the interpreter, native code, wasm and the other targets run
//! the same lowered program. The programs are in `tests/lib` (the interpreter, native, wasm, linux-arm64, linux-riscv64 and
//! macOS suites run them too); here each must print its `.out` on every backend, and the diagnostics have their rules.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// The command that runs a wasm module (the module's path follows it), if there is one.
fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

const PROGRAMS: &[(&str, &str, &str)] = &[
    ("dyn_shapes", include_str!("lib/dyn_shapes.sq"), include_str!("lib/dyn_shapes.out")),
    ("dyn_plugins", include_str!("lib/dyn_plugins.sq"), include_str!("lib/dyn_plugins.out")),
    ("dyn_tasks", include_str!("lib/dyn_tasks.sq"), include_str!("lib/dyn_tasks.out")),
    ("dyn_chain", include_str!("lib/dyn_chain.sq"), include_str!("lib/dyn_chain.out")),
    ("dyn_upcast", include_str!("lib/dyn_upcast.sq"), include_str!("lib/dyn_upcast.out")),
    ("dyn_components", include_str!("lib/dyn_components.sq"), include_str!("lib/dyn_components.out")),
    ("dyn_threads", include_str!("lib/dyn_threads.sq"), include_str!("lib/dyn_threads.out")),
    ("dyn_empty", include_str!("lib/dyn_empty.sq"), include_str!("lib/dyn_empty.out")),
    ("dyn_collections", include_str!("lib/dyn_collections.sq"), include_str!("lib/dyn_collections.out")),
    ("dyn_generic", include_str!("lib/dyn_generic.sq"), include_str!("lib/dyn_generic.out")),
    ("dyn_generic_more", include_str!("lib/dyn_generic_more.sq"), include_str!("lib/dyn_generic_more.out")),
    ("dyn_compare", include_str!("lib/dyn_compare.sq"), include_str!("lib/dyn_compare.out")),
    ("dyn_both", include_str!("lib/dyn_both.sq"), include_str!("lib/dyn_both.out")),
    ("dyn_compare_impls", include_str!("lib/dyn_compare_impls.sq"), include_str!("lib/dyn_compare_impls.out")),
    ("dyn_traits_mix", include_str!("lib/dyn_traits_mix.sq"), include_str!("lib/dyn_traits_mix.out")),
];

/// Every program prints its recorded output on the interpreter (optimized or not), natively (optimized or not, with the
/// leak check and the SIR verifier, on 1, 2 and 8 threads) and on wasm.
#[test]
fn dyn_programs_print_the_same_on_every_backend() {
    let wasm = wasm_runtime();
    for (name, src, want) in PROGRAMS {
        let (src, want) = (lf(src), lf(want));
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter");
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &["--no-opt"]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter --no-opt");
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            for threads in ["1", "2", "8"] {
                let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
                assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name} {flags:?} threads={threads}");
                assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name} {flags:?} threads={threads}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
        if let Some(cmd) = &wasm {
            let bytes = common::build_target(&format!("{name}.sq"), &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let dir = common::scratch(&format!("dyn-{name}-wasm"));
            let path = dir.join(format!("{name}.wasm"));
            std::fs::write(&path, &bytes).unwrap();
            let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name}: wasm: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}

/// The program that made a `dyn` of an `impl` that a generic function reaches only when it is instantiated: the set of types
/// of the `dyn` is found by lowering, not by reading the program.
#[test]
fn a_dyn_made_in_a_generic_function_has_every_type_it_is_instantiated_with() {
    let src = "trait Tag {\n    fn tag(self) -> Str\n}\nstruct A {}\nstruct B {}\nstruct Wrap[T] { inner: T }\nimpl Tag for A {\n    fn tag(self) -> Str { \"a\" }\n}\nimpl Tag for B {\n    fn tag(self) -> Str { \"b\" }\n}\nimpl[T: Tag] Tag for Wrap[T] {\n    fn tag(self) -> Str { \"w\" + self.inner.tag() }\n}\nfn boxed[T: Tag + Send](x: T) -> dyn Tag {\n    x.to[dyn Tag]()\n}\nfn twice[T: Tag + Send](x: T) -> dyn Tag {\n    boxed(Wrap { inner: x })\n}\nfn main() {\n    let xs: List[dyn Tag] = [boxed(A {}), twice(B {}), twice(twice(A {}))]\n    for x in xs {\n        print(x.tag())\n    }\n}\n";
    let want = "a\nwb\nwwa\n";
    assert_eq!(lf(&common::interp_named("generic_dyn.sq", src, &[], &[]).unwrap()), want);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("generic-dyn", src, &["--check-leaks"]).unwrap();
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want);
    }
}

/// `comptime` runs the lowered program on the SIR interpreter: a `dyn` works there as everywhere.
#[test]
fn a_dyn_is_evaluated_at_compile_time() {
    let src = "trait V {\n    fn v(self) -> Int\n}\nstruct A { n: Int }\nstruct B { n: Int }\nimpl V for A {\n    fn v(self) -> Int { self.n }\n}\nimpl V for B {\n    fn v(self) -> Int { self.n * 2 }\n}\nfn sum() -> Int {\n    let xs: List[dyn V] = [A { n: 3 }.to[dyn V](), B { n: 4 }.to[dyn V]()]\n    xs.fold(0, |t, x| t + x.v())\n}\nconst TOTAL: Int = comptime sum()\nfn main() {\n    print(\"{TOTAL}\")\n}\n";
    assert_eq!(lf(&common::interp_named("comptime_dyn.sq", src, &[], &[]).unwrap()), "11\n");
}

/// A `dyn` is `Show` through a supertrait, copies with `clone`, and is not `Eq`, `Hash` or `Json`.
#[test]
fn what_a_dyn_implements_follows_its_trait() {
    let ok = "trait N: Show {\n    fn n(self) -> Int\n}\nstruct A {}\nimpl Show for A {\n    fn show(self) -> Str { \"A!\" }\n}\nimpl N for A {\n    fn n(self) -> Int { 1 }\n}\n@derive(Show, Clone)\nstruct H { d: dyn N }\nfn main() {\n    let h = H { d: A {}.to[dyn N]() }\n    let c = h.clone()\n    print(\"{h} {c.d.n()}\")\n}\n";
    assert_eq!(lf(&common::interp_named("dyn_show.sq", ok, &[], &[]).unwrap()), "H { d: A! } 1\n");
    let eq = "trait N {\n    fn n(self) -> Int\n}\nstruct A {}\nimpl N for A {\n    fn n(self) -> Int { 1 }\n}\n@derive(Eq)\nstruct H { d: dyn N }\nfn main() {\n    print(1)\n}\n";
    assert_eq!(common::codes(eq), vec!["E0428".to_string()]);
}

/// The fix of `E0301` (a trait written as a type) and the fix of `E0400` that follows it are exact: `siq fix --all` makes the
/// program of someone who wrote `Area` where `dyn Area` is meant compile and run.
#[test]
fn siq_fix_turns_a_trait_used_as_a_type_into_a_working_dyn() {
    let src = "trait Area {\n    fn area(self) -> Int\n}\n\nstruct Sq { s: Int }\n\nimpl Area for Sq {\n    fn area(self) -> Int { self.s * self.s }\n}\n\nfn f(a: Area) -> Int {\n    a.area()\n}\n\nfn main() {\n    let shapes: List[Area] = [Sq { s: 2 }, Sq { s: 3 }]\n    print(\"{f(Sq { s: 4 })} {shapes.len()}\")\n    let x: dyn Area = Sq { s: 1 }\n    print(\"{x.area()}\")\n}\n";
    let dir = common::program("fix_dyn.sq", src);
    let fixed = common::siq_in(&dir, &["fix", "--all", "fix_dyn.sq"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    let after = std::fs::read_to_string(dir.join("fix_dyn.sq")).unwrap();
    assert!(after.contains("List[dyn Area]") && after.contains(".to[dyn Area]()"), "{after}");
    let ran = common::siq_in(&dir, &["run", "fix_dyn.sq"]);
    assert_eq!((ran.status, lf(&ran.stdout).as_str()), (0, "16 2\n1\n"), "{}", ran.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A trait of another module is a `dyn` too (`dyn shapes.Area`), and an `impl` of it in a third module adds its type.
#[test]
fn a_dyn_of_a_trait_of_another_module_works_in_a_package() {
    let shapes = "pub trait Area {\n    fn area(self) -> Int\n    fn label(self) -> Str {\n        \"shape\"\n    }\n}\n\npub struct Sq {\n    pub s: Int\n}\n\nimpl Area for Sq {\n    fn area(self) -> Int {\n        self.s * self.s\n    }\n}\n\npub fn make(n: Int) -> dyn Area {\n    Sq { s: n }.to[dyn Area]()\n}\n";
    let main = "use std.io\nuse pkg.shapes\n\nstruct Tri {\n    b: Int\n    h: Int\n}\n\nimpl shapes.Area for Tri {\n    fn area(self) -> Int {\n        self.b * self.h / 2\n    }\n    fn label(self) -> Str {\n        \"tri\"\n    }\n}\n\nfn total(xs: List[dyn shapes.Area]) -> Int {\n    var t = 0\n    for x in xs {\n        t += x.area()\n    }\n    t\n}\n\npub fn main() !io {\n    let xs: List[dyn shapes.Area] = [shapes.make(3), Tri { b: 4, h: 5 }.to[dyn shapes.Area](), shapes.Sq { s: 2 }.to[dyn shapes.Area]()]\n    io.print(\"{total(xs)}\")\n    for x in xs {\n        io.print(x.label())\n    }\n}\n";
    let dir = common::scratch("dyn-package");
    assert!(common::siq_in(&dir, &["new", "app"]).status == 0);
    let pkg = dir.join("app");
    std::fs::write(pkg.join("src/main.sq"), main).unwrap();
    std::fs::write(pkg.join("src/shapes.sq"), shapes).unwrap();
    let ran = common::siq_in(&pkg, &["run"]);
    assert_eq!((ran.status, lf(&ran.stdout).as_str()), (0, "23\nshape\ntri\nshape\n"), "{}", ran.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `dyn A + B` and `dyn Get[Int]` of traits of another module (and of an argument of another module): the names of the traits
/// and of their arguments keep their modules, two `P` of two modules are two instances.
#[test]
fn dyn_of_two_traits_and_of_a_generic_trait_work_across_modules() {
    let shapes = "pub trait Area {\n    fn area(self) -> Int\n}\n\npub trait Named {\n    fn name(self) -> Str\n}\n\npub trait Get[A] {\n    fn get(self) -> A\n    fn twice(self) -> Str { \"twice\" }\n}\n\npub struct P {\n    pub x: Int\n}\n\npub struct Sq {\n    pub s: Int\n}\n\nimpl Area for Sq {\n    fn area(self) -> Int {\n        self.s * self.s\n    }\n}\n\nimpl Named for Sq {\n    fn name(self) -> Str {\n        \"sq\"\n    }\n}\n\nimpl Get[P] for Sq {\n    fn get(self) -> P {\n        P { x: self.s }\n    }\n}\n\npub fn make(n: Int) -> dyn Area + Named {\n    Sq { s: n }.to[dyn Area + Named]()\n}\n";
    let main = "use std.io\nuse pkg.shapes\n\nstruct Tri {\n    b: Int\n}\n\nstruct P {\n    x: Int\n}\n\nstruct Tri2 {\n    b: Int\n}\n\nimpl shapes.Area for Tri {\n    fn area(self) -> Int {\n        self.b * 2\n    }\n}\n\nimpl shapes.Named for Tri {\n    fn name(self) -> Str {\n        \"tri\"\n    }\n}\n\nimpl shapes.Get[P] for Tri {\n    fn get(self) -> P {\n        P { x: 100 }\n    }\n}\n\nimpl shapes.Get[shapes.P] for Tri2 {\n    fn get(self) -> shapes.P {\n        shapes.P { x: 7 }\n    }\n}\n\npub fn main() !io {\n    let xs: List[dyn shapes.Area + shapes.Named] = [shapes.make(3), Tri { b: 4 }.to[dyn shapes.Named + shapes.Area]()]\n    for x in xs {\n        io.print(\"{x.name()} {x.area()}\")\n    }\n    let g = shapes.Sq { s: 5 }.to[dyn shapes.Get[shapes.P]]()\n    io.print(\"{g.get().x} {g.twice()}\")\n    let h = Tri { b: 1 }.to[dyn shapes.Get[P]]()\n    io.print(\"{h.get().x}\")\n    let k = Tri2 { b: 1 }.to[dyn shapes.Get[shapes.P]]()\n    io.print(\"{k.get().x}\")\n    let u = xs[0].to[dyn shapes.Area]()\n    io.print(\"{u.area()}\")\n}\n";
    let dir = common::scratch("dyn-package-generic");
    assert!(common::siq_in(&dir, &["new", "app"]).status == 0);
    let pkg = dir.join("app");
    std::fs::write(pkg.join("src/main.sq"), main).unwrap();
    std::fs::write(pkg.join("src/shapes.sq"), shapes).unwrap();
    let ran = common::siq_in(&pkg, &["run"]);
    assert_eq!((ran.status, lf(&ran.stdout).as_str()), (0, "sq 9\ntri 8\n5 twice\n100\n7\n9\n"), "{}", ran.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fix of `E0400` for a `dyn A + B` and a `dyn Get[Int]` writes the conversion with the type as it is written.
#[test]
fn siq_fix_makes_a_dyn_of_two_traits_and_of_a_generic_trait() {
    let src = "trait A {\n    fn a(self) -> Int\n}\n\ntrait B {\n    fn b(self) -> Int\n}\n\ntrait Get[T] {\n    fn get(self) -> T\n}\n\nstruct X { v: Int }\n\nimpl A for X {\n    fn a(self) -> Int { self.v }\n}\n\nimpl B for X {\n    fn b(self) -> Int { self.v * 2 }\n}\n\nimpl Get[Int] for X {\n    fn get(self) -> Int { self.v }\n}\n\nfn f(x: dyn A + B) -> Int {\n    x.a() + x.b()\n}\n\nfn main() {\n    let g: dyn Get[Int] = X { v: 4 }\n    let xs: List[dyn A + B] = [X { v: 1 }, X { v: 2 }]\n    print(\"{g.get()} {xs.len()} {f(X { v: 5 })}\")\n}\n";
    let dir = common::program("fix_dyn_more.sq", src);
    let fixed = common::siq_in(&dir, &["fix", "--all", "fix_dyn_more.sq"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    let after = std::fs::read_to_string(dir.join("fix_dyn_more.sq")).unwrap();
    assert!(after.contains(".to[dyn A + B]()") && after.contains(".to[dyn Get[Int]]()"), "{after}");
    let ran = common::siq_in(&dir, &["run", "fix_dyn_more.sq"]);
    assert_eq!((ran.status, lf(&ran.stdout).as_str()), (0, "4 2 15\n"), "{}", ran.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rules of design 3.6 for what a `dyn` can be made of, as error codes (the messages are recorded in `tests/expect`).
#[test]
fn a_trait_that_cannot_be_a_dyn_says_why() {
    let cases: &[(&str, &str, &str)] = &[
        ("E0502", "trait G[A] {\n    fn get(self) -> A\n}\nfn f[T](x: dyn G[T]) {}\nfn main() {}\n", "generic trait with a parameter as argument"),
        ("E0502", "trait G[A] {\n    fn get(self) -> A\n}\ntrait H: G[Int] {\n    fn n(self) -> Int\n}\nfn f(x: dyn H) {}\nfn main() {}\n", "generic supertrait"),
        ("E0300", "trait G[A] {\n    fn get(self) -> A\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "generic trait without arguments"),
        ("E0502", "trait G {\n    fn m[U](self, u: U) -> Int\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "generic method"),
        ("E0503", "trait G {\n    fn make() -> Int\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "no self"),
        ("E0504", "trait G {\n    fn cp(self) -> Self\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "Self in the result"),
        ("E0504", "trait G {\n    fn eq2(self, o: Self) -> Bool\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "Self in a parameter"),
        ("E0505", "trait G: Clone {\n    fn n(self) -> Int\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "Clone as supertrait"),
        ("E0506", "trait G {\n    fn n(self) -> Int\n}\nstruct S {}\nfn main() {\n    let _d = S {}.to[dyn G]()\n}\n", "no impl"),
        ("E0506", "trait G[A] {\n    fn get(self) -> A\n}\nstruct S {}\nimpl G[Str] for S {\n    fn get(self) -> Str { \"s\" }\n}\nfn main() {\n    let _d = S {}.to[dyn G[Int]]()\n}\n", "the trait of another instance"),
        ("E0507", "trait G[A] {\n    fn get(self) -> A\n}\nfn f(x: dyn G[Int]) -> dyn G[Str] {\n    x.to[dyn G[Str]]()\n}\nfn main() {}\n", "another instance is not a supertrait"),
        ("E0428", "trait G: Eq {\n    fn n(self) -> Int\n}\ntrait H {\n    fn n(self) -> Int\n}\nfn f(a: dyn H, b: dyn H) -> Bool {\n    a == b\n}\nfn main() {}\n", "== needs Eq in the trait"),
        ("E0505", "trait G: Json {\n    fn n(self) -> Int\n}\nfn f(x: dyn G) {}\nfn main() {}\n", "Json as supertrait"),
        ("E0507", "trait G {\n    fn n(self) -> Int\n}\ntrait H {\n    fn k(self) -> Int\n}\nfn f(x: dyn G) -> dyn H {\n    x.to[dyn H]()\n}\nfn main() {}\n", "no supertrait"),
        ("E0509", "trait G {\n    fn n(self) -> Int\n}\nfn f[T: G](x: T) -> dyn G {\n    x.to[dyn G]()\n}\nfn main() {}\n", "T is not Send"),
        ("E0400", "trait G {\n    fn n(self) -> Int\n}\nstruct S {}\nimpl G for S {\n    fn n(self) -> Int { 1 }\n}\nfn main() {\n    let _d: dyn G = S {}\n}\n", "not implicit"),
    ];
    for (code, src, what) in cases {
        let found = common::codes(src);
        assert!(found.contains(&code.to_string()), "{what}: wanted {code}, got {found:?}");
    }
}
