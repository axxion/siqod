//! Reference counting: programs built with `--check-leaks` must finish natively with every object released
//! (the runtime counts the live objects and fails the exit otherwise), and print what the interpreter prints.
//! (The Rust compiler checked the same programs on its interpreter with shadow counts.)

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

/// Build `main` with leak checks and run it; returns the printed output, which the interpreter must print too.
fn check(src: &'static str) -> String {
    let exe = common::build_exe("t", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
    assert_eq!(o.status.code(), Some(0), "{out}{err}");
    assert_eq!(common::interp(src).as_deref(), Ok(out.as_str()), "the interpreter prints something else");
    out
}

/// The program as `siq sir` prints it: after the optimizer, reference counting and the state machines.
fn sir(src: &str) -> String {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["sir", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}", o.stderr);
    o.stdout
}

#[test]
fn structs_and_copy_on_write() {
    let out = check("use std.io\nstruct P { x: Int, name: Str }\nstruct Pair { a: P, b: P }\nfn rename(own p: P, n: Str) -> P {\n    var q = p\n    q.name = n\n    q\n}\npub fn main() !io {\n    let p = P { x: 1, name: \"a\" }\n    var q = p\n    q.x = 2\n    let r = rename(own q, \"r\")\n    let pair = Pair { a: p, b: r }\n    var pair2 = pair\n    pair2.a.x = 99\n    io.print(\"{p.x} {r.name} {pair.a.x} {pair2.a.x} {pair2.b.name}\")\n}\n");
    assert_eq!(out, "1 r 1 99 r\n");
}

#[test]
fn enums_options_and_results() {
    let out = check("use std.io\nenum Shape {\n    Circle(Float)\n    Named { name: Str, sides: Int }\n}\nfn describe(s: Shape) -> Str {\n    match s {\n        Circle(r) => \"circle {r}\"\n        Named { name, sides } => \"{name}/{sides}\"\n    }\n}\nfn find(xs: List[Shape], k: Int) -> Opt[Shape] {\n    if k < xs.len() { some(xs[k]) } else { none }\n}\nfn parse(s: Str) -> Res[Int, Str] {\n    if s == \"1\" { ok(1) } else { err(\"bad {s}\") }\n}\nfn twice(s: Str) -> Res[Int, Str] {\n    let v = parse(s)?\n    ok(v * 2)\n}\npub fn main() !io {\n    let shapes = [Shape.Circle(1.5), Shape.Named { name: \"tri\", sides: 3 }]\n    let a = match find(shapes, 1) {\n        some(s) => describe(s)\n        none => \"none\"\n    }\n    let b = match find(shapes, 5) {\n        some(s) => describe(s)\n        none => \"none\"\n    }\n    let c = match twice(\"x\") {\n        ok(v) => \"ok {v}\"\n        err(e) => e\n    }\n    io.print(\"{a} {b} {c}\")\n}\n");
    assert_eq!(out, "tri/3 none bad x\n");
}

#[test]
fn closures_capture_by_value() {
    let out = check("use std.io\nstruct Box { v: Str }\nfn apply(f: |Int| -> Str, n: Int) -> Str {\n    f(n)\n}\npub fn main() !io {\n    let b = Box { v: \"k\" }\n    let tag = \"t\"\n    let f = |n| \"{b.v}{tag}{n}\"\n    let g = f\n    io.print(\"{apply(f, 1)} {apply(g, 2)}\")\n}\n");
    assert_eq!(out, "kt1 kt2\n");
}

#[test]
fn lists_loops_and_mutation() {
    let out = check("use std.io\nstruct Item { name: Str }\nfn total(xs: List[Int]) -> Int {\n    var s = 0\n    for x in xs {\n        s += x\n    }\n    s\n}\npub fn main() !io {\n    var xs = [3, 1, 2]\n    var items = [Item { name: \"a\" }]\n    var i = 0\n    while i < 3 {\n        xs.push(i * 10)\n        items.push(Item { name: \"n{i}\" })\n        i += 1\n    }\n    xs.sort()\n    let copy = xs\n    xs.push(100)\n    io.print(\"{total(xs)} {total(copy)} {items.len()} {items[3].name}\")\n}\n");
    assert_eq!(out, "136 36 4 n2\n");
}

#[test]
fn early_returns_branches_and_borrowed_params() {
    let out = check("use std.io\nstruct S { v: Str }\nfn pick(a: S, b: S, first: Bool) -> S {\n    if first {\n        return a\n    }\n    b\n}\nfn keep_first(own a: S, own b: S) -> S {\n    a\n}\nfn depth(n: Int, acc: List[Str]) -> Int {\n    if n == 0 {\n        return acc.len()\n    }\n    var next = acc\n    next.push(\"x\")\n    depth(n - 1, next)\n}\npub fn main() !io {\n    let a = S { v: \"a\" }\n    let b = S { v: \"b\" }\n    let c = pick(a, b, false)\n    let d = keep_first(own a, own b)\n    io.print(\"{c.v} {d.v} {depth(50, [])}\")\n}\n");
    assert_eq!(out, "b a 50\n");
}

#[test]
fn unused_values_and_tuples_are_released() {
    check("struct S { v: Str }\nfn make() -> S {\n    S { v: \"x\" }\n}\npub fn main() {\n    make()\n    let (a, b) = (make(), make())\n    let _t = (a, 1)\n    let _ = b\n    loop {\n        let _s = make()\n        break\n    }\n}\n");
}

/// The checker itself: memory that is never released (a C string without its `free`) fails the exit.
#[test]
fn checker_detects_a_leak() {
    let src = "pub fn main() !io !unsafe {\n    let _p = \"x\".to_c()\n    print(1)\n}\n";
    let exe = common::build_exe("t", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    assert_eq!((o.status.code(), common::text(&o.stdout)), (Some(102), "1\n".to_string()));
    assert!(common::text(&o.stderr).contains("memory leaked: objects are still alive at exit"), "{}", common::text(&o.stderr));
    // Released, nothing is left.
    let freed = "pub fn main() !io !unsafe {\n    let p = \"x\".to_c()\n    p.free()\n    print(1)\n}\n";
    let exe = common::build_exe("t", freed, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(common::run_exe(&exe, &[]).status.code(), Some(0));
}

/// `s.buf.emit(..)` with arguments that read `s`: the field is taken and put back (no copy of the buffer), with
/// the same result as copying, and a struct that is shared must still be copied.
#[test]
fn fields_updated_by_user_functions_are_taken_not_copied() {
    let src = "use std.io\nstruct Bag { bytes: List[Int] }\nimpl Bag {\n    fn put(mut self, b: Int) {\n        self.bytes.push(b)\n    }\n}\nstruct Gen { buf: Bag, base: Int, name: Str }\nimpl Gen {\n    fn offset(self, k: Int) -> Int {\n        self.base + k\n    }\n    fn step(mut self, k: Int) {\n        self.buf.put(self.offset(k))\n        self.buf.put(self.base)\n    }\n}\npub fn main() !io {\n    var g = Gen { buf: Bag { bytes: [] }, base: 10, name: \"g\" }\n    g.step(1)\n    let before = g\n    g.step(2)\n    io.print(\"{g.buf.bytes.len()} {before.buf.bytes.len()} {g.buf.bytes[2]} {before.name}\")\n}\n";
    let text = sir(src);
    let step = text.split("fn Gen.step").nth(1).unwrap().split("\nfn ").next().unwrap();
    assert!(step.matches("take_field").count() == 2 && step.matches("put_field").count() == 2, "{step}");
    let out = check(Box::leak(src.to_string().into_boxed_str()));
    assert_eq!(out, "4 2 12 g\n");
}

/// Functions that wait are state machines whose frames own what they keep across a wait: tasks,
/// channels, joins and failures release everything.
#[test]
fn tasks_as_state_machines() {
    let out = check("use std.io
use std.task
fn count(xs: List[Str], c: task.Channel[Str]) -> Int !async {
    var n = 0
    for x in xs {
        c.send(x)
        task.yield_now()
        n += x.len()
    }
    n
}
pub fn main() !io !async {
    let c: task.Channel[Str] = task.channel()
    let words = [\"ab\", \"cde\"]
    let total = task.scope(|s| {
        let h = s.spawn(|| count(words, c))
        let g = s.spawn(|| \"unjoined {words.len()}\")
        let _ignored = g
        var got: List[Str] = []
        for _i in 0..2 {
            got.push(c.recv().unwrap_or(\"\"))
        }
        io.print(got.join(\",\"))
        h.join()
    })
    let squares = task.par_map([1, 2, 3], |n| [n * n])
    io.print(\"{total} {squares.len()}\")
}
");
    assert_eq!(out, "ab,cde
5 3
");
}

/// 4.1e: a function that waits takes its state out of the frame it is given and builds every frame
/// it returns (each state and the result) in its memory; closure levels step with `Again`.
#[test]
fn frames_are_built_in_place() {
    let src = "use std.task\nfn count(xs: List[Str]) -> Int !async {\n    var n = 0\n    for x in xs {\n        task.yield_now()\n        n += x.len()\n    }\n    n\n}\nfn main() {\n    let t = task.scope(|s| s.spawn(|| count([\"ab\", \"c\"])).join())\n    print(t)\n}\n";
    let text = sir(src);
    let body = text.split("\nfn ").find(|f| f.starts_with("count ")).expect("count");
    assert!(body.contains("take_variant_field") && body.contains("reuse v"), "{body}");
    assert!(!body.contains("= variant count$frame"), "{body}");
    // The step of the task's closure inside the first closure of `main` (the numbers count the closures of the library
    // before it, so they change when the library's do).
    let step = text.split("\nfn ").find(|f| f.starts_with("main.closure") && f.split_whitespace().next().is_some_and(|n| n.ends_with("$step") && n.matches(".closure").count() == 2)).expect("step");
    assert!(step.contains("variant task.Next.2()"), "{step}");
    assert_eq!(check(Box::leak(src.replace("print(t)", "print(\"{t}\")").into_boxed_str())), "3\n");
}

/// A helper that changes a copy of its parameter takes the parameter over where that is safe (`rc.own_changed_params`): the values are
/// what they were, whoever else holds them, and nothing is left alive.
const HELPERS: &str = r#"struct Box{
items:List[Str]
n:Int
}
fn added(xs:List[Str],x:Str)->List[Str]{
var out=xs
if x=="stop"{
return []
}
if x=="same"{
return xs
}
out.push(x)
out
}
fn valued(xs:List[Str],x:Str)->List[Str]{
var out=xs
out.push(x)
out
}
fn twice(xs:List[Str],x:Str)->List[Str]{
added(added(xs,x),x)
}
fn both(a:List[Str],b:List[Str])->List[Str]{
var out=a
out.push("{b.len()}")
var other=b
other.push("z")
out.push("{a.len()} {b.len()} {other.len()}")
out
}
fn grow(xs:List[Int],n:Int)->List[Int]{
var out=xs
if n==0{
return out
}
out.push(n)
let r=grow(out,n-1)
assert(out.len()>0 and out[out.len()-1]==n)
r
}
fn noted(m:Map[Str,Int],k:Str)->Map[Str,Int]{
var out=m
out[k]+=1
out
}
fn boxed(b:Box,x:Str)->Box{
var out=b
out.items.push(x)
out.n+=1
out
}
fn longer(s:Str,t:Str)->Str{
var out=s
out+=t
out
}
fn mark(xs:List[Str]){
var out=xs
out.push("gone")
print("mark {out}")
}
fn main(){
var keep=["a","b"]
let before=keep
keep=added(keep,"c")
print("{before} {keep}")
let k2=added(keep,"d")
print("{keep} {k2}")
keep=added(keep,"same")
keep=added(keep,"e")
print("{before} {keep} {k2}")
print("{both(keep,keep)} {keep}")
print("{twice(keep,"f")} {keep}")
let b=Box{items:keep,n:0}
var b2=boxed(b,"g")
print("{b.items} {b.n} {b2.items} {b2.n}")
b2=boxed(b2,"h")
b2.items=added(b2.items,"i")
print("{b2.items} {b.items} {keep}")
var lists=[keep,keep]
lists[0]=added(lists[0],"j")
print("{lists} {keep}")
let t=(keep,1)
let u=added(t.0,"k")
print("{t.0} {u}")
print(grow([],5))
var m:Map[Str,Int]=Map.new()
let m0=m
m=noted(m,"x")
let m1=m
m=noted(m,"x")
print("{m0} {m1} {m}")
var s="x"*40
let s0=s
s=longer(s,"y")
s=longer(s,"z")
print("{s0} {s}")
mark(keep)
mark(keep)
let f=valued
print("{f(keep,"v")} {valued(keep,"u")} {keep}")
keep=added(keep,"w")
print("{keep} {before}")
keep=added(keep,"stop")
print("{keep} {before}")
var hits:List[Str]=[]
var snaps:List[List[Str]]=[]
for i in 0..6{
hits=added(hits,"{i}")
if i%2==0{
snaps.push(hits)
}
}
print("{hits} {snaps}")
}
"#;

#[test]
fn a_helper_that_changes_a_copy_leaves_every_other_holder_as_it_was() {
    let out = check(HELPERS);
    assert!(out.starts_with(r#"["a", "b"] ["a", "b", "c"]"#) && out.trim_end().ends_with(r#"[["0"], ["0", "1", "2"], ["0", "1", "2", "3", "4"]]"#), "{out}");
}

/// The list is handed over and appended to in place, not copied at every call: copied, 3,000 appends allocate tens of megabytes.
#[test]
fn appending_through_a_helper_does_not_copy_the_list_each_time() {
    let src = r#"fn added(hits: List[Int], h: Int) -> List[Int] {
    var out = hits
    if h < -5 {
        for x in out {
            print(x)
        }
        return []
    }
    out.push(h)
    out
}

fn main() {
    var hits: List[Int] = []
    for i in 0..3000 {
        hits = added(hits, i)
    }
    print(hits.len())
}
"#;
    let dir = common::program("handed.sq", src);
    let o = common::siq_in(&dir, &["profile", "--allocs", "--json", "handed.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let after = o.stdout.split(r#""allocations":{"#).nth(1).and_then(|s| s.split(r#""bytes":"#).nth(1)).and_then(|s| s.split('}').next());
    let bytes: u64 = after.and_then(|s| s.parse().ok()).unwrap_or_else(|| panic!("no bytes in {}", o.stdout));
    assert!(bytes < 2_000_000, "{bytes} bytes allocated");
    let _ = std::fs::remove_dir_all(&dir);
}
