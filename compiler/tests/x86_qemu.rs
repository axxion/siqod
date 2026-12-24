//! `std.x86` (9.580) on a processor: images that use the instructions run under QEMU with OVMF (`tests/uefi/run_qemu.sh`, with the
//! `isa-debug-exit` device so that an image can end the machine with a status of its own: `out8(0xF4, v)` gives QEMU's status `2v+1`) and print
//! what the instructions gave. What the byte tests of `tests/x86_encoding.rs` cannot show is here: the processor accepts the encodings and
//! the values are the machine's. Skipped, with a line saying so, where `qemu-system-x86_64` or OVMF is not installed (the script exits 77); on
//! Windows through the WSL distribution `SIQ_QEMU_WSL` names. A host that shares its emulator sets `SIQ_QEMU_LOCK` (a lock file inside the
//! distribution) and `SIQ_QEMU_LOCK_WAIT` (seconds): a run that cannot get the lock in time is skipped too.
//! An instruction that QEMU has no behaviour to observe for (`wbinvd`, `swapgs` with no user mode, `ltr` before a TSS, `syscall` without
//! `IA32_STAR`) is tested by its bytes only, and says so in the Log of item 9.580.

mod common;

use std::path::Path;
use std::process::Command;

/// The variables of the environment that the script reads, passed through to the distribution.
const FORWARDED: [&str; 6] = ["SIQ_QEMU_LOCK", "SIQ_QEMU_LOCK_WAIT", "SIQ_OVMF_CODE", "SIQ_OVMF_VARS", "SIQ_QEMU", "SIQ_QEMU_EXIT_DEVICE"];

/// Run `image` under the script with the exit device: `None` when the machine is not there, else (script status, standard output, standard error).
fn run_qemu(image: &Path) -> Option<(i32, String, String)> {
    run_qemu_for(image, None)
}

/// `run_qemu` with a time limit in seconds for the machine (the script's default is 90): for an image that is meant to stop and never ends the machine itself.
fn run_qemu_for(image: &Path, limit: Option<&str>) -> Option<(i32, String, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/uefi/run_qemu.sh");
    let mut vars: Vec<(String, String)> = vec![("SIQ_QEMU_EXIT_DEVICE".into(), "1".into())];
    for k in FORWARDED {
        if k != "SIQ_QEMU_EXIT_DEVICE" {
            if let Ok(v) = std::env::var(k) {
                if !v.is_empty() {
                    vars.push((k.into(), v));
                }
            }
        }
    }
    let o = if cfg!(windows) {
        let distro = std::env::var("SIQ_QEMU_WSL").ok().filter(|d| !d.is_empty())?;
        // `E:\x\y` is `/mnt/e/x/y` inside WSL.
        let wsl_path = |p: &Path| {
            let s = p.to_string_lossy().replace('\\', "/");
            let s = s.trim_start_matches("//?/").to_string();
            match s.split_once(':') {
                Some((d, rest)) => format!("/mnt/{}{}", d.to_lowercase(), rest),
                None => s,
            }
        };
        let mut args: Vec<String> = vec!["-d".into(), distro, "--".into(), "env".into()];
        for (k, v) in &vars {
            args.push(format!("{k}={v}"));
        }
        args.extend(["bash".into(), wsl_path(&script), wsl_path(image)]);
        args.extend(limit.map(|l| l.to_string()));
        Command::new("wsl").args(args).output().ok()?
    } else {
        let mut c = Command::new("bash");
        c.arg(&script).arg(image);
        c.args(limit);
        for (k, v) in &vars {
            c.env(k, v);
        }
        c.output().ok()?
    };
    let code = o.status.code().unwrap_or(-1);
    if code == 77 {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    Some((code, String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))
}

/// Build `src` for `uefi-x86_64`, run it, and give (the text it printed, the status QEMU ended with); `None` where the machine is not there.
fn run_image(name: &str, src: &str) -> Option<(String, i32)> {
    let bytes = common::build_target("t.sq", src, "uefi-x86_64", false).expect("the program checks").expect("the program builds");
    let dir = std::env::temp_dir().join(format!("siq-x86-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.efi");
    std::fs::write(&path, bytes).unwrap();
    let r = run_qemu(&path);
    let _ = std::fs::remove_dir_all(&dir);
    let (code, out, err) = r?;
    assert_eq!(code, 0, "{name}: {err}");
    let (text, last) = out.trim_end().rsplit_once('\n').expect("a text and a status");
    let status = last.strip_prefix("qemu-exit: ").unwrap_or_else(|| panic!("{name}: no exit status in {out:?}")).parse().unwrap();
    Some((format!("{text}\n"), status))
}

/// Group (a): the serial line status through `in8`, a byte written to the serial port with `out8`, the time-stamp counter, `cli` and `sti`, the
/// exit device. The line status of the 16550 has bit 5 (transmit holding register empty) and bit 6 (transmitter empty) set when idle.
#[test]
fn group_a_runs_under_qemu() {
    let src = "use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet lsr = x86.in8(0x3FD)\nio.print(\"lsr thr-empty {lsr & 32 == 32}\")\nlet a = x86.rdtsc()\nx86.pause()\nlet b = x86.rdtsc()\nio.print(\"tsc moved {b > a}\")\nx86.cli()\nx86.sti()\nio.print(\"cli sti done\")\nx86.out8(0x3F8, 81)\nx86.out8(0x3F8, 10)\nx86.out8(0xF4, 21)\n}\n}\n";
    let Some((text, status)) = run_image("group-a", src) else { return };
    assert_eq!(status, 43, "isa-debug-exit: 2 * 21 + 1");
    assert!(text.contains("lsr thr-empty true\n"), "{text}");
    assert!(text.contains("tsc moved true\n"), "{text}");
    assert!(text.contains("cli sti done\n"), "{text}");
    // The byte written to port 0x3F8 is on the serial line, after the line printed before it.
    assert!(text.contains("cli sti done\nQ\n"), "{text}");
}

/// Group (b): what `cpuid`, the model-specific registers and the control registers say in long mode under the firmware. `rdmsr` of
/// `IA32_APIC_BASE` (0x1B: bit 8 `BSP` on the boot processor) and `IA32_EFER` (0xC0000080: bit 10 `LMA`), `read_cr0` (`PE` bit 0, `PG` bit 31),
/// `read_cr3` non-zero, `cli` then `sti` seen in the flags (`IF` is bit 9), `invlpg` of a page that is mapped and the value read back unchanged,
/// `wrmsr` of the two gs bases and `swapgs` exchanging them (the bases are put back). `wbinvd` is run (QEMU does nothing for it): its test is its
/// bytes, as the Log of 9.580 says.
#[test]
fn group_b_runs_under_qemu() {
    let src = r#"use std.x86

fn word_text(v:U32)->Str{
var s=""
for i in 0..4{
let b=((v>>(8*i))&255).to[Int]()
s=s+"{Char.from_code(b)}"
}
s
}

fn main() !ring0 !unsafe {
unsafe {
let c = x86.cpuid(0, 0)
io.print("vendor {word_text(c.ebx)}{word_text(c.edx)}{word_text(c.ecx)}")
io.print("leaves {c.eax >= 1}")
let apic = x86.rdmsr(0x1B)
io.print("apic bsp {apic & 256 == 256}")
let efer = x86.rdmsr(0xC0000080)
io.print("efer lma {efer & 1024 == 1024}")
let cr0 = x86.read_cr0()
io.print("cr0 pe {cr0 & 1 == 1} pg {cr0 & 2147483648 == 2147483648}")
io.print("cr3 set {x86.read_cr3() != 0}")
io.print("cr8 {x86.read_cr8()}")
x86.cli()
let f1 = x86.read_rflags()
x86.sti()
let f2 = x86.read_rflags()
io.print("if after cli {f1 & 512 == 512} after sti {f2 & 512 == 512}")
let p:Ptr[U64] = Ptr.alloc(1)
p.write(77)
x86.invlpg(p.addr())
io.print("invlpg {p.read()}")
p.free()
let g = x86.rdmsr(0xC0000101)
let k = x86.rdmsr(0xC0000102)
x86.wrmsr(0xC0000101, 4369)
x86.wrmsr(0xC0000102, 8738)
x86.swapgs()
let g2 = x86.rdmsr(0xC0000101)
let k2 = x86.rdmsr(0xC0000102)
x86.swapgs()
x86.wrmsr(0xC0000101, g)
x86.wrmsr(0xC0000102, k)
io.print("swapgs {g2} {k2}")
x86.wbinvd()
io.print("wbinvd ran")
x86.out8(0xF4, 21)
}
}
"#;
    let Some((text, status)) = run_image("group-b", src) else { return };
    assert_eq!(status, 43, "isa-debug-exit: 2 * 21 + 1");
    let vendor = text.lines().find_map(|l| l.strip_prefix("vendor ")).expect("a vendor line");
    // TCG says `TCGTCGTCGTCG`, KVM the host's.
    assert!(["TCGTCGTCGTCG", "GenuineIntel", "AuthenticAMD"].contains(&vendor), "{text}");
    for want in ["leaves true\n", "apic bsp true\n", "efer lma true\n", "cr0 pe true pg true\n", "cr3 set true\n", "if after cli false after sti true\n", "invlpg 77\n", "swapgs 8738 4369\n", "wbinvd ran\n"] {
        assert!(text.contains(want), "{want:?} not in {text}");
    }
}

/// Group (c): `sgdt` and `sidt` of the firmware's tables (limits non-zero), `lgdt` of a copy of the firmware's GDT followed by `reload_cs` and the
/// loads of the data segment registers (`sgdt` then gives the copy's address, and the code goes on), the original table put back, the `lock` forms
/// over a word. `ltr` (no TSS yet), `lldt` and a different `lidt` have no behaviour to see before an interrupt: their test is the bytes.
#[test]
fn group_c_runs_under_qemu() {
    let src = r#"use std.x86

fn main() !ring0 !unsafe {
unsafe {
let d:Ptr[x86.Dtr] = Ptr.alloc(1)
x86.sgdt(d)
let g = d.read()
x86.sidt(d)
let i = d.read()
io.print("gdt limit set {g.limit > 0} idt limit set {i.limit > 0}")
let n = g.limit.to[Int]() + 1
let copy:Ptr[U8] = Ptr.alloc(n)
let src:Ptr[U8] = Ptr.from_addr(g.base)
for k in 0..n {
copy.offset(k).write(src.offset(k).read())
}
let cs = x86.read_cs()
let ds = x86.read_ds()
let ss = x86.read_ss()
x86.lgdt(copy.addr(), g.limit)
x86.reload_cs(cs)
x86.load_ds(ds)
x86.load_es(ds)
x86.load_ss(ss)
x86.sgdt(d)
let moved = d.read()
io.print("gdt is the copy {moved.base == copy.addr()} limit same {moved.limit == g.limit} cs same {x86.read_cs() == cs}")
x86.lgdt(g.base, g.limit)
x86.reload_cs(cs)
x86.sgdt(d)
io.print("gdt back {d.read().base == g.base}")
copy.free()
d.free()
let w:Ptr[U64] = Ptr.alloc(1)
let ok = x86.cas(w, 0, 5)
let bad = x86.cas(w, 0, 6)
let o = x86.fetch_add(w, 3)
let x = x86.xchg(w, 9)
io.print("cas {ok} {bad} fetch_add {o} xchg {x} now {w.read()}")
w.free()
x86.out8(0xF4, 21)
}
}
"#;
    let Some((text, status)) = run_image("group-c", src) else { return };
    assert_eq!(status, 43, "isa-debug-exit: 2 * 21 + 1");
    for want in [
        "gdt limit set true idt limit set true\n",
        "gdt is the copy true limit same true cs same true\n",
        "gdt back true\n",
        "cas true false fetch_add 5 xchg 8 now 9\n",
    ] {
        assert!(text.contains(want), "{want:?} not in {text}");
    }
}

/// 9.581: `@interrupt(N)` handlers under OVMF. An IDT of four gates is loaded (with `cli`; the firmware's table is put back), then `int3` (vector 3,
/// no error code, `rip` is the next instruction), a divide by zero (vector 0: `div rcx`, 3 bytes, the handler steps over it), a write to an address
/// no page table maps (vector 14 with an error code: write bit set, page not present, `cr2` the address; the handler steps over the 2-byte store) and `ud2`
/// (vector 6, stepped over). Each handler adds to a record in a table the GS base points to (a kernel's per-processor pointer) and the main program
/// prints the records. Eight values the main program holds across the exceptions (in the registers the allocator gave them, caller-saved and
/// callee-saved) are intact after all four: the entry saves everything.
#[test]
fn interrupts_run_under_qemu() {
    let src = r#"use std.x86

fn note(slot:Int, f:Ptr[x86.InterruptFrame], code:U64) !ring0 !unsafe !noalloc !nopanic {
unsafe {
let t:Ptr[U64] = Ptr.from_addr(x86.rdmsr(0xC0000101))
let r = t.offset(slot.wrap_mul(4))
r.write(r.read().wrap_add(1))
r.offset(1).write(x86.frame_rip(f))
r.offset(2).write(code)
r.offset(3).write(x86.read_cr2())
}
}

@interrupt(3)
fn on_breakpoint(f:Ptr[x86.InterruptFrame]) !ring0 !unsafe !noalloc !nopanic {
note(0, f, 0)
}

@interrupt(0)
fn on_divide(f:Ptr[x86.InterruptFrame]) !ring0 !unsafe !noalloc !nopanic {
note(1, f, 0)
x86.frame_set_rip(f, x86.frame_rip(f).wrap_add(3))
}

@interrupt(14)
fn on_page_fault(f:Ptr[x86.InterruptFrame], code:U64) !ring0 !unsafe !noalloc !nopanic {
note(2, f, code)
x86.frame_set_rip(f, x86.frame_rip(f).wrap_add(2))
}

@interrupt(6)
fn on_invalid_opcode(f:Ptr[x86.InterruptFrame]) !ring0 !unsafe !noalloc !nopanic {
note(3, f, 0)
x86.frame_set_rip(f, x86.frame_rip(f).wrap_add(2))
}

fn main() !ring0 !unsafe {
unsafe {
let t:Ptr[U64] = Ptr.alloc(24)
let gs = x86.rdmsr(0xC0000101)
x86.wrmsr(0xC0000101, t.addr())
let saved:Ptr[x86.Dtr] = Ptr.alloc(1)
x86.sidt(saved)
let old = saved.read()
let idt = x86.Idt.new()
let cs = x86.read_cs()
idt.set(3, x86.handler_addr(on_breakpoint), cs, 0, x86.GATE_INTERRUPT, 0)
idt.set(0, x86.handler_addr(on_divide), cs, 0, x86.GATE_INTERRUPT, 0)
idt.set(14, x86.handler_addr(on_page_fault), cs, 0, x86.GATE_INTERRUPT, 0)
idt.set(6, x86.handler_addr(on_invalid_opcode), cs, 0, x86.GATE_INTERRUPT, 0)
let a = x86.rdtsc()
let b = a.wrap_mul(3)
let c = a.wrap_add(12345)
let d = a.wrap_mul(7).wrap_add(1)
let e = a.wrap_add(99)
let f = a.wrap_mul(11)
let g = a.wrap_add(777)
let h = a.wrap_mul(13).wrap_add(5)
t.offset(16).write(a)
t.offset(17).write(b)
t.offset(18).write(c)
t.offset(19).write(d)
t.offset(20).write(e)
t.offset(21).write(f)
t.offset(22).write(g)
t.offset(23).write(h)
x86.cli()
idt.load()
asm("int3")
let q = x86.udiv(7, 0)
let bad:Ptr[U8] = Ptr.from_addr(0x700000000000)
bad.write_volatile(1)
x86.ud2()
x86.lidt(old.base, old.limit)
x86.wrmsr(0xC0000101, gs)
x86.sti()
io.print("int3 {t.read()} rip set {t.offset(1).read() != 0}")
io.print("divide {t.offset(4).read()} code {t.offset(6).read()}")
io.print("page fault {t.offset(8).read()} code {t.offset(10).read()} cr2 {t.offset(11).read() == 0x700000000000}")
io.print("invalid opcode {t.offset(12).read()}")
let kept = a == t.offset(16).read() and b == t.offset(17).read() and c == t.offset(18).read() and d == t.offset(19).read() and e == t.offset(20).read() and f == t.offset(21).read() and g == t.offset(22).read() and h == t.offset(23).read()
io.print("registers kept {kept} {q}")
x86.out8(0xF4, 21)
}
}
"#;
    let Some((text, status)) = run_image("interrupts", src) else { return };
    assert_eq!(status, 43, "isa-debug-exit: 2 * 21 + 1: {text}");
    for want in [
        "int3 1 rip set true\n",
        "divide 1 code 0\n",
        // The error code of the page fault: bit 1 (write) set, bit 0 (present) clear.
        "page fault 1 code 2 cr2 true\n",
        "invalid opcode 1\n",
        // The divide was stepped over, so `rax` came back as it was before it: the dividend, 7.
        "registers kept true 7\n",
    ] {
        assert!(text.contains(want), "{want:?} not in {text}");
    }
}

/// 9.581 (d): a timer interrupt. The 8259 pair is given base vector 0x20, all lines but IRQ0 are masked, the PIT (channel 0, mode 2, about 100 Hz)
/// is the source, and the handler of vector 32 counts and sends the end of interrupt; the main loop `hlt`s until the counter reads 10. The
/// interrupt flag is clear before the table is loaded and the lines are masked again, and the firmware's table put back, before anything is printed.
#[test]
fn a_timer_interrupt_fires_ten_times_under_qemu() {
    let src = r#"use std.x86

@interrupt(32)
fn on_tick() !ring0 !unsafe !noalloc !nopanic {
unsafe {
let t:Ptr[U64] = Ptr.from_addr(x86.rdmsr(0xC0000101))
t.write_volatile(t.read_volatile().wrap_add(1))
x86.out8(0x20, 32)
}
}

fn main() !ring0 !unsafe {
unsafe {
let t:Ptr[U64] = Ptr.alloc(2)
let gs = x86.rdmsr(0xC0000101)
x86.wrmsr(0xC0000101, t.addr())
let saved:Ptr[x86.Dtr] = Ptr.alloc(1)
x86.sidt(saved)
let old = saved.read()
let idt = x86.Idt.new()
idt.set(32, x86.handler_addr(on_tick), x86.read_cs(), 0, x86.GATE_INTERRUPT, 0)
x86.cli()
idt.load()
x86.out8(0x20, 17)
x86.out8(0xA0, 17)
x86.out8(0x21, 32)
x86.out8(0xA1, 40)
x86.out8(0x21, 4)
x86.out8(0xA1, 2)
x86.out8(0x21, 1)
x86.out8(0xA1, 1)
x86.out8(0x21, 254)
x86.out8(0xA1, 255)
x86.out8(0x43, 52)
x86.out8(0x40, 156)
x86.out8(0x40, 46)
x86.sti()
var waits = 0
while t.read_volatile() < 10 {
x86.hlt()
waits += 1
}
x86.cli()
x86.out8(0x21, 255)
x86.out8(0xA1, 255)
x86.lidt(old.base, old.limit)
x86.wrmsr(0xC0000101, gs)
x86.sti()
io.print("ticks counted {t.read() >= 10 and t.read() < 14} woke {waits >= 1}")
x86.out8(0xF4, 21)
}
}
"#;
    let Some((text, status)) = run_image("timer", src) else { return };
    assert_eq!(status, 43, "isa-debug-exit: 2 * 21 + 1: {text}");
    assert!(text.contains("ticks counted true woke true\n"), "{text}");
}

/// 9.589: text after `exit_boot_services`. The console protocol is gone, and `io.print` writes to COM1 by itself: the line comes with a carriage return before the line feed
/// (the script removes it), the 16550 is programmed once at the first byte, `uefi.set_serial_after_exit(false)` silences it and `true` brings it back, `std.serial` writes
/// the same port (a string, one byte, 16 hexadecimal digits, a decimal number, the line status) and a text of several kilobytes arrives whole (the transmitter's
/// readiness is waited for, byte by byte). The machine ends through `isa-debug-exit`.
#[test]
fn text_after_the_exit_goes_to_serial() {
    let src = r#"use std.uefi
use std.x86
use std.serial
fn main()!unsafe!ring0{
io.print("before the exit")
match uefi.exit_boot_services(){
err(e)=>io.print("exit failed {e}")
ok(_)=>{
io.print("first line after the exit")
io.write("no newline|")
io.print("accents \u{e9}\u{20ac} and a line\nbreak")
uefi.set_serial_after_exit(false)
io.print("this line is silenced")
uefi.set_serial_after_exit(true)
io.print("loud again {uefi.serial_after_exit()}")
unsafe{
serial.write("serial string\n")
serial.put(65)
serial.newline()
serial.hex(0xDEADBEEF01234567)
serial.newline()
serial.dec(18446744073709551615)
serial.newline()
serial.dec(0)
serial.newline()
serial.dec(1005)
serial.newline()
io.print("ready {serial.ready()}")
}
var big=""
for k in 0..400{
big="{big}0123456789abcdefghijklmnopqrstuvwxyz-{k}\n"
}
io.write(big)
io.print("end of the big text")
unsafe{
x86.out8(0xF4,7)
}
}
}
}
"#;
    let Some((text, status)) = run_image("serial-after-exit", src) else { return };
    assert_eq!(status, 15, "isa-debug-exit: 2 * 7 + 1");
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| *l == "first line after the exit").unwrap_or_else(|| panic!("{text}"));
    assert_eq!(&lines[at..at + 4], &["first line after the exit", "no newline|accents \u{e9}\u{20ac} and a line", "break", "loud again true"], "{text}");
    assert!(!text.contains("silenced"), "{text}");
    assert_eq!(&lines[at + 4..at + 9], &["serial string", "A", "DEADBEEF01234567", "18446744073709551615", "0"], "{text}");
    assert_eq!(lines[at + 9], "1005");
    assert_eq!(lines[at + 10], "ready true");
    for k in 0..400 {
        assert_eq!(lines[at + 11 + k], format!("0123456789abcdefghijklmnopqrstuvwxyz-{k}"), "line {k}");
    }
    assert_eq!(lines[at + 411], "end of the big text");
    // The text before the exit came through the firmware's console, the same line.
    assert!(text.contains("before the exit\n"), "{text}");
}

/// 9.590: the default trap of the interrupt table. Each image loads an IDT with `x86_traps.install`, asks the trap to end the machine through `isa-debug-exit` after it has
/// written its line (`exit_on_trap(5)`: status 11), and makes an exception: `int3` (3, no error code, `rip` after it), a divide error (0), `ud2` (6), a store to an address no
/// page maps (14: the error code says a write to a page not present, `cr2` is the address) and a store to a non-canonical address (13: error code 0). The line has the vector,
/// its name, the error code where the exception has one, `rip` and `cr2`; `rip` is inside the image. One image sets a handler of its own on vector 3 after `install`: it wins (its
/// text comes first) and the next exception, `ud2`, still reaches the trap. Interrupts are turned off before the table is loaded (the firmware's own timer would find no gate).
fn trap_image(name: &str, trigger: &str, extra: &str) -> Option<(String, i32)> {
    let exit = "x86_traps.exit_on_trap(5)";
    let src = format!(
        "use std.x86
use std.x86_traps
use std.serial
{extra}
fn main()!unsafe!ring0{{
io.print(\"go\")
unsafe{{
let idt=x86.Idt.new()
x86.cli()
x86_traps.install(idt)
{exit}
{trigger}
io.print(\"unreachable\")
}}
}}
"
    );
    run_image(name, &src)
}

fn parse_trap(text: &str, vector: u32, name: &str) -> (Option<u64>, u64, u64) {
    let line = text.lines().find(|l| l.starts_with(&format!("exception {vector} ({name})"))).unwrap_or_else(|| panic!("no trap line for {vector} {name}: {text}"));
    let hex = |key: &str| -> Option<u64> {
        let at = line.find(&format!(" {key} 0x"))?;
        Some(u64::from_str_radix(&line[at + key.len() + 4..at + key.len() + 20], 16).unwrap_or_else(|_| panic!("{line}")))
    };
    assert_eq!(line.matches("0x").count(), if hex("code").is_some() { 3 } else { 2 }, "{line}");
    (hex("code"), hex("rip").unwrap(), hex("cr2").unwrap())
}

#[test]
fn the_default_trap_reports_each_exception_and_stops_the_machine() {
    let cases: [(&str, &str, u32, &str, Option<u64>); 5] = [
        ("trap-int3", "asm(\"int3\")", 3, "breakpoint", None),
        ("trap-div", "let q=x86.udiv(7,0)\nio.print(\"{q}\")", 0, "divide error", None),
        ("trap-ud2", "x86.ud2()", 6, "invalid opcode", None),
        ("trap-pf", "let p:Ptr[U64]=Ptr.from_addr(0x700000000000)\np.write(1)", 14, "page fault", Some(2)),
        ("trap-gp", "let p:Ptr[U64]=Ptr.from_addr(0x8000000000000000)\np.write(1)", 13, "general protection", Some(0)),
    ];
    for (name, trigger, vector, vname, code) in cases {
        let Some((text, status)) = trap_image(name, trigger, "") else { return };
        assert_eq!(status, 11, "{name}: isa-debug-exit 2 * 5 + 1: {text}");
        let (got_code, rip, cr2) = parse_trap(&text, vector, vname);
        assert_eq!(got_code, code, "{name}: {text}");
        assert!(rip > 0x100000 && rip < 0x1_0000_0000, "{name}: rip {rip:#x} is not an address of the image: {text}");
        if vector == 14 {
            assert_eq!(cr2, 0x700000000000, "{name}: {text}");
        }
        // Nothing is written after the line but the exit: the machine stopped, it did not go on to print.
        assert!(!text.contains("unreachable"), "{name}: {text}");
    }
}

#[test]
fn a_handler_set_after_install_wins_and_the_traps_stay_for_the_other_vectors() {
    let extra = r#"@interrupt(3)
fn mine(f:Ptr[x86.InterruptFrame]) !ring0 !unsafe !noalloc !nopanic {
serial.hex(0xBEEF)
serial.newline()
}
"#;
    let trigger = "idt.set(3, x86.handler_addr(mine), x86.read_cs(), 0, x86.GATE_INTERRUPT, 0)\nasm(\"int3\")\nserial.hex(0xCAFE)\nserial.newline()\nx86.ud2()";
    let Some((text, status)) = trap_image("trap-own", trigger, extra) else { return };
    assert_eq!(status, 11, "{text}");
    let own = text.find("000000000000BEEF").unwrap_or_else(|| panic!("{text}"));
    let back = text.find("000000000000CAFE").unwrap_or_else(|| panic!("the program went on after the handler returned: {text}"));
    let trap = text.find("exception 6 (invalid opcode)").unwrap_or_else(|| panic!("{text}"));
    assert!(own < back && back < trap, "{text}");
    assert!(!text.contains("exception 3"), "the trap of vector 3 was replaced: {text}");
}

/// 9.590: the shipped default. With no `exit_on_trap` the trap writes its line and stops with `cli; hlt` for ever: the machine does not end, the script's time limit (20 s)
/// does, and it says so with its status 1 and the serial text on its standard error. The line is there, the statement after the exception was not reached, and the machine is
/// still stopped (no triple fault: with `-no-reboot` a reset would have ended QEMU at once, with a status that is not the timeout's).
#[test]
fn the_trap_with_no_exit_byte_halts_for_ever() {
    let src = "use std.x86\nuse std.x86_traps\n\nfn main()!unsafe!ring0{\nio.print(\"go\")\nunsafe{\nlet idt=x86.Idt.new()\nx86.cli()\nx86_traps.install(idt)\nx86.ud2()\nio.print(\"unreachable\")\n}\n}\n";
    let bytes = common::build_target("t.sq", src, "uefi-x86_64", false).expect("the program checks").expect("the program builds");
    let dir = std::env::temp_dir().join(format!("siq-x86-{}-halt", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.efi");
    std::fs::write(&path, bytes).unwrap();
    let r = run_qemu_for(&path, Some("25"));
    let _ = std::fs::remove_dir_all(&dir);
    let Some((code, out, err)) = r else { return };
    assert_eq!(code, 1, "the machine does not end by itself: {out} {err}");
    assert!(err.contains("exception 6 (invalid opcode) rip 0x"), "{err}");
    assert!(err.contains("qemu exit 124"), "the time limit ended it, not a reset: {err}");
    assert!(!err.contains("unreachable"), "{err}");
}

/// 9.637: a `syscall` entry written in Siqod. `lstar_entry` is `@naked` (no prologue: `swapgs`, the stack of the kernel from the per-processor block, the registers saved, a call of
/// an ordinary handler by the compiler's convention, `sysretq`); `user_main` is the program of Ring 3, also naked: it reads its own `cs` (the privilege level is 3), asks the kernel to add
/// 40 and 3 less one through a system call, and exits with the sum. The kernel counts both calls in a word of the block through `x86.gs_read` and `x86.gs_write`, and ends the machine with
/// the status 42 only if the sum is right and the count is two: QEMU's status is `2 * 42 + 1`. The test makes a GDT in the order `IA32_STAR` derives its selectors from, sets
/// `EFER.SCE`, `STAR`, `LSTAR`, `SFMASK` and `KERNEL_GS_BASE`, takes the supervisor protections (`CR4.SMEP`, `SMAP`, `CR0.WP`) off, and makes the three pages it needs user pages in the
/// firmware's page tables (the `U/S` bit at every level of the walk).
#[test]
fn a_naked_lstar_entry_serves_a_ring_3_program_under_qemu() {
    let src = r#"use std.x86
use std.uefi

// The IA32_LSTAR entry: no prologue, no epilogue. On entry rax is the number, rdi rsi rdx r10 the arguments, rcx the user rip and r11 its flags, and rsp is still the user's.
@naked
fn lstar_entry() !ring0 !unsafe !noalloc !nopanic {
  unsafe {
    x86.swapgs()
    asm("mov gs:[0xA0], rsp; mov rsp, gs:[0xA8]")
    asm("push rcx; push r11")
    asm("mov r8, r10; mov rcx, rdx; mov rdx, rsi; mov rsi, rdi; mov rdi, rax")
    asm("call on_syscall")
    asm("pop r11; pop rcx; mov rsp, gs:[0xA0]")
    x86.swapgs()
    asm("sysretq")
  }
}

fn on_syscall(num: U64, a0: U64, a1: U64, a2: U64, a3: U64) -> U64 !ring0 !unsafe !noalloc !nopanic {
  unsafe {
    let n = x86.gs_read(0xB0).wrap_add(1)
    x86.gs_write(0xB0, n)
    if num == 7 {
      return a0.wrap_add(a1).wrap_sub(1)
    }
    if num == 0 {
      if a0 == 42 and n == 2 {
        x86.out8(0xF4, 42)
      }
      x86.out8(0xF4, 1)
    }
    0
  }
}

// The program of Ring 3: asks the processor for its own privilege level, adds through the kernel, exits with the sum.
@naked
fn user_main() !ring0 !unsafe !noalloc !nopanic {
  unsafe {
    asm("mov rax, cs; and rax, 3; mov rsi, rax; mov rdi, 40; mov rax, 7; syscall")
    asm("mov rdi, rax; mov rax, 0; syscall; ud2")
  }
}

fn make_user(addr: U64) !ring0 !unsafe {
  unsafe {
    var table = x86.read_cr3() & 0x000FFFFFFFFFF000
    var shift = 39
    while shift >= 12 {
      let e: Ptr[U64] = Ptr.from_addr(table + ((addr >> shift) & 511) * 8)
      let v = e.read()
      e.write(v | 4)
      if (v & 1) == 0 or (shift > 12 and (v & 128) != 0) {
        break
      }
      table = v & 0x000FFFFFFFFFF000
      shift -= 9
    }
    x86.invlpg(addr)
  }
}

fn main() !ring0 !unsafe {
  unsafe {
    uefi.disable_stack_check()
    x86.cli()
    // No supervisor-mode protection against the user pages: the test makes pages of the image user pages.
    x86.write_cr4(x86.read_cr4() & ~(3 << 20))
    x86.write_cr0(x86.read_cr0() & ~(1 << 16))
    let user_code = x86.fn_addr(user_main)
    make_user(user_code)
    make_user(user_code + 4096)
    let stack_mem: Ptr[U8] = Ptr.alloc(16384)
    let stack_top = (stack_mem.addr() + 12288) & ~4095
    make_user(stack_top - 4096)
    let kstack: Ptr[U8] = Ptr.alloc(65536)
    let kstack_top = (kstack.addr() + 65536) & ~15
    let block: Ptr[U64] = Ptr.alloc(64)
    for k in 0..64 {
      block.offset(k).write(0)
    }
    block.offset(0xA8 / 8).write(kstack_top)
    // GDT: null, kernel code, kernel data, a user slot, user data, user code (the order sysret derives its selectors from)
    let gdt: Ptr[U64] = Ptr.alloc(8)
    gdt.write(0)
    gdt.offset(1).write(0x00AF9A000000FFFF)
    gdt.offset(2).write(0x00CF92000000FFFF)
    gdt.offset(3).write(0x00CFF2000000FFFF)
    gdt.offset(4).write(0x00CFF2000000FFFF)
    gdt.offset(5).write(0x00AFFA000000FFFF)
    // The firmware is called for the last time here: a firmware call (the print, an allocation) turns the interrupts on again, and once this GDT is loaded
    // a timer tick cannot be delivered (the firmware's IDT names its own code selector, 0x38, past the limit: a triple fault).
    io.print("entering ring 3")
    x86.cli()
    x86.lgdt(gdt.addr(), 47)
    x86.reload_cs(0x08)
    x86.load_ds(0x10)
    x86.load_es(0x10)
    x86.load_ss(0x10)
    x86.wrmsr(0xC0000080, x86.rdmsr(0xC0000080) | 1)
    x86.wrmsr(0xC0000081, (0x18 << 48) | (0x08 << 32))
    x86.wrmsr(0xC0000082, x86.fn_addr(lstar_entry))
    x86.wrmsr(0xC0000084, 0x40700)
    x86.wrmsr(0xC0000101, 0)
    x86.wrmsr(0xC0000102, block.addr())
    x86.enter_user(user_code, stack_top, 0x002, 0x2B, 0x23)
  }
}
"#;
    let Some((text, status)) = run_image("lstar", src) else { return };
    assert_eq!(status, 85, "isa-debug-exit: 2 * 42 + 1 (the sum came back through sysretq and the second call saw the count): {text}");
    assert!(text.contains("entering ring 3\n"), "{text}");
}
