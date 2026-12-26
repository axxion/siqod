//! The checks of what goes to another task (`E0466`), of what leaves its scope (`E0540`) and of a sleep that holds up others (`W0025`) follow a
//! call of a function value, of a trait's method (`dyn`, a generic parameter) and what a function leaves in a `mut` parameter.
mod common;

fn all(code: &str, cases: &[(&str, &str)]) {
    for (what, src) in cases {
        let found = common::codes(src);
        assert!(found.iter().any(|c| c == code), "{what}: {found:?}\n{src}");
    }
}

#[test]
fn what_is_not_send_is_followed_through_function_values_traits_and_mut_parameters() {
    all("E0466", &[
        ("a closure in a local", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn main() {
    let g = |f: || -> Int| go(f)
    print(g(mk()))
}
"#),
        ("a function in a local", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn main() {
    let g = go
    print(g(mk()))
}
"#),
        ("a function given to a function", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn ap(g: |(|| -> Int)| -> Int, f: || -> Int) -> Int { g(f) }
fn main() {
    print(ap(go, mk()))
}
"#),
        ("a closure given to a function", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn ap(g: |(|| -> Int)| -> Int, f: || -> Int) -> Int { g(f) }
fn main() {
    print(ap(|f| go(f), mk()))
}
"#),
        ("a closure given to a method of a list", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn main() {
    let xs = [mk()]
    print(xs.map(|f| go(f)).len())
}
"#),
        ("a function given to a method of a list", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn main() {
    let xs = [mk()]
    print(xs.map(go).len())
}
"#),
        ("a closure in a field", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
struct K { g: |(|| -> Int)| -> Int }
fn main() {
    let k = K { g: |f| go(f) }
    print((k.g)(mk()))
}
"#),
        ("a closure that a function returned", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn maker() -> |(|| -> Int)| -> Int { |f| go(f) }
fn main() {
    let g = maker()
    print(g(mk()))
}
"#),
        ("the value is made in the function that calls", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn ap(g: |(|| -> Int)| -> Int) -> Int { g(mk()) }
fn main() {
    print(ap(|f| go(f)))
}
"#),
        ("a method of a `dyn` value", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
trait Runner {
    fn run(self, f: || -> Int) -> Int !async
}
struct A { n: Int }
impl Runner for A {
    fn run(self, f: || -> Int) -> Int !async { f() + self.n }
}
struct B { n: Int }
impl Runner for B {
    fn run(self, f: || -> Int) -> Int !async { go(f) + self.n }
}
fn main() {
    let r: dyn Runner = B { n: 1 }.to[dyn Runner]()
    print(r.run(mk()))
}
"#),
        ("a method of a generic parameter", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
trait Runner {
    fn run(self, f: || -> Int) -> Int !async
}
struct A { n: Int }
impl Runner for A {
    fn run(self, f: || -> Int) -> Int !async { f() + self.n }
}
struct B { n: Int }
impl Runner for B {
    fn run(self, f: || -> Int) -> Int !async { go(f) + self.n }
}
fn use_it[R: Runner](r: R) -> Int !async { r.run(mk()) }
fn main() {
    print(use_it(B { n: 1 }))
}
"#),
        ("a `mut` parameter", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn fill(mut xs: List[|| -> Int]) { xs.push(mk()) }
fn main() {
    var xs: List[|| -> Int] = []
    fill(mut xs)
    print(go(xs[0]))
}
"#),
        ("`mut self`", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
struct K { f: || -> Int }
impl K {
    fn fill(mut self) { self.f = mk() }
}
fn main() {
    var k = K { f: || 1 }
    k.fill()
    print(go(k.f))
}
"#),
        ("a `mut` parameter at a `return`", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn fill(mut xs: List[|| -> Int], b: Bool) {
    let was = xs
    xs = [mk()]
    if b { return }
    xs = was
}
fn main() {
    var xs: List[|| -> Int] = []
    fill(mut xs, true)
    print(go(xs[0]))
}
"#),
        ("a value that is not `Send` made a `dyn`", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
trait Job {
    fn job(self) -> Int !unsafe
}
struct Raw { p: Ptr[Int] }
impl Job for Raw {
    fn job(self) -> Int !unsafe { unsafe { self.p.read() } }
}
fn main() {
    let j = Raw { p: unsafe { Ptr.alloc(1) } }.to[dyn Job]()
    print(task.scope(|s| s.spawn(|| j.job()).join()))
}
"#),
        ("a value that a generic function gives to a task", r#"use std.task
fn run[T](x: T, f: |T| -> Int) -> Int {
    task.scope(|s| s.spawn(|| f(x)).join())
}
fn main() {
    let r: Ptr[Int] = unsafe { Ptr.alloc(1) }
    print(run(r, |p| unsafe { p.read() }))
}
"#),
    ]);
}

#[test]
fn what_belongs_to_a_scope_is_followed_through_function_values_and_traits() {
    all("E0540", &[
        ("a closure in a local", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
fn main() {
    let g = |f: || -> Int| later(f)
    task.scope(|s| {
        let h = s.spawn(|| 1)
        g(|| h.join())
    })
}
"#),
        ("a function in a local", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
fn main() {
    let g = later
    task.scope(|s| {
        let h = s.spawn(|| 1)
        g(|| h.join())
    })
}
"#),
        ("a function given to a function", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
fn ap(g: |(|| -> Int)| -> (), f: || -> Int) { g(f) }
fn main() {
    task.scope(|s| {
        let h = s.spawn(|| 1)
        ap(later, || h.join())
    })
}
"#),
        ("a closure given to a function", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
fn ap(g: |(|| -> Int)| -> (), f: || -> Int) { g(f) }
fn main() {
    task.scope(|s| {
        let h = s.spawn(|| 1)
        ap(|f| later(f), || h.join())
    })
}
"#),
        ("a method of a `dyn` value", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
trait Later {
    fn put(self, f: || -> Int) !async
}
struct L { n: Int }
impl Later for L {
    fn put(self, f: || -> Int) !async { later(f) }
}
fn main() {
    let r = L { n: 1 }.to[dyn Later]()
    task.scope(|s| {
        let h = s.spawn(|| 1)
        r.put(|| h.join())
    })
}
"#),
        ("a method of a generic parameter", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
trait Later {
    fn put(self, f: || -> Int) !async
}
struct L { n: Int }
impl Later for L {
    fn put(self, f: || -> Int) !async { later(f) }
}
fn give[R: Later](r: R, f: || -> Int) { r.put(f) }
fn main() {
    task.scope(|s| {
        let h = s.spawn(|| 1)
        give(L { n: 1 }, || h.join())
    })
}
"#),
    ]);
}

#[test]
fn a_sleep_is_followed_through_function_values_and_traits() {
    all("W0025", &[
        ("a closure in a local", r#"use std.task
use std.time
fn main() {
    let nap = || time.sleep(time.Duration.from_millis(1))
    task.scope(|s| {
        s.spawn(|| nap())
    })
}
"#),
        ("a function in a local", r#"use std.task
use std.time
fn doze() { time.sleep(time.Duration.from_millis(1)) }
fn main() {
    let nap = doze
    task.scope(|s| {
        s.spawn(|| nap())
    })
}
"#),
        ("a function given to `spawn`", r#"use std.task
use std.time
fn doze() { time.sleep(time.Duration.from_millis(1)) }
fn main() {
    task.scope(|s| {
        s.spawn(doze)
    })
}
"#),
        ("a method of a `dyn` value", r#"use std.task
use std.time
trait N {
    fn nap(self) !time
}
struct A { n: Int }
impl N for A {
    fn nap(self) !time { time.sleep(time.Duration.from_millis(1)) }
}
fn main() {
    let a = A { n: 1 }.to[dyn N]()
    task.scope(|s| {
        s.spawn(|| a.nap())
    })
}
"#),
    ]);
}

/// What stays on its task, or is `Send` when it goes, is accepted: a call of one closure is no call of what it captured, a trait is refused for what an
/// impl does, and a `mut` parameter holds what the function left there last.
#[test]
fn what_stays_on_its_task_is_accepted() {
    for (want, src) in [
        ("7\n2\n3\n", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn here(g: |(|| -> Int)| -> Int, f: || -> Int) -> Int { g(f) }
fn main() {
    print(here(|f| f(), mk()))
    print(go(|| here(|f| f(), || 2)))
    print(here(go, || 3))
}
"#),
        ("8\n6\n3\n", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
trait R {
    fn run(self, f: || -> Int) -> Int !unsafe
}
struct A { n: Int }
impl R for A {
    fn run(self, f: || -> Int) -> Int !unsafe { f() + self.n }
}
struct B { n: Int }
impl R for B {
    fn run(self, f: || -> Int) -> Int !unsafe { f() - self.n }
}
fn main() !unsafe !async !stdio {
    for r in [A { n: 1 }.to[dyn R](), B { n: 1 }.to[dyn R]()] {
        print(r.run(mk()))
    }
    let d = A { n: 2 }.to[dyn R]()
    print(task.scope(|s| s.spawn(|| d.run(|| 1)).join()))
}
"#),
        ("8\n7\n1\n", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn main() {
    let d = mk()
    let c = |x: Int| go(|| x) + d()
    print(c(1))
    let two = [|f: || -> Int| f(), |f: || -> Int| f() + 1]
    print((two[0])(d))
    print([d].map(|f| f()).len())
}
"#),
        ("6\n6\n", r#"use std.task
fn mk() -> || -> Int {
    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { p.write(7) }
    || unsafe { p.read() }
}
fn go(f: || -> Int) -> Int {
    task.scope(|s| s.spawn(f).join())
}
fn fill(mut xs: List[|| -> Int], f: || -> Int) {
    xs = [mk()]
    xs = [f]
}
fn main() {
    var xs = [mk()]
    fill(mut xs, || 6)
    print((xs[0])())
    var ys: List[|| -> Int] = []
    fill(mut ys, || 6)
    print(go(ys[0]))
}
"#),
        ("3\n2\n", r#"use std.task
fn run[T, U](x: T, f: |T| -> U) -> U { f(x) }
fn far[T: Send](x: T, f: |T| -> Int) -> Int {
    task.scope(|s| s.spawn(|| f(x)).join())
}
fn main() {
    let r: Ptr[Int] = unsafe { Ptr.alloc(1) }
    unsafe { r.write(3) }
    print(run(r, |p| unsafe { p.read() }))
    print(far([1, 2], |l| l.len()))
}
"#),
        ("1\n", r#"use std.task
fn later(f: || -> Int) {
    let _h = task.start(f)
}
fn ap(g: |(|| -> Int)| -> (), f: || -> Int) { g(f) }
fn main() {
    ap(later, || 4)
    task.scope(|s| {
        let h = s.spawn(|| 1)
        ap(|f| print(f()), || h.join())
        ap(later, || 5)
    })
}
"#),
    ] {
        assert_eq!(common::interp(src), Ok(want.to_string()), "{src}");
    }
}

/// A `break` before the sleep is a way past it as a `return` is: neither form of a retry is one that always sleeps.
#[test]
fn a_retry_that_breaks_and_one_that_returns_are_judged_alike() {
    for src in [
        r#"use std.task
use std.time
fn retry(f: || -> Bool) {
    for _i in 0..3 {
        if f() { break }
        time.sleep(time.Duration.from_millis(1))
    }
}
fn main() {
    task.scope(|s| {
        s.spawn(|| retry(|| true))
    })
}
"#,
        r#"use std.task
use std.time
fn retry(f: || -> Bool) {
    for _i in 0..3 {
        if f() { return }
        time.sleep(time.Duration.from_millis(1))
    }
}
fn main() {
    task.scope(|s| {
        s.spawn(|| retry(|| true))
    })
}
"#,
    ] {
        assert!(!common::codes(src).iter().any(|c| c == "W0025"), "{src}");
    }
}
