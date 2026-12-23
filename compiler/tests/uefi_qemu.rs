//! The `uefi-x86_64` images run by a real firmware: QEMU with OVMF (`tests/uefi/run_qemu.sh`). Skipped, with a line saying so, where
//! `qemu-system-x86_64` or OVMF is not installed (the script exits 77). On Windows the script runs in the WSL distribution that `SIQ_QEMU_WSL`
//! names (for example `Ubuntu`); without it the test is skipped there. What the in-process tests of `tests/uefi.rs` cannot show is here: the
//! firmware's loader accepts the image, the offsets in the system table are the real ones, the shell sees the status.

mod common;

use std::path::Path;
use std::process::Command;

/// Run `image` under the script with `env` added: `None` when the machine is not there, else (script status, standard output, standard error).
fn run_qemu_with(image: &Path, env: &[(&str, String)]) -> Option<(i32, String, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/uefi/run_qemu.sh");
    // The settings of the host that shares its emulator pass on to the script.
    let mut vars: Vec<(String, String)> = env.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    for k in ["SIQ_QEMU_LOCK", "SIQ_QEMU_LOCK_WAIT", "SIQ_OVMF_CODE", "SIQ_OVMF_VARS", "SIQ_QEMU"] {
        if let Ok(v) = std::env::var(k) {
            vars.push((k.to_string(), v));
        }
    }
    let o = if cfg!(windows) {
        let distro = std::env::var("SIQ_QEMU_WSL").ok().filter(|d| !d.is_empty())?;
        let mut cmd = Command::new("wsl");
        cmd.args(["-d", &distro, "--", "env"]);
        for (k, v) in &vars {
            cmd.arg(format!("{k}={v}"));
        }
        cmd.args(["bash", &wsl_path(&script), &wsl_path(image), "150"]).output().ok()?
    } else {
        Command::new("bash").envs(vars.iter().map(|(k, v)| (k.as_str(), v.as_str()))).arg(&script).arg(image).arg("150").output().ok()?
    };
    let code = o.status.code().unwrap_or(-1);
    if code == 77 {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    Some((code, String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))
}

/// `E:\x\y` is `/mnt/e/x/y` inside WSL (on Windows); a path elsewhere is itself.
fn wsl_path(p: &Path) -> String {
    if !cfg!(windows) {
        return p.to_string_lossy().into_owned();
    }
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_start_matches("//?/").to_string();
    match s.split_once(':') {
        Some((d, rest)) => format!("/mnt/{}{}", d.to_lowercase(), rest),
        None => s,
    }
}

fn run_qemu(image: &Path) -> Option<(i32, String, String)> {
    run_qemu_with(image, &[])
}

fn image(name: &str, src: &str) -> std::path::PathBuf {
    let bytes = common::build_target("t.sq", src, "uefi-x86_64", false).expect("the program checks").expect("the program builds");
    let dir = std::env::temp_dir().join(format!("siq-uefi-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.efi");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn firmware_runs_the_image_and_shows_its_text_and_status() {
    let cases = [
        ("hello", "fn main(){\nio.print(\"Hello from UEFI\")\nio.print(\"h\u{e9}llo \u{2713}\")\nio.write(\"a|\")\nio.print(\"b\\nc\")\n}\n", "Hello from UEFI\nh\u{e9}llo \u{2713}\na|b\nc\nuefi-status: 0x0\n"),
        ("exit", "use std.proc\nfn main(){\nio.print(\"before\")\nproc.exit(3)\n}\n", "before\nuefi-status: 0x3\n"),
        ("trap", "fn main(){\nlet xs=[1,2,3]\nlet n=xs.len()+4\nio.print(\"{xs[n]}\")\n}\n", "error: index 7 out of bounds for length 3\n  in main at t.sq:4\nuefi-status: 0x65\n"),
    ];
    for (name, src, want) in cases {
        let img = image(name, src);
        let Some((code, out, err)) = run_qemu(&img) else {
            let _ = std::fs::remove_dir_all(img.parent().unwrap());
            return;
        };
        let _ = std::fs::remove_dir_all(img.parent().unwrap());
        assert_eq!(code, 0, "{name}: {err}");
        assert_eq!(out, want, "{name}");
    }
}

/// The pixel (x, y) of a binary PPM (`P6`, what the monitor's `screendump` writes): (r, g, b).
fn ppm_pixel(ppm: &[u8], x: usize, y: usize) -> (u8, u8, u8) {
    // "P6\nW H\n255\n" then the bytes.
    let mut at = 0;
    let mut fields: Vec<String> = vec![];
    while fields.len() < 4 {
        while ppm[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !ppm[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(String::from_utf8_lossy(&ppm[start..at]).into_owned());
    }
    at += 1;
    let w: usize = fields[1].parse().unwrap();
    let o = at + (y * w + x) * 3;
    (ppm[o], ppm[o + 1], ppm[o + 2])
}

fn number_after(text: &str, key: &str) -> u64 {
    let at = text.find(key).unwrap_or_else(|| panic!("`{key}` is not in {text:?}"));
    text[at + key.len()..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

/// `std.uefi` on a real firmware (OVMF): the system table, the services and the memory map as the firmware has them, the loaded image, the ACPI pointer, a heap taken
/// from `AllocatePages`, the Graphics Output Protocol drawn into and read back by the monitor's `screendump` (`-vga std`, no window), a key sent over the monitor
/// (`sendkey`) and read, `exit_boot_services`, the framebuffer written after it, and a shutdown through `reset_system`. The stack's place in the memory map is measured.
#[test]
fn std_uefi_on_the_real_firmware() {
    let src = "use std.uefi
@arena(0)
fn main()!unsafe{
let st=uefi.system_table()
io.print(\"sig {st.hdr.signature} rev {st.hdr.revision} bs {uefi.boot_services().hdr.signature} rt {uefi.runtime_services().hdr.signature}\")
io.print(\"stack left {uefi.stack_left()}\")
var big:List[Int]=[]
for i in 0..1000000{
big.push(i)
}
io.print(\"heap {big.len()} {big[999999]} regions {uefi.heap_regions().len()} pool {uefi.heap_is_pool()}\")
match uefi.get_memory_map(){
ok(m)=>{
io.print(\"map n {m.len()} dsz {m.desc_size} ver {m.desc_version}\")
let sp=uefi.stack_pointer()
for e in m.entries(){
let end=e.phys_start+e.num_pages*4096
if sp>=e.phys_start and sp<end{
io.print(\"stack in {uefi.memory_type_name(e.kind.to[Int]())} pages {e.num_pages} below {sp-e.phys_start} above {end-sp}\")
}
}
}
err(e)=>io.print(\"map failed {e}\")
}
match uefi.loaded_image(){
ok(li)=>io.print(\"image {li.image_base>0} size {li.image_size} st {li.system_table==uefi.system_table_address()}\")
err(e)=>io.print(\"image failed {e}\")
}
match uefi.get_time(){
ok(t)=>io.print(\"time {t.year}\")
err(e)=>io.print(\"time failed {e}\")
}
match uefi.acpi_rsdp(){
some(a)=>io.print(\"rsdp sig {uefi.read_bytes(a,8)}\")
none=>io.print(\"no rsdp\")
}
match uefi.stall(1000){
ok(_)=>io.print(\"stall ok\")
err(e)=>io.print(\"stall {e}\")
}
match uefi.gop(){
ok(g)=>{
let fb=g.fb
io.print(\"gop {fb.width}x{fb.height} stride {fb.stride} fmt {fb.format} size {fb.size} mode {g.mode}/{g.max_mode} base {fb.base>0}\")
fb.fill(0x202020)
fb.fill_rect(10,10,100,50,0xFF0000)
fb.fill_rect(120,10,100,50,0x00FF00)
fb.fill_rect(230,10,100,50,0x0000FF)
io.print(\"sum {fb.checksum()} p {fb.pixel(20,20)} {fb.pixel(130,20)} {fb.pixel(240,20)}\")
io.print(\"drawn\")
let _=uefi.stall(4000000)
}
err(e)=>io.print(\"no gop {e}\")
}
io.print(\"waiting for key\")
match uefi.wait_for_key(){
ok(k)=>io.print(\"key {k.unicode} scan {k.scan_code}\")
err(e)=>io.print(\"key failed {e}\")
}
io.print(\"exiting\")
match uefi.gop(){
ok(g)=>{
let f=g.fb
match uefi.exit_boot_services(){
ok(_)=>{
f.fill_rect(400,10,100,50,0xFFFF00)
var last=-1
var ticks=0
while ticks<7{
match uefi.get_time(){
ok(u)=>{
if u.second.to[Int]()!=last{
last=u.second.to[Int]()
ticks+=1
}
}
err(_)=>{}
}
}
}
err(e)=>io.print(\"exit failed {e}\")
}
}
err(e)=>io.print(\"no gop for exit {e}\")
}
let _r=uefi.reset_system(uefi.RESET_SHUTDOWN,0)
}
";
    let img = image("std", src);
    let dir = img.parent().unwrap().to_path_buf();
    let (shot1, shot2) = (dir.join("shot1.ppm"), dir.join("shot2.ppm"));
    let monitor = format!("drawn::screendump {}|||waiting for key::@1 sendkey x|||exiting::@2 screendump {}", wsl_path(&shot1), wsl_path(&shot2));
    let Some((code, out, err)) = run_qemu_with(&img, &[("SIQ_QEMU_ARGS", "-vga std".to_string()), ("SIQ_QEMU_SHUTDOWN", "1".to_string()), ("SIQ_QEMU_MONITOR", monitor)]) else {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    let shots = (std::fs::read(&shot1), std::fs::read(&shot2));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "{err}\n{out}");
    // The header of each table is the specification's signature: "IBI SYST", "BOOTSERV", "RUNTSERV".
    assert!(out.contains("sig 6076298535811760713 rev "), "{out}");
    assert!(out.contains(" bs 6220110259551162178 rt 6220110259551098194"), "{out}");
    assert!(number_after(&out, "stack left ") > 60000 && number_after(&out, "stack left ") <= 65536, "{out}");
    assert!(out.contains("heap 1000000 999999 regions "), "{out}");
    assert!(number_after(&out, "heap 1000000 999999 regions ") >= 2, "the heap took pages from the firmware more than once: {out}");
    assert!(out.contains(" pool true"), "{out}");
    assert!(out.contains(" dsz 48 ver 1"), "{out}");
    assert!(number_after(&out, "map n ") > 10, "{out}");
    // The firmware's stack, as the memory map shows it: boot services data with the entry's stack pointer inside, at least the budget below it and a little above.
    assert!(out.contains("stack in BOOT_SERVICES_DATA"), "{out}");
    assert!(number_after(&out, " below ") >= 65536 && number_after(&out, " above ") < 16384, "{out}");
    assert!(out.contains("image true size ") && out.contains(" st true"), "{out}");
    assert!(number_after(&out, "time ") >= 2024, "{out}");
    assert!(out.contains("rsdp sig [82, 83, 68, 32, 80, 84, 82, 32]"), "RSD PTR : {out}");
    assert!(out.contains("stall ok"), "{out}");
    let (w, h) = (number_after(&out, "gop ") as i128, number_after(&out, &format!("gop {}x", number_after(&out, "gop "))) as i128);
    assert!(out.contains("fmt 1 ") || out.contains("fmt 0 "), "{out}");
    let rect = |c: i128| 5000 * (c - 0x202020);
    let want_sum = 0x202020 * w * h + rect(0xFF0000) + rect(0x00FF00) + rect(0x0000FF);
    assert!(out.contains(&format!("sum {want_sum} p 16711680 65280 255")), "the checksum the program read back: {out}");
    assert!(out.contains("key 120 scan 0"), "{out}");
    // What the monitor's screendump saw: the pattern, and after the exit the rectangle drawn with the framebuffer alone.
    let (s1, s2) = (shots.0.expect("the first screendump"), shots.1.expect("the second screendump"));
    for s in [&s1, &s2] {
        assert_eq!(ppm_pixel(s, 20, 20), (255, 0, 0));
        assert_eq!(ppm_pixel(s, 130, 20), (0, 255, 0));
        assert_eq!(ppm_pixel(s, 240, 20), (0, 0, 255));
        assert_eq!(ppm_pixel(s, 5, 5), (0x20, 0x20, 0x20));
    }
    assert_eq!(ppm_pixel(&s1, 410, 20), (0x20, 0x20, 0x20));
    assert_eq!(ppm_pixel(&s2, 410, 20), (255, 255, 0));
    assert!(!out.contains("exit failed") && !out.contains("no gop"), "{out}");
}

#[test]
fn the_stack_check_stops_a_deep_recursion_on_the_real_firmware() {
    let src = "use std.uefi
fn down(n:Int)->Int!unsafe{
if n==0{
uefi.stack_left()
}else{
1+down(n-1)
}
}
fn main()!unsafe{
io.print(\"left {uefi.stack_left()}\")
io.print(\"{down(10000000)}\")
}
";
    let img = image("stack", src);
    let Some((code, out, err)) = run_qemu(&img) else {
        let _ = std::fs::remove_dir_all(img.parent().unwrap());
        return;
    };
    let _ = std::fs::remove_dir_all(img.parent().unwrap());
    assert_eq!(code, 0, "{err}\n{out}");
    assert!(number_after(&out, "left ") > 60000, "{out}");
    assert!(out.contains("error: stack overflow: recursion too deep for the firmware's stack"), "{out}");
    assert!(out.contains("in down at t.sq:"), "{out}");
    assert!(out.ends_with("uefi-status: 0x65\n"), "{out}");
}

/// A kernel that leaves the firmware's stack (9.591): pages are taken below the stack limit, the limit is set to their low end plus a margin, the
/// program enters a function through `x86.fn_addr` and `x86.enter_user` with the top of the pages as `rsp` (the processor loads `ss:rsp` in long mode
/// at any privilege), and that function recurses until the check traps at the new limit (status 0x65).
const NEW_STACK: &str = "use std.uefi
use std.x86
fn down(n:Int)->Int!unsafe{
if n==0{
uefi.stack_left()
}else{
1+down(n-1)
}
}
fn on_new_stack()!stdio !unsafe{
unsafe{
let sp=uefi.stack_pointer()
let lim=uefi.stack_limit()
io.print(\"on the new stack: sp above limit {sp>lim} left {uefi.stack_left()}\")
io.print(\"{down(100000000)}\")
}
}
fn main()!ring0 !unsafe{
unsafe{
let old=uefi.stack_limit()
let base=match uefi.allocate_pages_below(old,64,uefi.LOADER_DATA){
ok(b)=>b
err(_)=>{
io.print(\"no pages\")
return
}
}
let top=base+262144
io.print(\"stack {base} {top} below the old limit {top<=old}\")
SETLIMIT
io.print(\"limit {uefi.stack_limit()-base}\")
// top-8: a function is entered as if a call had pushed its return address (rsp is 8 mod 16)
x86.enter_user(x86.fn_addr(on_new_stack),top-8,x86.read_rflags(),x86.read_cs().to[U64](),x86.read_ss().to[U64]())
}
}
";

#[test]
fn a_kernel_that_moves_to_its_own_stack_sets_the_limit_and_the_check_traps_at_it() {
    let src = NEW_STACK.replace("SETLIMIT", "uefi.set_stack_limit(base+16384)");
    let img = image("newstack", &src);
    let Some((code, out, err)) = run_qemu(&img) else {
        let _ = std::fs::remove_dir_all(img.parent().unwrap());
        return;
    };
    let _ = std::fs::remove_dir_all(img.parent().unwrap());
    assert_eq!(code, 0, "{err}\n{out}");
    assert!(!out.contains("no pages"), "{out}");
    assert!(out.contains("below the old limit true"), "{out}");
    assert!(out.contains("limit 16384\n"), "{out}");
    // On the new stack the first call-making function (`on_new_stack` itself) passes its check: the stack is 240 KiB above the limit it was given.
    let left = number_after(&out, "sp above limit true left ");
    assert!(left > 200_000 && left <= 262_144 - 16_384, "{out}");
    // The recursion goes on until the new limit, not the old one.
    assert!(out.contains("error: stack overflow: recursion too deep for the firmware's stack"), "{out}");
    assert!(out.contains("in down at t.sq:"), "{out}");
    assert!(out.ends_with("uefi-status: 0x65\n"), "{out}");
}

#[test]
fn without_the_new_limit_the_first_call_on_a_stack_below_the_old_one_traps() {
    // The same switch with the limit left where the entry put it: the stack is below it, so the first function that calls something stops the program.
    let src = NEW_STACK.replace("SETLIMIT", "");
    let img = image("newstack-old", &src);
    let Some((code, out, err)) = run_qemu(&img) else {
        let _ = std::fs::remove_dir_all(img.parent().unwrap());
        return;
    };
    let _ = std::fs::remove_dir_all(img.parent().unwrap());
    assert_eq!(code, 0, "{err}\n{out}");
    assert!(out.contains("below the old limit true"), "{out}");
    assert!(!out.contains("on the new stack"), "{out}");
    assert!(out.contains("error: stack overflow: recursion too deep for the firmware's stack"), "{out}");
    assert!(out.contains("in on_new_stack"), "{out}");
    assert!(out.ends_with("uefi-status: 0x65\n"), "{out}");
}

/// 64-bit FNV-1a of `bytes` (the program computes the same with `wrap_mul`).
fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for b in bytes {
        h = (h ^ *b as u64).wrapping_mul(1099511628211);
    }
    h
}

/// 9.588 on a real firmware: a file of the EFI system partition read and its checksum compared with the host's (a 300,000-byte file made of a pseudo-random sequence, so the
/// read goes in several pieces, and a small text file read in one call), a file made, written, read back; the volume's own `GetInfo` name and size; the same bytes read
/// to the address of pages the program allocated; timer events (a short one and a long one, `WaitForEvent` on both says which fired, `CheckEvent` before and after); a
/// variable set, read in two calls and deleted; `QueryMode` of every mode, a `Blt` fill read back through `Blt` and through the linear framebuffer; then the exit, a
/// `SetVirtualAddressMap` that keeps the firmware's mapping, the runtime services after it (`get_time`, a variable), the text after the exit on the serial line (9.589)
/// and a shutdown.
#[test]
fn std_uefi_reads_files_waits_for_timers_and_uses_variables_and_blt_on_the_real_firmware() {
    let src = r#"use std.uefi
fn fnv(b:List[U8])->U64{
var h:U64=14695981039346656037
for x in b{
h=(h^x.to[U64]()).wrap_mul(1099511628211)
}
h
}
fn main()!unsafe{
match uefi.open_volume(){
err(e)=>io.print("volume failed {e}")
ok(root)=>{
match root.open("kernel.bin",uefi.OPEN_READ){
err(e)=>io.print("open failed {e}")
ok(f)=>{
match f.info(){
ok(i)=>io.print("info {i.name} {i.file_size} {i.is_directory()}")
err(e)=>io.print("info failed {e}")
}
match f.read_all(){
ok(b)=>io.print("all {b.len()} {fnv(b)}")
err(e)=>io.print("read failed {e}")
}
match uefi.allocate_pages(1,uefi.LOADER_DATA){
ok(a)=>{
let _p=f.set_position(1000)
match f.read_to(a,5000){
ok(n)=>io.print("to {n} {fnv(uefi.read_bytes(a,n))}")
err(e)=>io.print("read_to failed {e}")
}
}
err(e)=>io.print("pages failed {e}")
}
let _c=f.close()
}
}
match uefi.read_file("hello.txt"){
ok(b)=>io.print("hello {b}")
err(e)=>io.print("hello failed {e}")
}
match root.open("made.txt",uefi.OPEN_CREATE){
ok(w)=>{
match w.write([111,107,10]){
ok(n)=>io.print("wrote {n}")
err(e)=>io.print("write failed {e}")
}
let _c=w.close()
}
err(e)=>io.print("create failed {e}")
}
match uefi.read_file("made.txt"){
ok(b)=>io.print("made {b}")
err(e)=>io.print("made failed {e}")
}
match root.open("nope.bin",uefi.OPEN_READ){
ok(_)=>io.print("found nope")
err(e)=>io.print("nope {e}")
}
let _r=root.close()
}
}
match uefi.timer_event(60000,false){
ok(slow)=>{
match uefi.timer_event(300,false){
ok(fast)=>{
match uefi.check_event(fast){
ok(b)=>io.print("before {b}")
err(e)=>io.print("check failed {e}")
}
match uefi.wait_for_events([slow,fast]){
ok(i)=>io.print("woke {i}")
err(e)=>io.print("wait failed {e}")
}
let _c1=uefi.close_event(fast)
}
err(e)=>io.print("fast failed {e}")
}
let _c2=uefi.close_event(slow)
}
err(e)=>io.print("slow failed {e}")
}
// A vendor of our own: the firmware refuses a name it does not know under the global variable GUID.
let g=uefi.guid("5a1c0de0-0000-4000-8000-0123456789ab")
let nv=uefi.VARIABLE_BOOTSERVICE_ACCESS|uefi.VARIABLE_RUNTIME_ACCESS
match uefi.set_variable("SiqTest",g,nv,[1,2,3,4,5,6,7,8,9]){
ok(_)=>io.print("var set")
err(e)=>io.print("var set failed {e}")
}
match uefi.get_variable("SiqTest",g){
ok(v)=>io.print("var {v.attributes} {v.data}")
err(e)=>io.print("var failed {e}")
}
match uefi.get_variable("PlatformLang",uefi.global_variable_guid()){
ok(v)=>io.print("lang {v.data.len()>0}")
err(e)=>io.print("lang {e}")
}
match uefi.set_variable("SiqGone",g,nv,[5]){
ok(_)=>{
match uefi.set_variable("SiqGone",g,0,[]){
ok(_)=>io.print("var deleted")
err(e)=>io.print("delete failed {e}")
}
}
err(e)=>io.print("gone set failed {e}")
}
match uefi.get_variable("SiqNone",g){
ok(_)=>io.print("var none found")
err(e)=>io.print("var none {e}")
}
match uefi.gop(){
err(e)=>io.print("no gop {e}")
ok(g2)=>{
var k=0
while k<g2.max_mode{
match g2.query_mode(k){
ok(m)=>io.print("mode {k} {m.width}x{m.height} format {m.format}")
err(e)=>io.print("mode {k} failed {e}")
}
k+=1
}
match g2.blt_fill(0x336699,10,10,40,20){
ok(_)=>{
io.print("blt filled")
let _s=uefi.stall(3000000)
}
err(e)=>io.print("blt failed {e}")
}
match g2.blt_from_video(12,12,2,2){
ok(px)=>io.print("blt read {px}")
err(e)=>io.print("blt read failed {e}")
}
io.print("linear {g2.fb.pixel(12,12)}")
}
}
match uefi.exit_boot_services(){
ok(m)=>{
match uefi.set_virtual_address_map_identity(m){
ok(_)=>io.print("vam ok")
err(e)=>io.print("vam failed {e}")
}
match uefi.get_time(){
ok(t)=>io.print("time {t.year>=2024}")
err(e)=>io.print("time failed {e}")
}
match uefi.get_variable("SiqTest",g){
ok(v)=>io.print("late var {v.data.len()}")
err(e)=>io.print("late var failed {e}")
}
// A write after the exit is the firmware's policy: a non-volatile variable may be written, a volatile one may not (it says so); both are printed, only the read is asserted.
match uefi.set_variable("SiqLate",g,uefi.VARIABLE_NON_VOLATILE|nv,[1,2]){
ok(_)=>io.print("late write ok")
err(e)=>io.print("late write {e}")
}
io.print("done")
}
err(e)=>io.print("exit failed {e}")
}
let _r=uefi.reset_system(uefi.RESET_SHUTDOWN,0)
}
"#;
    // The data: a sequence from a 64-bit LCG (the high bytes), so that no piece of it repeats.
    let mut x: u64 = 0x1234_5678_9ABC_DEF0;
    let kernel: Vec<u8> = (0..300_000)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 56) as u8
        })
        .collect();
    let img = image("files", src);
    let dir = img.parent().unwrap().to_path_buf();
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("kernel.bin"), &kernel).unwrap();
    std::fs::write(data.join("hello.txt"), b"hello").unwrap();
    // The monitor's `screendump` after the `Blt` fill: the rectangle is on the screen, not only in what the program reads back.
    let shot = dir.join("blt.ppm");
    let env = [
        ("SIQ_QEMU_ARGS", "-vga std".to_string()),
        ("SIQ_QEMU_SHUTDOWN", "1".to_string()),
        ("SIQ_QEMU_DATA", wsl_path(&data)),
        ("SIQ_QEMU_MONITOR", format!("blt filled::@1 screendump {}", wsl_path(&shot))),
    ];
    let Some((code, out, err)) = run_qemu_with(&img, &env) else {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    let ppm = std::fs::read(&shot);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "{err}\n{out}");
    let ppm = ppm.expect("the screendump of the monitor");
    assert_eq!(ppm_pixel(&ppm, 12, 12), (0x33, 0x66, 0x99), "the Blt fill is on the screen");
    assert_eq!(ppm_pixel(&ppm, 49, 29), (0x33, 0x66, 0x99));
    assert_ne!(ppm_pixel(&ppm, 50, 30), (0x33, 0x66, 0x99), "the rectangle ends where Blt was told to");
    let want_all = format!("all {} {}", kernel.len(), fnv64(&kernel));
    assert!(out.contains(&format!("info KERNEL.BIN {} false", kernel.len())) || out.contains(&format!("info kernel.bin {} false", kernel.len())), "{out}");
    assert!(out.contains(&want_all), "the checksum the program computed is the host's ({want_all}): {out}");
    assert!(out.contains(&format!("to 5000 {}", fnv64(&kernel[1000..6000]))), "{out}");
    assert!(out.contains("hello [104, 101, 108, 108, 111]"), "{out}");
    assert!(out.contains("wrote 3") && out.contains("made [111, 107, 10]"), "{out}");
    assert!(out.contains("nope EFI_NOT_FOUND"), "{out}");
    assert!(out.contains("before false") && out.contains("woke 1"), "{out}");
    assert!(out.contains("var set\nvar 6 [1, 2, 3, 4, 5, 6, 7, 8, 9]\n"), "{out}");
    assert!(out.contains("var deleted\nvar none EFI_NOT_FOUND"), "{out}");
    assert!(out.contains("mode 0 "), "{out}");
    assert!(out.contains("blt filled\nblt read [3368601, 3368601, 3368601, 3368601]\nlinear 3368601"), "{out}");
    // After the exit the lines are the program's own on COM1.
    assert!(out.contains("vam ok\ntime true\nlate var 9\n") && out.contains("\nlate write ") && out.ends_with("done\n"), "{out}");
    assert!(out.contains("var deleted\n"), "{out}");
    assert!(!out.contains("failed"), "{out}");
}
