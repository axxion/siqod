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
