//! `net.Conn.read_line` has a limit (`with_max_line`) and costs a line its length however it arrives; `http.Client` has a limit on a
//! response body (`max_body`), whichever way the body is framed.

mod common;

const PROGRAM: &str = r#"use std.http
use std.net
use std.task
fn lines(){
let l=net.listen("127.0.0.1",0).unwrap()
task.scope(|s|{
s.spawn(||{
let c=l.accept().unwrap()
let _=c.write("{"x".repeat(3000000)}\n{"ab\r\n".repeat(20000)}tail")
c.close()
})
let c=net.connect("127.0.0.1",l.port()).unwrap()
match c.with_max_line(1000).read_line(){
ok(_)=>print("a line")
err(e)=>print("{e}")
}
print(c.read_line().unwrap().unwrap().byte_len())
var n=0
var bytes=0
loop{
match c.with_max_line(4).read_line().unwrap(){
some(t)=>{
n+=1
bytes+=t.byte_len()
}
none=>break
}
}
print("{n} lines, {bytes} bytes")
c.close()
})
l.close()
}
fn bodies(){
with net=net.fake([
("sized:80",|_q|"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabcdef"),
("chunked:80",|_q|"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n"),
("open:80",|_q|"HTTP/1.1 200 OK\r\n\r\nabcdef")
]){
for host in ["sized","chunked","open"]{
for max in [0,5,6]{
var c=http.client()
c.max_body=max
match c.get("http://{host}/"){
ok(r)=>print("{host} {max}: {r.body.len()}")
err(e)=>print("{host} {max}: refused {e.text().contains("max_body")}")
}
c.close()
}
}
}
}
fn main(){
lines()
bodies()
}
"#;

const WANT: &str = "TooLong\n3000000\n20001 lines, 40004 bytes\nsized 0: 6\nsized 5: refused true\nsized 6: 6\nchunked 0: 6\nchunked 5: refused true\nchunked 6: 6\nopen 0: 6\nopen 5: refused true\nopen 6: 6\n";

#[test]
fn lines_and_bodies_have_limits() {
    let dir = common::scratch("net_limits");
    std::fs::write(dir.join("t.sq"), PROGRAM).unwrap();
    for how in ["run", "build"] {
        let (status, out, err) = if how == "run" {
            let o = common::siq_in(&dir, &["run", "t.sq"]);
            (o.status, o.stdout, o.stderr)
        } else {
            let b = common::siq_in(&dir, &["build", "t.sq", "-o", "t.exe"]);
            assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
            let o = common::output_within(&mut std::process::Command::new(dir.join("t.exe"))).unwrap();
            (o.status.code().unwrap_or(-1), common::text(&o.stdout), common::text(&o.stderr))
        };
        assert_eq!(status, 0, "{how}: {out}{err}");
        assert_eq!(out.replace("\r\n", "\n"), WANT, "{how}: {err}");
    }
}

/// `read_exact` and `read_bytes` hand out what `read_line` had received past its line.
const BODY: &str = r#"use std.net
use std.task
fn main(){
let l=net.listen("127.0.0.1",0).unwrap()
task.scope(|s|{
s.spawn(||{
let c=l.accept().unwrap()
let _=c.write("head\nabcdefgh\nxyz")
c.close()
})
let c=net.connect("127.0.0.1",l.port()).unwrap()
print(c.read_line().unwrap().unwrap())
print(c.read_exact(3).unwrap().text().unwrap())
print(c.read_line().unwrap().unwrap())
var rest=Bytes.of([])
loop{
let part=c.read_bytes().unwrap()
if part.is_empty(){
break
}
rest=rest.plus(part)
}
print(rest.text().unwrap())
match c.read_exact(1){
ok(_)=>print("a byte")
err(e)=>print("{e}")
}
c.close()
})
l.close()
}
"#;

#[test]
fn a_body_after_a_line_is_not_lost() {
    let dir = common::scratch("net_exact");
    std::fs::write(dir.join("t.sq"), BODY).unwrap();
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), "head\nabc\ndefgh\nxyz\nReset\n", "{}", o.stderr);
}

/// `get_within` is one deadline for the whole exchange: a peer whose every piece comes in time does not stretch it.
const SLOW: &str = r#"use std.http
use std.net
use std.task
use std.time
fn answer(c:net.Conn)!net!async{
let _=c.read_line()
let _=c.write("HTTP/1.1 200 OK\r\nContent-Length: 40\r\n\r\n")
for _i in 0..40{
task.sleep(100)
match c.write("x"){
ok(_)=>{}
err(_)=>break
}
}
c.close()
}
fn main(){
let l=net.listen("127.0.0.1",0).unwrap()
let url="http://127.0.0.1:{l.port()}/"
task.scope(|s|{
s.spawn(||{
for _i in 0..2{
answer(l.accept().unwrap())
}
})
let t=time.now()
match http.get_within(url,800){
ok(_)=>print("answered")
err(e)=>print("{e}")
}
print("in time: {time.elapsed(t).millis()<3000}")
match http.get_within(url,60000){
ok(r)=>print("{r.body.len()}")
err(e)=>print("{e}")
}
// (Closed first: when a connection could not be made, the server does not wait for it for ever.)
l.close()
})
}
"#;

#[test]
fn get_within_is_a_deadline_for_the_whole_exchange() {
    let dir = common::scratch("net_deadline");
    std::fs::write(dir.join("t.sq"), SLOW).unwrap();
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), "Net(Timeout)\nin time: true\n40\n", "{}", o.stderr);
}

/// Text from the network is UTF-8 or `NotUtf8`: a character cut between two pieces is put together, and bytes that are not UTF-8 stay
/// for `read_bytes` and `read_line_bytes`.
const UTF8: &str = r#"use std.net
use std.task
fn piece(c:net.Conn,b:List[Int])!net!async{
c.write_bytes(Bytes.of(b)).unwrap()
task.sleep(100)
}
fn main(){
let l=net.listen("127.0.0.1",0).unwrap()
task.scope(|s|{
s.spawn(||{
let c=l.accept().unwrap()
piece(c,[97,195])
piece(c,[169,226,130])
piece(c,[172,10])
piece(c,[99,97,102,233,13,10,111,107,10])
piece(c,[240,159])
piece(c,[152,128,255])
c.close()
})
let c=net.connect("127.0.0.1",l.port()).unwrap()
print(c.read().unwrap())
print(c.read().unwrap())
print(c.read_line().unwrap().unwrap().len())
match c.read_line(){
ok(_)=>print("a line")
err(e)=>print("{e}")
}
print(net.latin1(c.read_line_bytes().unwrap().unwrap()))
print(c.read_line().unwrap().unwrap())
match c.read_all(){
ok(t)=>print(t)
err(e)=>print("{e}")
}
print(c.read_bytes().unwrap().len())
c.close()
})
l.close()
}
"#;

#[test]
fn network_text_is_utf8_or_an_error() {
    let dir = common::scratch("net_utf8");
    std::fs::write(dir.join("t.sq"), UTF8).unwrap();
    let want = "a\n\u{e9}\n1\nNotUtf8\ncaf\u{e9}\nok\nNotUtf8\n5\n";
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), want, "{}", o.stderr);
    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
    let b = common::siq_in(&dir, &["build", "t.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let o = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), want);
}
