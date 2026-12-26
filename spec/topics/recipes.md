# Topic: recipes (CSV import, clients of one listener, server state)

Whole programs for common application tasks. Retry with a fake clock and ISO dates: `siq topic time`.

Short forms: `cli.parse(["--n N  help"],args())?.get("n")` (`.flag`). `regex.compile(p)?.find(s)` is an `Opt`; `m.group(1)`. `task.select`: `Opt`; `with_deadline`, `scope_fail_fast`: `Res`.

## A CSV import that continues after a bad line

`csv.parse_lines` gives each row with the line it began on. A bad row is reported and skipped; only a broken quote is an `err` for the whole text (it names the line).

```siqod run
use std.csv
struct Item{
name:Str
qty:Int
}
fn item(f:List[Str])->Res[Item,Str]{
if f.len()!=2{
return err("expected 2 fields, got {f.len()}")
}
let qty=f[1].parse_int().ok_or("bad quantity `{f[1]}`")?
ok(Item{name:f[0],qty:qty})
}
let text="name,qty\napple,3\npear,x\nfig\nplum,5\n"
var items=[]
for (line,fields) in csv.parse_lines(text).unwrap().drop(1){
match item(fields){
ok(i)=>items.push(i)
err(why)=>print("line {line}: {why}")
}
}
print("imported {items.map(_.name)}")
```

```output
line 3: bad quantity `x`
line 4: expected 2 fields, got 1
imported ["apple", "plum"]
```

## `net.fake`: one listener, several clients

Under `net.fake`, `listen` and `connect` join tasks inside the process. Spawn the server, then the clients; join the clients, then the server. `@sim(clean)`: no injected faults, as the test expects every reply.

```siqod
use std.net
use std.task
fn serve(l:net.Listener,n:Int)->Int!net{
var total=0
for _ in 0..n{
let c=l.accept().unwrap()
let x=c.read_line().unwrap().unwrap().int_or(0)
total+=x
c.write_line("{x*2}").unwrap()
c.close()
}
total
}
fn ask(port:Int,x:Int)->Int!net{
let c=net.connect("127.0.0.1",port).unwrap()
c.write_line("{x}").unwrap()
let reply=c.read_line().unwrap().unwrap().int_or(-1)
c.close()
reply
}
@sim(clean)
test"one listener, three clients"{
with net=net.fake([]){
let l=net.listen("127.0.0.1",0).unwrap()
let port=l.port()
task.scope(|s|{
let server=s.spawn(||serve(l,3))
let clients=(1..=3).map(|i|s.spawn(||ask(port,i)))
assert clients.map(_.join())==[2,4,6]
assert server.join()==6
})
l.close()
}
}
```

## HTTP state across a PUT and a GET

The state is a `var` of `main` that the `serve` handler changes (the handler must not wait, E0485). Put the logic in a function that takes the state `mut`: the test calls it with requests it builds, no socket.

```siqod
use std.http
fn handle(mut store:Map[Str,Str],req:http.Request)->http.Response{
match req.method{
"PUT"=>{
store[req.path]=req.text()
http.reply(204,"")
}
"GET"=>match store.get(req.path){
some(v)=>http.reply(200,v)
none=>http.reply(404,"")
}
_=>http.reply(405,"")
}
}
fn request(method:Str,path:Str,body:Str)->http.Request{
http.Request{method:method,path:path,query:"",headers:[],body:body.to_bytes()}
}
fn main(){
var store:Map[Str,Str]=Map.new()
let server=http.listen("127.0.0.1",8080).unwrap()
server.serve(|req|handle(mut store,req))
}
test"PUT then GET"{
var store:Map[Str,Str]=Map.new()
assert handle(mut store,request("PUT","/a","1")).status==204
assert handle(mut store,request("GET","/a","")).text()=="1"
assert handle(mut store,request("GET","/b","")).status==404
}
```
