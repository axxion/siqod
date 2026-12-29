//! A program is linked with the library modules its code names (`codetext.sq`), and the compiler calls parts of the library that no word of the program names: operators, interpolation,
//! `with`, `comptime`, derived and default values, sorting, a `main` that gives a value, the parallel methods of `List`, vectors. Each kind has a program here whose text names no
//! module. It must check, build and run, and the image must be the same bytes when a comment and an unused text name every module there is: prose links nothing, and no kind lives on it.
//! A library function the lowering asks for and does not find is E0900 with its name, never a crash or an image that does something else.

mod common;

use std::path::Path;
use std::process::Command;

/// The kind, the program, the exit status and the output.
const KINDS: &[(&str, &str, i32, &str)] = &[
    ("operators", r#"@derive(Eq,Ord)
struct P{
x:Int
n:Str
}
fn main(){
let a=P{x:1,n:"a"}
let b=P{x:1,n:"b"}
var m:Map[Str,Int]=Map.new()
m["k"]+=2
m["k"]+=3
var s:Set[(Int,Str)]=Set.new()
let _f=s.insert((1,"q"))
print(a==b)
print(a<b)
print([1,2]==[1,2]and[1.5]<[2.5])
print("x"+"y"<"xz")
print(2**10+7%4)
print([1]+[2,3])
print(m["k"])
print(s.contains((1,"q")))
}
"#, 0, r#"false
true
true
true
1027
[1, 2, 3]
5
true
"#),
    ("interpolation", r#"struct P{
x:Int
n:Str
}
enum E{
A
B(Int)
}
fn main(){
let p=P{x:1,n:"a"}
var m:Map[Str,List[Int]]=Map.new()
let _p=m.insert("k",[1,2])
let o:Opt[Char]=some('c')
print("{p} {E.B(4)} {m} {o.unwrap()} {o==none} {(1,2.5,true)}")
print("{-2.5} {3.14159.fixed(2)}")
}
"#, 0, r#"P { x: 1, n: "a" } B(4) {"k": [1, 2]} c false (1, 2.5, true)
-2.5 3.14
"#),
    ("with", r#"struct Lock{
n:Int
}
impl Scope for Lock{
fn exit(mut self)!stdio{
print("exit {self.n}")
}
}
fn main(){
let k=Lock{n:3}
with l=k{
print("in {l.n}")
}
}
"#, 0, r#"in 3
exit 3
"#),
    ("comptime", r#"fn squares(n:Int)->List[Int]{
var out:List[Int]=[]
for i in 0..n{
out.push(i*i)
}
out
}
const T:List[Int]=squares(6)
const NAMES:List[Str]=T.map(|x|"n{x}")
fn main(){
let c=comptime{ T.sum() }
print("{T} {NAMES} {c}")
}
"#, 0, r#"[0, 1, 4, 9, 16, 25] ["n0", "n1", "n4", "n9", "n16", "n25"] 55
"#),
    ("default", r#"@derive(Default)
struct C{
a:Int
b:List[Str]
c:(Int,Bool)
d:Opt[Int]
}
fn main(){
print("{C.default()}")
}
"#, 0, r#"C { a: 0, b: [], c: (0, false), d: none }
"#),
    ("sorting", r#"struct P{
x:Int
n:Str
}
fn main(){
var a=[3,1,2]
a.sort()
var b=["b","a"]
b.sort()
var ps=[P{x:2,n:"b"},P{x:1,n:"c"}]
ps.sort_by(|p,q|p.x.cmp(q.x))
print("{a} {b} {ps} {[2.5,1.5].sorted()} {["z","y"].min().unwrap()}")
}
"#, 0, r#"[1, 2, 3] ["a", "b"] [P { x: 1, n: "c" }, P { x: 2, n: "b" }] [1.5, 2.5] y
"#),
    ("result of main", r#"fn part(t:Str)->Res[Int,Str]{
if t.is_empty(){
return err("nothing")
}
ok(t.len())
}
fn main()->Res[(),Str]{
let n=part("abc")?
print(n)
let _m=part("")?
ok(())
}
"#, 1, r#"3
"#),
    ("status of main", r#"fn main()->Int{
print(1)
3
}
"#, 3, r#"1
"#),
    ("parallel methods", r#"fn main(){
let xs=(0..100).par_map(|x|x*2)
print(xs.sum())
print(xs.par_filter(|x|x>190))
}
"#, 0, r#"9900
[192, 194, 196, 198]
"#),
    ("vectors", r#"fn main(){
let v=I32x4.splat(3)
print((v+v).max_lane())
}
"#, 0, r#"6
"#),
    ("names the checker asks for", r#"struct P{
x:Int
n:Str
}
fn size(b:Bytes)->Int{
b.len()
}
fn main(){
var ps=[P{x:2,n:"b"},P{x:1,n:"c"},P{x:3,n:"a"}]
ps.sort_by(|p,q|q.x.cmp(p.x))
print(ps.map(|p|p.x))
let qs=ps.sorted_by(|p|p.n)
print(qs.map(|p|p.n))
print(size("hey".bytes()))
var xs=[3,1,2]
xs.reverse()
print(xs)
print(xs.sorted())
print("[{"ab".pad_left(5)}] [{"ab".pad_right(4)}]")
}
"#, 0, r#"[3, 2, 1]
["a", "b", "c"]
3
[2, 1, 3]
[1, 2, 3]
[   ab] [ab  ]
"#),
    ("trap", r#"fn at(xs:List[Int],i:Int)->Int{
xs[i]
}
fn main(){
print(at([1],0))
print(at([1],4))
}
"#, 101, r#"1
"#),
    ("dyn", r#"trait Shape{
fn area(self)->Float
}
struct Sq{
s:Float
}
impl Shape for Sq{
fn area(self)->Float{
self.s*self.s
}
}
fn main(){
let xs:List[dyn Shape]=[Sq{s:2.0}.to[dyn Shape]()]
for x in xs{
print(x.area())
}
}
"#, 0, r#"4.0
"#),
    ("chars and bytes", r#"fn main(){
let b:Bytes="hey".to_bytes()
print("{b.len()} {b[0]} {'a'} {"\n"}|")
print("abc".chars().map(|c|"{c}").join("-"))
print("4 5".split(" ").map(|t|t.parse_int().unwrap_or(0)).sum())
}
"#, 0, r#"3 104 a 
|
a-b-c
9
"#),
    ("derived", r#"@derive(Show,Eq,Ord,Hash,Clone,Default,Json)
struct P{
x:Int
n:List[Str]
}
@derive(Show,Eq,Hash,Json)
enum E{
A
B(P)
}
fn main(){
let p=P{x:1,n:["a"]}
let q=p.clone()
print("{p==q} {p<=q} {p.hash()==q.hash()} {E.B(p)} {P.default()}")
}
"#, 0, r#"true true true B(P { x: 1, n: ["a"] }) P { x: 0, n: [] }
"#),
    ("big fixed ints", r#"fn main(){
let a:U8=200
let b:I32=-7
print("{a} {b} {a.to[Int]()*b.to[Int]()} {7/2} {-7%4} {2.0**0.5}")
var xs:List[U8]=[3,1,2]
xs.sort()
print(xs)
}
"#, 0, r#"200 -7 -1400 3 -3 1.4142135623730951
[1, 2, 3]
"#),
];

fn siq(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = common::output_within(Command::new(common::siq()).current_dir(dir).args(args)).unwrap();
    (o.status.code().unwrap_or(-1), common::text(&o.stdout) + &common::text(&o.stderr))
}

fn modules() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(common::root().join("compiler/std"))
        .unwrap()
        .filter_map(|e| e.unwrap().path().file_name().map(|n| n.to_string_lossy().to_string()))
        .filter_map(|n| n.strip_suffix(".sq").map(str::to_string))
        .collect();
    v.sort();
    v
}

#[test]
fn what_the_compiler_needs_is_linked_without_a_word_of_the_program() {
    let prose: String = modules().iter().map(|m| format!(" {m}.open( {m}.new( {m}.x")).collect();
    for (kind, src, status, want) in KINDS {
        let dir = common::scratch("implicit-modules");
        std::fs::write(dir.join("m.sq"), src).unwrap();
        let c = siq(&dir, &["check", "--stats", "m.sq"]);
        assert_eq!(c.0, 0, "{kind}: {}", c.1);
        // Once: a name that `CHECK_ROOTS` lacks makes an error, and then the check starts again with the whole library, which hides it.
        let linked = c.1.lines().find(|l| l.trim().starts_with("link library text")).unwrap_or_else(|| panic!("{kind}: no row in\n{}", c.1));
        assert!(linked.contains(" 1 marks"), "{kind}: the library was linked again: {linked}");
        let b = siq(&dir, &["build", "m.sq", "-o", "m.exe"]);
        assert_eq!(b.0, 0, "{kind}: {}", b.1);
        let o = common::output_within(Command::new(dir.join("m.exe")).current_dir(&dir)).unwrap();
        assert_eq!((o.status.code(), common::text(&o.stdout).replace("\r\n", "\n")), (Some(*status), want.to_string()), "{kind}: {}", common::text(&o.stderr));
        let plain = std::fs::read(dir.join("m.exe")).unwrap();
        std::fs::write(dir.join("m.sq"), format!("{src}//{prose}\n")).unwrap();
        let b = siq(&dir, &["build", "m.sq", "-o", "m.exe"]);
        assert_eq!(b.0, 0, "{kind} with prose: {}", b.1);
        assert!(plain == std::fs::read(dir.join("m.exe")).unwrap(), "{kind}: a comment changed the image");
    }
}

#[test]
fn a_text_links_nothing_and_an_interpolation_does() {
    let dir = common::scratch("implicit-modules-text");
    let functions = |src: &str| {
        std::fs::write(dir.join("m.sq"), src).unwrap();
        let b = siq(&dir, &["build", "--stats", "m.sq", "-o", "m.exe"]);
        assert_eq!(b.0, 0, "{}", b.1);
        let o = common::output_within(&mut Command::new(dir.join("m.exe"))).unwrap();
        let n: u32 = b.1.lines().find_map(|l| l.trim().strip_prefix("functions: ")).unwrap_or_else(|| panic!("no count:\n{}", b.1)).trim().parse().unwrap();
        (n, common::text(&o.stdout).trim().to_string())
    };
    let none = functions("fn main(){\nprint(\"a {1+1} b\")\n}\n");
    let text = functions("fn main(){\nprint(\"net.x task.y( {1+1} json.z \\\" http.q\")\n}\n");
    assert_eq!(none.0, text.0);
    let code = functions("fn main(){\nprint(\"{math.sqrt(4.0)} b\")\n}\n");
    assert_eq!(code.1, "2.0 b");
}

/// The library without the function that starts with `head` in `module`.
fn library_without(dir: &Path, module: &str, head: &str) {
    for e in std::fs::read_dir(common::root().join("compiler/std")).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let file = dir.join(module);
    let t = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
    let at = t.find(head).unwrap_or_else(|| panic!("no `{head}` in {module}"));
    // To the next function, which starts a line.
    let end = at + 1 + t[at + 1..].match_indices('\n').map(|(i, _)| i + 1).find(|&i| ["pub fn ", "fn "].iter().any(|h| t[at + 1 + i..].starts_with(h))).unwrap();
    std::fs::write(&file, format!("{}{}", &t[..at], &t[end..])).unwrap();
}

#[test]
fn a_library_function_that_is_not_there_is_named() {
    // A method the lowering asks for by its own name, and a function of a module.
    for (module, head, name, src) in [
        ("core.sq", "pub fn of_struct[", "Str.of_struct", "@derive(Show)\nstruct P{\nx:Int\n}\nfn main(){\nprint(P{x:1})\n}\n"),
        ("task.sq", "fn sys_run_main(", "task.sys_run_main", "use std.task\nfn main()!time!async{\ntask.sleep(1)\nprint(1)\n}\n"),
        ("task.sq", "fn sys_exit_check(", "task.sys_exit_check", "use std.task\nfn f()->Res[Int,Str]{\nerr(\"x\")\n}\nfn main(){\nlet t=task.start(||f())\nprint(t.join().is_err())\n}\n"),
    ] {
        let dir = common::scratch("implicit-modules-lost");
        let lib = dir.join("std");
        std::fs::create_dir_all(&lib).unwrap();
        library_without(&lib, module, head);
        std::fs::write(dir.join("m.sq"), src).unwrap();
        let b = siq(&dir, &["build", "m.sq", "--std", lib.to_str().unwrap(), "-o", "m.exe"]);
        assert_eq!(b.0, 1, "{name}: {}", b.1);
        assert!(b.1.contains("E0900") && b.1.contains(&format!("`{name}`")), "{name}: {}", b.1);
        assert!(!dir.join("m.exe").exists(), "{name}: an image was written");
    }
}
