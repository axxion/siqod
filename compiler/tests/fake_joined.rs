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
