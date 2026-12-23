//! 9.895: test-only allocation budget (`std.testing.alloc_limit`, `with_alloc_limit`, `alloc_remaining`)
//! for exercising `AllocErr.OutOfMemory` in `List.try_with_capacity`, `List.try_push` and `List.try_extend`
//! in both the interpreter (`siq test`) and native test builds (`siq test --native`), with zero cost in
//! production builds (`siq build`).

mod common;

use std::fs;
use std::process::Command;

/// Core tests for `testing.alloc_limit`, `with_alloc_limit`, `alloc_remaining`, list integrity after
/// failure, nested scopes, early exit cleanup, and a standalone `!nopanic` copy of the DXBC container
/// parser (`dxil`) run on a large 64-part input under tight budgets.
const ALLOC_BUDGET_TESTS: &str = r#"use std.testing

@derive(Eq,Show)
struct Item{
id:Int
tag:Str
}

test "try_with_capacity_budget_and_overflow"{
assert testing.alloc_remaining()==none
with testing.alloc_limit(0){
assert testing.alloc_remaining()==some(0)
let neg:Res[List[Int],AllocErr]=List.try_with_capacity(-1)
assert neg==err(AllocErr.CapacityOverflow)
let huge:Res[List[Int],AllocErr]=List.try_with_capacity(1099511627776)
assert huge==err(AllocErr.CapacityOverflow)
let zero:Res[List[Int],AllocErr]=List.try_with_capacity(0)
assert zero==err(AllocErr.OutOfMemory)
assert testing.alloc_remaining()==some(0)
}
assert testing.alloc_remaining()==none
with testing.alloc_limit(104){
let big:Res[List[Int],AllocErr]=List.try_with_capacity(11)
assert big==err(AllocErr.OutOfMemory)
assert testing.alloc_remaining()==some(104)
let exact:Res[List[Int],AllocErr]=List.try_with_capacity(10)
assert exact.is_ok()
assert testing.alloc_remaining()==some(0)
let next:Res[List[Int],AllocErr]=List.try_with_capacity(0)
assert next==err(AllocErr.OutOfMemory)
}
assert testing.alloc_remaining()==none
}

test "try_push_fails_cleanly_and_preserves_list"{
var xs:List[Int]=[]
with testing.alloc_limit(24){
assert xs.try_push(own 10)==ok(())
assert xs.try_push(own 20)==ok(())
assert xs.try_push(own 30)==ok(())
assert testing.alloc_remaining()==some(0)
assert xs.try_push(own 40)==err(AllocErr.OutOfMemory)
assert xs.len()==3
assert xs[0]==10 and xs[1]==20 and xs[2]==30
}
assert testing.alloc_remaining()==none
assert xs.try_push(own 40)==ok(())
assert xs.len()==4
assert xs[3]==40

var items:List[Item]=[]
with testing.alloc_limit(8){
assert items.try_push(own Item{id:1,tag:"a"})==ok(())
assert items.try_push(own Item{id:2,tag:"b"})==err(AllocErr.OutOfMemory)
assert items.len()==1
assert items[0]==Item{id:1,tag:"a"}
}
assert items.try_push(own Item{id:2,tag:"b"})==ok(())
assert items.len()==2
assert items[1]==Item{id:2,tag:"b"}
}

test "try_extend_is_atomic_on_oom"{
var xs:List[Int]=[1,2]
let more:List[Int]=[3,4,5]
let empty:List[Int]=[]
with testing.alloc_limit(16){
assert xs.try_extend(empty)==ok(())
assert xs.try_extend(more)==err(AllocErr.OutOfMemory)
assert xs.len()==2
assert xs[0]==1 and xs[1]==2
assert testing.alloc_remaining()==some(16)
assert xs.try_extend([3,4])==ok(())
assert xs.len()==4
assert testing.alloc_remaining()==some(0)
}
assert xs.try_extend([5,6])==ok(())
assert xs.len()==6
assert xs[5]==6
}

test "nested_scopes_and_early_return_restore_budget"{
with testing.alloc_limit(64){
assert testing.alloc_remaining()==some(64)
let r=testing.with_alloc_limit(8,||{
var a:List[Int]=[]
assert a.try_push(own 1)==ok(())
a.try_push(own 2)
})
assert r==err(AllocErr.OutOfMemory)
assert testing.alloc_remaining()==some(64)
let early=||->Res[Int,AllocErr]{
with testing.alloc_limit(0){
let _xs:List[Int]=List.try_with_capacity(1)?
ok(1)
}
}
assert early()==err(AllocErr.OutOfMemory)
assert testing.alloc_remaining()==some(64)
}
assert testing.alloc_remaining()==none
}

// Standalone copy of the DXBC container parser (`os/libs/dxil/src/container.sq`), `!nopanic` end to end.
const MAX_PART_COUNT:Int=64

@derive(Eq,Show)
enum ParseErr{
Truncated
BadMagic
OutOfBounds
LimitExceeded
Overlap
Alloc(AllocErr)
}

@derive(Eq,Show)
struct PartMeta{
offset:Int
size:Int
data_offset:Int
tag_byte:U8
}

@derive(Eq,Show)
struct Container{
major:Int
minor:Int
container_size:Int
parts:List[PartMeta]
}

fn read_u8(data:Bytes,at:Int)->Res[U8,ParseErr]!nopanic{
match data.get(at){
some(b)=>match b.try_to[U8](){
some(u)=>ok(u)
none=>err(ParseErr.OutOfBounds)
}
none=>err(ParseErr.Truncated)
}
}

fn read_u16_le(data:Bytes,at:Int)->Res[Int,ParseErr]!nopanic{
let b0=read_u8(data,at)?.to_int()
let b1=read_u8(data,at.wrap_add(1))?.to_int()
ok(b0|(b1<<8))
}

fn read_u32_le(data:Bytes,at:Int)->Res[Int,ParseErr]!nopanic{
let b0=read_u8(data,at)?.to_int()
let b1=read_u8(data,at.wrap_add(1))?.to_int()
let b2=read_u8(data,at.wrap_add(2))?.to_int()
let b3=read_u8(data,at.wrap_add(3))?.to_int()
ok(b0|(b1<<8)|(b2<<16)|(b3<<24))
}

fn parse_dxbc(data:Bytes)->Res[Container,ParseErr]!nopanic{
let total=data.len()
if total<32{
return err(ParseErr.Truncated)
}
let m0=read_u8(data,0)?.to_int()
let m1=read_u8(data,1)?.to_int()
let m2=read_u8(data,2)?.to_int()
let m3=read_u8(data,3)?.to_int()
if m0!=68 or m1!=88 or m2!=66 or m3!=67{
return err(ParseErr.BadMagic)
}
let major=read_u16_le(data,20)?
let minor=read_u16_le(data,22)?
let container_size=read_u32_le(data,24)?
let part_count=read_u32_le(data,28)?
if container_size<32 or container_size>total{
return err(ParseErr.OutOfBounds)
}
if part_count<0 or part_count>MAX_PART_COUNT{
return err(ParseErr.LimitExceeded)
}
let header_end=part_count.wrap_mul(4).wrap_add(32)
if header_end>container_size{
return err(ParseErr.OutOfBounds)
}
var parts:List[PartMeta]=match List.try_with_capacity(part_count){
ok(xs)=>xs
err(e)=>return err(ParseErr.Alloc(e))
}
var intervals:List[(Int,Int)]=match List.try_with_capacity(part_count){
ok(xs)=>xs
err(e)=>return err(ParseErr.Alloc(e))
}
var i=0
while i<part_count{
let off_pos=i.wrap_mul(4).wrap_add(32)
let part_off=read_u32_le(data,off_pos)?
if part_off<header_end{
return err(ParseErr.Overlap)
}
if part_off>container_size.wrap_sub(8){
return err(ParseErr.OutOfBounds)
}
let p_size=read_u32_le(data,part_off.wrap_add(4))?
let data_off=part_off.wrap_add(8)
if p_size<0 or p_size>container_size.wrap_sub(data_off){
return err(ParseErr.OutOfBounds)
}
let p_end=data_off.wrap_add(p_size)
let tag=if p_size>0{read_u8(data,data_off)?}else{0}
let meta=PartMeta{offset:part_off,size:p_size,data_offset:data_off,tag_byte:tag}
match parts.try_push(own meta){
ok(_)=>{}
err(e)=>return err(ParseErr.Alloc(e))
}
let span=(part_off,p_end)
match intervals.try_push(own span){
ok(_)=>{}
err(e)=>return err(ParseErr.Alloc(e))
}
i=i.wrap_add(1)
}
ok(Container{major:major,minor:minor,container_size:container_size,parts:parts})
}

fn push_u32_le(mut out:List[Int],v:Int){
out.push(v&255)
out.push((v>>8)&255)
out.push((v>>16)&255)
out.push((v>>24)&255)
}

fn build_large_dxbc(part_count:Int)->Bytes{
var out:List[Int]=[]
// "DXBC"
out.push(68)
out.push(88)
out.push(66)
out.push(67)
// 16-byte digest
for _ in 0..16{
out.push(0)
}
// major=1, minor=0
out.push(1)
out.push(0)
out.push(0)
out.push(0)
let header_end=32+part_count*4
let part_stride=16
let total_size=header_end+part_count*part_stride
push_u32_le(mut out,total_size)
push_u32_le(mut out,part_count)
for i in 0..part_count{
push_u32_le(mut out,header_end+i*part_stride)
}
for i in 0..part_count{
// "PART"
out.push(80)
out.push(65)
out.push(82)
out.push(84)
push_u32_le(mut out,8)
for k in 0..8{
out.push((i+k)&255)
}
}
Bytes.of(out)
}

test "dxbc_parser_copy_returns_oom_cleanly_on_large_input"{
let big=build_large_dxbc(64)
// 0 bytes: fails on `parts = List.try_with_capacity(64)`
with testing.alloc_limit(0){
assert parse_dxbc(big)==err(ParseErr.Alloc(AllocErr.OutOfMemory))
}
// 536 bytes (= 24 + 64*8): `parts` succeeds, fails on `intervals = List.try_with_capacity(64)`
with testing.alloc_limit(536){
assert parse_dxbc(big)==err(ParseErr.Alloc(AllocErr.OutOfMemory))
}
// 1072 bytes (= 2 * 536): both capacities succeed, fails on first `try_push`
with testing.alloc_limit(1072){
assert parse_dxbc(big)==err(ParseErr.Alloc(AllocErr.OutOfMemory))
}
// 1500 bytes: fails mid-loop during the 64-part push loop
with testing.alloc_limit(1500){
assert parse_dxbc(big)==err(ParseErr.Alloc(AllocErr.OutOfMemory))
}
// 2096 bytes (= 2*536 + 2*64*8): exact budget for all 64 parts succeeds
with testing.alloc_limit(2096){
let res=parse_dxbc(big)
assert res.is_ok()
let c=res.unwrap()
assert c.parts.len()==64
assert c.parts[0].tag_byte==0
assert c.parts[63].tag_byte==63
assert testing.alloc_remaining()==some(0)
}
}

fn main(){}
"#;

#[test]
fn alloc_budget_works_on_interpreter_and_native_tests() {
    let dir = common::scratch("alloc_budget");
    let path = dir.join("budget_test.sq");
    fs::write(&path, ALLOC_BUDGET_TESTS).unwrap();
    let path_str = path.to_str().unwrap();

    // `siq check` must pass with zero diagnostics.
    let chk = Command::new(common::siq()).args(["check", "--json", path_str]).output().unwrap();
    assert!(
        chk.status.success(),
        "check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&chk.stdout),
        String::from_utf8_lossy(&chk.stderr)
    );

    // Interpreter tests (`siq test`).
    let interp = Command::new(common::siq()).args(["test", path_str]).output().unwrap();
    assert!(
        interp.status.success(),
        "siq test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&interp.stdout),
        String::from_utf8_lossy(&interp.stderr)
    );

    // Native tests (`siq test --native`).
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let native = Command::new(common::siq()).args(["test", "--native", path_str]).output().unwrap();
        let stdout = String::from_utf8_lossy(&native.stdout);
        let stderr = String::from_utf8_lossy(&native.stderr);
        assert!(
            native.status.success(),
            "siq test --native failed:\nstdout: {stdout}\nstderr: {stderr}"
        );
        assert!(!stdout.contains("interpreter:"), "expected all tests to run natively:\n{stdout}");
    }
}

/// The budget is active only while tests run, so `std.testing` outside a test block would make `siq run` and a built program behave differently:
/// every command refuses it.
#[test]
fn std_testing_outside_a_test_block_is_refused() {
    let dir = common::scratch("alloc_budget_refused");
    let cases = [
        ("in_main", "use std.testing\npub fn main() !stdio {\n    var xs: List[Int] = []\n    with testing.alloc_limit(0) {\n        print(\"{xs.try_push(own 1).is_ok()}\")\n    }\n}\n"),
        ("in_helper", "use std.testing\nfn tight() -> Bool {\n    testing.alloc_remaining().is_none()\n}\npub fn main() !stdio {\n    print(\"{tight()}\")\n}\n"),
        ("as_value", "use std.testing as t\npub fn main() !stdio {\n    let f = t.alloc_remaining\n    print(\"{f().is_none()}\")\n}\n"),
        ("as_type", "use std.testing\nfn keep(g: testing.AllocLimit) -> testing.AllocLimit {\n    g\n}\npub fn main() {}\n"),
    ];
    for (name, src) in cases {
        let path = dir.join(format!("{name}.sq"));
        fs::write(&path, src).unwrap();
        let exe = dir.join(format!("{name}.exe"));
        let path = path.to_str().unwrap();
        let exe = exe.to_str().unwrap();
        for args in [vec!["check", path], vec!["run", path], vec!["build", path, "-o", exe]] {
            let out = Command::new(common::siq()).args(&args).output().unwrap();
            let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(!out.status.success(), "{name}: {args:?} passed:\n{text}");
            assert!(text.contains("E0538"), "{name}: {args:?}:\n{text}");
        }
    }
}

/// Tasks share one budget: however they interleave, no more is granted than it holds, and nothing is lost when everything fits. A test that
/// fails inside a budget does not leave it for the next one.
const ALLOC_BUDGET_TASKS: &str = r#"use std.testing

fn one_push(_i:Int)->Int{
var xs:List[Int]=[]
if xs.try_push(own 1).is_ok(){
1
}else{
0
}
}

fn inputs()->List[Int]{
var v:List[Int]=[]
for i in 0..4000{
v.push(i)
}
v
}

test "no_more_than_the_budget_is_granted"{
let v=inputs()
for _round in 0..20{
with testing.alloc_limit(8000){
assert v.par_map(one_push).sum()==1000
assert testing.alloc_remaining()==some(0)
}
}
}

test "nothing_is_lost_when_all_fit"{
let v=inputs()
for _round in 0..20{
with testing.alloc_limit(32000){
assert v.par_map(one_push).sum()==4000
assert testing.alloc_remaining()==some(0)
}
}
}

fn main(){}
"#;

const ALLOC_BUDGET_LEAK: &str = r#"use std.testing

test "fails_inside_a_budget"{
with testing.alloc_limit(0){
assert 1==2
}
}

test "starts_without_a_budget"{
assert testing.alloc_remaining()==none
}

fn main(){}
"#;

#[test]
fn a_budget_holds_under_tasks_and_ends_with_its_test() {
    let dir = common::scratch("alloc_budget_tasks");
    let tasks = dir.join("tasks_test.sq");
    fs::write(&tasks, ALLOC_BUDGET_TASKS).unwrap();
    let leak = dir.join("leak_test.sq");
    fs::write(&leak, ALLOC_BUDGET_LEAK).unwrap();
    let native = cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))));
    for flags in [&[][..], &["--native"][..]] {
        if !flags.is_empty() && !native {
            continue;
        }
        let out = Command::new(common::siq()).arg("test").args(flags).arg(&tasks).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{flags:?}:\n{text}");
        assert!(!text.contains("interpreter:"), "expected all tests to run natively:\n{text}");
        let out = Command::new(common::siq()).arg("test").args(flags).args(["--jobs", "1"]).arg(&leak).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(text.contains("1 passed") && text.contains("1 failed"), "{flags:?}:\n{text}");
    }
}
