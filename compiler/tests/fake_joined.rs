//! W0019 and a helper that waits: a closure it calls (or hands to one that calls it) before returning stays inside the `with` block; one it
//! spawns on an outer scope or starts as a task may run after the block and is reported.
mod common;

const PROGRAM: &str = r#"use std.net
use std.task
fn serve(f:|Int|->()!net!async)!net!async{
task.scope(|s|{
let j=s.spawn(||task.yield_now())
f(1)
j.join()
})
}
fn spawns(f:|Int|->()!net!async,s:task.Scope)!net!async{
let _h=s.spawn(||f(2))
}
fn detached(f:|Int|->()!net!async)->task.Handle[()]!net!async{
task.start(||f(3))
}
fn passes(f:|Int|->()!net!async)!net!async{
serve(f)
}
fn ask(n:Int)!net!async{
let _c=net.connect("h",n)
}
fn main(){
with net=net.fake([]){
serve(|n|ask(n))
passes(|n|ask(n))
}
task.scope(|s|{
with net=net.fake([]){
spawns(|n|ask(n),s)
}
})
with net=net.fake([]){
let _j=detached(|n|ask(n))
}
}
fn relay(f:|Int|->()!net!async,s:task.Scope)!net!async{
spawns(f,s)
}
fn through(s:task.Scope)!net!async{
with net=net.fake([]){
relay(|n|ask(n),s)
}
}
"#;

#[test]
fn a_closure_joined_before_the_helper_returns_is_not_reported() {
    let dir = common::scratch("w19_joined");
    std::fs::write(dir.join("t.sq"), PROGRAM).unwrap();
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
    assert_eq!(o.status, 0, "{text}");
    let lines: Vec<&str> = text.split("warning[").filter(|w| w.starts_with("W0019")).filter_map(|w| w.split("--> t.sq:").nth(1)?.split(':').next()).collect();
    assert_eq!(lines, ["29", "33", "41"], "{text}");
}

#[test]
fn shared_mutating_methods_report_w0019_when_closure_escapes() {
    let dir = common::scratch("w19_shared_mut");
    let src = r#"use std.fs
pub fn leak_update() !fs !stdio {
    let sh = Shared.new(|| false)
    with fs = fs.memory() {
        sh.update(|_x| || fs.write_text("u.txt", "x").is_ok())
    }
    print(sh.get()())
}
pub fn leak_modify() !fs !stdio {
    let sh = Shared.new(|| false)
    with fs = fs.memory() {
        let _ = sh.modify(|_x| (|| fs.write_text("m.txt", "x").is_ok(), 0))
    }
    print(sh.get()())
}
pub fn leak_lock() !fs !stdio {
    let sh = Shared.new(|| false)
    with fs = fs.memory() {
        sh.lock(|mut v| { v = || fs.write_text("l.txt", "x").is_ok() })
    }
    print(sh.get()())
}
pub fn leak_update_owned() !fs !stdio {
    let sh = Shared.new(|| false)
    with fs = fs.memory() {
        sh.update_owned(|own _x| || fs.write_text("o.txt", "x").is_ok())
    }
    print(sh.get()())
}
pub fn inside_ok() !fs !stdio {
    with fs = fs.memory() {
        let sh = Shared.new(|| false)
        sh.update(|_x| || fs.exists("ok"))
        print(sh.get()())
    }
    let counter = Shared.new(0)
    with fs = fs.memory() {
        counter.update(|n| if fs.exists("ok") { n + 1 } else { n })
    }
    print(counter.get())
}
fn main() {
    leak_update()
    leak_modify()
    leak_lock()
    leak_update_owned()
    inside_ok()
}
"#;
    std::fs::write(dir.join("t.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
    assert_eq!(o.status, 0, "{text}");
    let lines: Vec<&str> = text.split("warning[").filter(|w| w.starts_with("W0019")).filter_map(|w| w.split("--> t.sq:").nth(1)?.split(':').next()).collect();
    assert_eq!(lines, ["5", "12", "19", "26"], "{text}");
}

#[test]
fn nested_closure_escaping_through_shared_reports_w0019() {
    let dir = common::scratch("w19_nested_closure");
    let src = r#"use std.fs
pub fn leak_nested() !fs !stdio {
    let sh = Shared.new(|| false)
    with fs = fs.memory() {
        let make = || {
            sh.set(|| fs.write_text("n.txt", "x").is_ok())
            true
        }
        let _ = make()
    }
    print(sh.get()())
}
pub fn leak_deep() !fs !stdio {
    let sh = Shared.new(|| false)
    with fs = fs.memory() {
        let outer = || {
            let mid = || {
                sh.update(|_x| || fs.write_text("d.txt", "x").is_ok())
            }
            mid()
        }
        outer()
    }
    print(sh.get()())
}
pub fn nested_inside_ok() !fs !stdio {
    with fs = fs.memory() {
        let outer = || {
            let inner = || fs.exists("ok")
            inner()
        }
        print(outer())
    }
}
fn main() {
    leak_nested()
    leak_deep()
    nested_inside_ok()
}
"#;
    std::fs::write(dir.join("t.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
    assert_eq!(o.status, 0, "{text}");
    let lines: Vec<&str> = text.split("warning[").filter(|w| w.starts_with("W0019")).filter_map(|w| w.split("--> t.sq:").nth(1)?.split(':').next()).collect();
    assert_eq!(lines, ["6", "18"], "{text}");
}

#[test]
fn in_block_closures_scope_spawn_and_par_map_do_not_trigger_e0440() {
    let dir = common::scratch("e0440_in_block");
    let ok_src = r#"use std.fs
use std.task
pub fn good_local() !stdio {
    with fs = fs.memory() {
        let f = || fs.write_text("inside.txt", "x").is_ok()
        print(f())
    }
}
pub fn good_scope() !async {
    with fs = fs.memory() {
        task.scope(|s| {
            let _a = s.spawn(|| fs.write_text("x.sq", "x").is_ok())
        })
    }
}
pub fn good_par_map() !async {
    with fs = fs.memory() {
        let _ = [1, 2].par_map(|i| fs.write_text("p{i}.txt", "x").is_ok())
    }
}
fn main() {
    good_local()
    good_scope()
    good_par_map()
}
"#;
    std::fs::write(dir.join("ok.sq"), ok_src).unwrap();
    let o = common::siq_in(&dir, &["check", "ok.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 0, "{text}");
    assert!(!text.contains("W0019"), "{text}");

    // Attack 1: outer task.scope must still trigger E0440.
    let bad_outer_scope = r#"use std.fs
use std.task
pub fn bad() !async {
    task.scope(|s| {
        with fs = fs.memory() {
            let _a = s.spawn(|| fs.write_text("esc.txt", "x").is_ok())
        }
    })
}
fn main() { bad() }
"#;
    std::fs::write(dir.join("bad_scope.sq"), bad_outer_scope).unwrap();
    let o = common::siq_in(&dir, &["check", "bad_scope.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert_ne!(o.status, 0, "{text}");
    assert!(text.contains("E0440"), "{text}");

    // Attack 2: loop-carried escape must still trigger E0440.
    let bad_loop = r#"use std.fs
pub fn bad() !stdio {
    var out: || -> Bool = || false
    with fs = fs.memory() {
        var a: || -> Bool = || false
        var b: || -> Bool = || false
        for _ in 0..3 {
            out = b
            b = a
            a = || fs.write_text("loop.txt", "x").is_ok()
        }
    }
    print(out())
}
fn main() { bad() }
"#;
    std::fs::write(dir.join("bad_loop.sq"), bad_loop).unwrap();
    let o = common::siq_in(&dir, &["check", "bad_loop.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert_ne!(o.status, 0, "{text}");
    assert!(text.contains("E0440"), "{text}");

    // Attack 3: spawn_thread with poll() must still trigger E0440 (not sound to trust poll).
    let bad_poll = r#"use std.fs
use std.task
pub fn bad() {
    with fs = fs.memory() {
        let h = task.spawn_thread(|| fs.write_text("poll.txt", "x").is_ok())
        let _ = h.poll()
    }
}
fn main() { bad() }
"#;
    std::fs::write(dir.join("bad_poll.sq"), bad_poll).unwrap();
    let o = common::siq_in(&dir, &["check", "bad_poll.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert_ne!(o.status, 0, "{text}");
    assert!(text.contains("E0440"), "{text}");

    // Attack 4: par_map returning closures must still trigger E0440 when returned out.
    let bad_par = r#"use std.fs
use std.task
pub fn bad() -> List[|| -> Bool] !async {
    with fs = fs.memory() {
        [1].par_map(|_| || fs.write_text("pm.txt", "x").is_ok())
    }
}
fn main() { let _ = bad() }
"#;
    std::fs::write(dir.join("bad_par.sq"), bad_par).unwrap();
    let o = common::siq_in(&dir, &["check", "bad_par.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert_ne!(o.status, 0, "{text}");
    assert!(text.contains("E0440"), "{text}");
}

/// A closure that may outlive the block under another name, by a loop, through the value of a task or by `?` is charged: `E0440`, never silence.
#[test]
fn a_closure_that_leaves_the_block_by_another_name_is_charged() {
    const F: &str = "let f=||fs.write_text(\"x.txt\",\"x\").is_ok()\n";
    const SHARED: &str = "let sh=Shared.new(||false)";
    const OUT: &str = "var o:||->Bool=||false";
    let shared = |body: &str| (SHARED.to_string(), format!("{F}{body}"), "print(sh.get()())");
    let cases = [
        ("a second name", shared("let s2=sh\ns2.set(f)")),
        ("a tuple", shared("let s2=(sh,1)\ns2.0.set(f)")),
        ("a match", shared("match some(sh){ some(q)=>q.set(f)\nnone=>{} }")),
        ("a loop over a list", shared("for q in [sh]{ q.set(f) }")),
        ("an element of a list", shared("let s2=[sh]\ns2[0].update(|_x|f)")),
        ("a variable set later", shared("var s2:Shared[||->Bool]=Shared.new(||false)\ns2=sh\ns2.update(|_x|f)")),
        ("a while loop", (OUT.to_string(), "var a:||->Bool=||false\nvar b:||->Bool=||false\nvar c:||->Bool=||false\nvar n=0\nwhile n<5{ o=c\nc=b\nb=a\na=||fs.write_text(\"x.txt\",\"x\").is_ok()\nn+=1 }".to_string(), "print(o())")),
        ("the value of a task", (OUT.to_string(), "task.scope(|s|{ let h=s.spawn(||{ ||fs.write_text(\"x.txt\",\"x\").is_ok() })\no=h.join() })".to_string(), "print(o())")),
    ];
    let mut srcs: Vec<(String, String)> =
        cases.into_iter().map(|(what, (before, body, after))| (what.to_string(), format!("pub fn leak()!stdio!async{{\n{before}\nwith fs=fs.memory(){{\n{body}\n}}\n{after}\n}}\n"))).collect();
    let scope = |inner: &str| format!("pub fn leak()!async{{\ntask.scope(|o|{{\nwith fs=fs.memory(){{\n{inner}\n}}\n}})\n}}\n");
    let w = "fs.write_text(\"x.txt\",\"x\").is_ok()";
    srcs.push(("another name of an outer scope".into(), scope(&format!("let s2=o\nlet _h=s2.spawn(||{w})"))));
    srcs.push(("an outer scope in a variable".into(), scope(&format!("task.scope(|s|{{ var t=s\nt=o\nlet _h=t.spawn(||{w}) }})"))));
    srcs.push(("an outer scope under the name of the inner".into(), scope(&format!("task.scope(|s|{{ let s=o\nlet _h=s.spawn(||{w}) }})"))));
    srcs.push(("a question mark".into(), format!("pub fn leak()->Res[Int,||->Bool]{{\nwith fs=fs.memory(){{\n{F}let r:Res[Int,||->Bool]=err(f)\nlet v=r?\nok(v)\n}}\n}}\n")));
    for (what, src) in srcs {
        let src = format!("use std.fs\nuse std.task\n{src}");
        let got = common::codes(&src);
        assert!(got.contains(&"E0440".to_string()), "{what}: E0440 expected, got {got:?}\n{src}");
    }
}

/// Every way out of a block with a task, a thread, a job or a closure that may still reach the real file system is told: `W0019` when the function declares `!fs`, `E0440` when it does
/// not. What the block has waited for on every way is not told; what is known to be covered needs no effect either.
#[test]
fn each_way_out_of_the_block_is_followed() {
    let text = include_str!("fake_joined/ways.txt").replace("\r\n", "\n");
    let programs: Vec<(String, String)> = text.split("//# ").skip(1).map(|p| p.split_once('\n').unwrap()).map(|(a, b)| (a.to_string(), format!("{b}fn main() {{}}\n"))).collect();
    assert!(programs.len() > 150, "{}", programs.len());
    let bad: Vec<String> = common::parallel(&programs, |(name, src)| {
        let kind = name.split(' ').next().unwrap();
        let listed = common::codes(src);
        let silent = common::codes(&src.replacen("!fs", "", 1));
        let told = listed.iter().any(|c| c == "W0019");
        let refused = silent.iter().any(|c| c == "E0440");
        let right = match kind {
            "bad" => told && refused,
            "good" => !told,
            _ => !told && !refused,
        };
        if right && !listed.iter().any(|c| c.starts_with('E')) { String::new() } else { format!("{name}: {listed:?}, without `!fs` {silent:?}\n{src}") }
    });
    let bad: Vec<String> = bad.into_iter().filter(|b| !b.is_empty()).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// A helper called under `with web`, and one called in the block of a `test`, each keeping a closure in what it is given from outside; the fake page itself
// is the replacement, so what a helper registers on it is not reported.
const KEPT: [(&str, usize, &str); 4] = [
    (
        "a field of a struct under web",
        1,
        r#"use std.web
struct R{l:Shared[List[||->()]]}
impl R{ fn add(self){ self.l.update(|v|v+[||web.body().set_text("x")]) } }
pub fn main()!io!web!audio{
let pg=web.fake()
let r=R{l:Shared.new([])}
with web=pg{ r.add() }
for g in r.l.get(){ g() }
}
"#,
    ),
    (
        "a scope from outside under web",
        1,
        r#"use std.web
use std.task
fn start(s:task.Scope){ let _h=s.spawn(||web.body().set_text("x")) }
pub fn main()!io!web!audio!async{
let pg=web.fake()
task.scope(|s|{
with web=pg{ start(s) }
})
}
"#,
    ),
    (
        "the fake page given to a helper",
        0,
        r#"use std.web
fn until(p:web_fake.Page,f:|web_fake.Page|->Bool)->Bool{ f(p) }
pub fn main()!io!web!audio{
let pg=web.fake()
with web=pg{ let _a=until(pg,|_p|true) }
}
"#,
    ),
    (
        "a test block",
        1,
        r#"use std.fs
struct Cache{on_flush:Shared[List[||->Bool]]}
impl Cache{
fn remember(self,name:Str){ self.on_flush.update(|v|v+[||fs.write_text(name,"x").is_ok()]) }
}
test "a fake does not cover what is kept"{
let c=Cache{on_flush:Shared.new([])}
with fs=fs.memory(){ c.remember("x.txt") }
let _c=c
}
"#,
    ),
];

#[test]
fn what_a_helper_keeps_outside_the_block_is_reported() {
    let dir = common::scratch("w19_kept");
    for (i, (what, warnings, program)) in KEPT.iter().enumerate() {
        let file = format!("k{i}.sq");
        std::fs::write(dir.join(&file), program).unwrap();
        let o = common::siq_in(&dir, &["check", &file]);
        let text = format!("{}{}", o.stdout, o.stderr);
        assert_eq!(o.status, 0, "{what}: {text}");
        assert_eq!(text.matches("warning[W0019]").count(), *warnings, "{what}: {text}");
    }
}
