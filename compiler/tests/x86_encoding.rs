//! `std.x86` (9.580): the privileged instructions of x86-64 as typed functions. No hardware is needed for what is tested here: the code
//! generator turns each call into the instruction, so the test compiles a program that calls them in a known order for `--target freestanding`
//! (a static ELF) and `--target uefi-x86_64` (a PE) and looks for the bytes of each instruction in the image, in that order (a pure encoder:
//! the bytes come from the opcode tables of the Intel manual, written out in `ROWS` below and cross-checked once with GNU `as` and `objdump`,
//! see the Log of item 9.580). What only a processor shows (what `cpuid` says, a model-specific register) is `tests/x86_qemu.rs`.
//! Also tested: the refusals (`E0218` on every other target, the missing `unsafe { }` block, the missing `!ring0`), `!noalloc !nopanic`
//! accepted, the interpreter stopping at the call, and that an instruction is a barrier for the memory accesses around it.

mod common;

/// One instruction: the source of the call (inside `unsafe { }` of a function that declares `!ring0 !unsafe`) and the bytes the image holds for it.
struct Row {
    call: &'static str,
    bytes: &'static [u8],
}

const fn row(call: &'static str, bytes: &'static [u8]) -> Row {
    Row { call, bytes }
}

/// Group (a): port instructions, `hlt cli sti pause`, `rdtsc`. Ports above 255 take the `dx` form (`mov edx, port` before it), below the
/// `imm8` form; the result of `in` is zero-extended by an `xor eax, eax` before it (so the bytes of a window start with `31 C0`).
fn group_a() -> Vec<Row> {
    vec![
        row("x86.out8(0xF4, 1)", &[0xE6, 0xF4]),
        row("x86.out16(0x60, 7)", &[0x66, 0xE7, 0x60]),
        row("x86.out32(0x80, 9)", &[0xE7, 0x80]),
        row("let a0 = x86.in8(0x60)", &[0x31, 0xC0, 0xE4, 0x60]),
        row("let a1 = x86.in16(0x61)", &[0x31, 0xC0, 0x66, 0xE5, 0x61]),
        row("let a2 = x86.in32(0x62)", &[0x31, 0xC0, 0xE5, 0x62]),
        row("x86.out8(0x3F8, 65)", &[0xBA, 0xF8, 0x03, 0x00, 0x00, 0xEE]),
        row("x86.out16(0x3F8, 66)", &[0xBA, 0xF8, 0x03, 0x00, 0x00, 0x66, 0xEF]),
        row("x86.out32(0xCF8, 67)", &[0xBA, 0xF8, 0x0C, 0x00, 0x00, 0xEF]),
        row("let b0 = x86.in8(0x3FD)", &[0x31, 0xC0, 0xBA, 0xFD, 0x03, 0x00, 0x00, 0xEC]),
        row("let b1 = x86.in16(0x3FE)", &[0x31, 0xC0, 0xBA, 0xFE, 0x03, 0x00, 0x00, 0x66, 0xED]),
        row("let b2 = x86.in32(0xCFC)", &[0x31, 0xC0, 0xBA, 0xFC, 0x0C, 0x00, 0x00, 0xED]),
        row("x86.cli()", &[0xFA]),
        row("x86.sti()", &[0xFB]),
        row("x86.pause()", &[0xF3, 0x90]),
        row("x86.hlt()", &[0xF4]),
        // `rdtsc` gives edx:eax; the function joins them into the 64-bit value (`shl rdx, 32; or rax, rdx`).
        row("let t = x86.rdtsc()", &[0x0F, 0x31, 0x48, 0xC1, 0xE2, 0x20, 0x48, 0x09, 0xD0]),
    ]
}

/// Group (b): control registers, `invlpg`, model-specific registers, `cpuid`, `swapgs`, the segment bases, `wbinvd`, the flags. The value a write
/// takes is put in `rax` first (a constant below 2^31 is `mov eax, imm`, so only the instruction is looked for).
fn group_b() -> Vec<Row> {
    vec![
        row("let c0 = x86.read_cr0()", &[0x0F, 0x20, 0xC0]),
        row("let c2 = x86.read_cr2()", &[0x0F, 0x20, 0xD0]),
        row("let c3 = x86.read_cr3()", &[0x0F, 0x20, 0xD8]),
        row("let c4 = x86.read_cr4()", &[0x0F, 0x20, 0xE0]),
        row("let c8 = x86.read_cr8()", &[0x44, 0x0F, 0x20, 0xC0]),
        row("x86.write_cr0(c0)", &[0x0F, 0x22, 0xC0]),
        row("x86.write_cr2(c2)", &[0x0F, 0x22, 0xD0]),
        row("x86.write_cr3(c3)", &[0x0F, 0x22, 0xD8]),
        row("x86.write_cr4(c4)", &[0x0F, 0x22, 0xE0]),
        row("x86.write_cr8(c8)", &[0x44, 0x0F, 0x22, 0xC0]),
        row("x86.invlpg(c3)", &[0x0F, 0x01, 0x38]),
        // `fxsave64 [rax]` and `fxrstor64 [rax]` (REX.W 0F AE /0 and /1): the address is put in `rax` first.
        row("x86.fxsave(c3)", &[0x48, 0x0F, 0xAE, 0x00]),
        row("x86.fxrstor(c3)", &[0x48, 0x0F, 0xAE, 0x08]),
        row("let m = x86.rdmsr(0xC0000080)", &[0x0F, 0x32, 0x48, 0xC1, 0xE2, 0x20, 0x48, 0x09, 0xD0]),
        row("x86.wrmsr(0x1B, m)", &[0x48, 0x89, 0xC2, 0x48, 0xC1, 0xEA, 0x20, 0x0F, 0x30]),
        // `cpuid` keeps rbx for the caller (in r10), and writes the four words through r11.
        row("let q:Ptr[U32] = Ptr.from_addr(8192)\nx86.cpuid_at(7, 0, q)", &[0x49, 0x89, 0xDA, 0x0F, 0xA2, 0x41, 0x89, 0x03, 0x41, 0x89, 0x5B, 0x04, 0x41, 0x89, 0x4B, 0x08, 0x41, 0x89, 0x53, 0x0C, 0x4C, 0x89, 0xD3]),
        row("x86.swapgs()", &[0x0F, 0x01, 0xF8]),
        // 9.637: `mov rax, gs:[rax]` and `mov gs:[rax], rcx` (the segment prefix, then REX.W, the opcode and ModRM).
        row("let gw = x86.gs_read(c2)", &[0x65, 0x48, 0x8B, 0x00]),
        row("x86.gs_write(c2, gw)", &[0x65, 0x48, 0x89, 0x08]),
        row("x86.wbinvd()", &[0x0F, 0x09]),
        row("let fb = x86.rdfsbase()", &[0xF3, 0x48, 0x0F, 0xAE, 0xC0]),
        row("let gb = x86.rdgsbase()", &[0xF3, 0x48, 0x0F, 0xAE, 0xC8]),
        row("x86.wrfsbase(fb)", &[0xF3, 0x48, 0x0F, 0xAE, 0xD0]),
        row("x86.wrgsbase(gb)", &[0xF3, 0x48, 0x0F, 0xAE, 0xD8]),
        row("let fl = x86.read_rflags()", &[0x9C, 0x58]),
    ]
}

/// Group (c): the descriptor table registers (the descriptor of `lgdt` and `lidt` is built on the stack, `sgdt` and `sidt` store through a pointer), `ltr`,
/// `lldt`, the segment registers, the far return that reloads `cs`, and the `lock` forms over a `Ptr[U64]`.
fn group_c() -> Vec<Row> {
    vec![
        row("let d:Ptr[x86.Dtr] = Ptr.alloc(1)\nx86.sgdt(d)\nlet g = d.read()", &[0x0F, 0x01, 0x00]),
        row("x86.sidt(d)\nlet i = d.read()", &[0x0F, 0x01, 0x08]),
        // The 10 bytes on the stack (base at +2, limit at +0), `lgdt [rsp]`, and the stack as it was.
        row("x86.lgdt(g.base, g.limit)", &[0x48, 0x89, 0x44, 0x24, 0x02, 0x66, 0x89, 0x0C, 0x24, 0x0F, 0x01, 0x14, 0x24, 0x48, 0x83, 0xC4, 0x10]),
        row("x86.lidt(i.base, i.limit)", &[0x48, 0x89, 0x44, 0x24, 0x02, 0x66, 0x89, 0x0C, 0x24, 0x0F, 0x01, 0x1C, 0x24, 0x48, 0x83, 0xC4, 0x10]),
        row("x86.ltr(40)", &[0x0F, 0x00, 0xD8]),
        row("x86.lldt(0)", &[0x0F, 0x00, 0xD0]),
        row("let cs = x86.read_cs()", &[0x31, 0xC0, 0x66, 0x8C, 0xC8]),
        // `push rax; lea rcx, [next]; push rcx; retfq`.
        row("x86.reload_cs(cs)", &[0x50, 0x48, 0x8D, 0x0D, 0x03, 0x00, 0x00, 0x00, 0x51, 0x48, 0xCB]),
        row("let ds = x86.read_ds()", &[0x31, 0xC0, 0x66, 0x8C, 0xD8]),
        row("x86.load_ds(ds)", &[0x8E, 0xD8]),
        row("let es = x86.read_es()", &[0x31, 0xC0, 0x66, 0x8C, 0xC0]),
        row("x86.load_es(es)", &[0x8E, 0xC0]),
        row("let ss = x86.read_ss()", &[0x31, 0xC0, 0x66, 0x8C, 0xD0]),
        row("x86.load_ss(ss)", &[0x8E, 0xD0]),
        row("let fs = x86.read_fs()", &[0x31, 0xC0, 0x66, 0x8C, 0xE0]),
        row("x86.load_fs(fs)", &[0x8E, 0xE0]),
        row("let gs = x86.read_gs()", &[0x31, 0xC0, 0x66, 0x8C, 0xE8]),
        row("x86.load_gs(gs)", &[0x8E, 0xE8]),
        row("let w:Ptr[U64] = Ptr.alloc(1)\nlet ok = x86.cas(w, 0, 5)", &[0xF0, 0x48, 0x0F, 0xB1, 0x0A, 0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0]),
        row("let o = x86.fetch_add(w, 3)", &[0xF0, 0x48, 0x0F, 0xC1, 0x02]),
        row("let x = x86.xchg(w, 9)", &[0x48, 0x87, 0x02]),
    ]
}

/// Group (d): `syscall`, `sysretq` (rip in rcx, rflags in r11, the stack set last) and the `iretq` frame `enter_user` builds (ss, rsp, rflags, cs, rip).
fn group_d() -> Vec<Row> {
    vec![
        row("x86.syscall()", &[0x0F, 0x05]),
        row("x86.sysret(4096, 8192, 514)", &[0xB9, 0x00, 0x10, 0x00, 0x00, 0x41, 0xBB, 0x02, 0x02, 0x00, 0x00, 0xB8, 0x00, 0x20, 0x00, 0x00, 0x48, 0x89, 0xC4, 0x48, 0x0F, 0x07]),
        row(
            "x86.enter_user(1, 2, 3, 4, 5)",
            &[0xB8, 0x05, 0, 0, 0, 0x50, 0xB8, 0x02, 0, 0, 0, 0x50, 0xB8, 0x03, 0, 0, 0, 0x50, 0xB8, 0x04, 0, 0, 0, 0x50, 0xB8, 0x01, 0, 0, 0, 0x50, 0x48, 0xCF],
        ),
    ]
}

/// The program that calls every row in order, in one `unsafe { }` block of one function (a row may use the names an earlier row made).
fn program(rows: &[Row], extra: &str) -> String {
    let mut s = String::from("use std.x86\n\nfn probe() !ring0 !unsafe {\nunsafe {\n");
    for r in rows {
        s.push_str(r.call);
        s.push('\n');
    }
    s.push_str("}\n}\n\nfn main() !ring0 !unsafe {\nprobe()\n");
    s.push_str(extra);
    s.push_str("}\n");
    s
}

/// Where `needle` starts in `hay` at or after `from`.
fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() || needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

/// The rows' bytes found one after the other in the image, each after the one before.
fn in_order(image: &[u8], rows: &[Row]) {
    let mut at = 0;
    for r in rows {
        match find(image, r.bytes, at) {
            Some(i) => at = i + r.bytes.len(),
            None => panic!("`{}`: the bytes {:02X?} are not in the image after offset {at}", r.call, r.bytes),
        }
    }
}

fn image(src: &str, target: &str) -> Vec<u8> {
    match common::build_target("t.sq", src, target, false) {
        Some(Ok(b)) => b,
        other => panic!("not built for {target}: {:?}\n{src}", other.map(|r| r.err())),
    }
}

#[test]
fn group_a_bytes_on_freestanding_and_uefi() {
    let rows = group_a();
    let src = program(&rows, "");
    for target in ["freestanding", "uefi-x86_64"] {
        in_order(&image(&src, target), &rows);
    }
}

#[test]
fn group_d_bytes_on_freestanding_and_uefi() {
    let rows = group_d();
    let src = program(&rows, "");
    for target in ["freestanding", "uefi-x86_64"] {
        in_order(&image(&src, target), &rows);
    }
}

#[test]
fn group_c_bytes_on_freestanding_and_uefi() {
    let rows = group_c();
    let src = program(&rows, "");
    for target in ["freestanding", "uefi-x86_64"] {
        in_order(&image(&src, target), &rows);
    }
}

#[test]
fn group_b_bytes_on_freestanding_and_uefi() {
    let rows = group_b();
    let src = program(&rows, "");
    for target in ["freestanding", "uefi-x86_64"] {
        in_order(&image(&src, target), &rows);
    }
}

/// Each instruction is a barrier: a store before and a store after it stay where they are, on both sides of it, and so does a load (the
/// stores write markers that cannot be mistaken for other code: 0x5A5A and 0xA5A5).
#[test]
fn an_instruction_is_a_barrier_for_memory_accesses() {
    let src = "use std.x86\n\nfn probe(p:Ptr[U32]) !ring0 !unsafe {\nunsafe {\np.write(23130)\nx86.cli()\np.write(42405)\nx86.out8(0x3F8, 1)\nlet v = p.read()\nx86.hlt()\nx86.out32(0x380, v)\n}\n}\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet p:Ptr[U32] = Ptr.from_addr(4096)\nprobe(p)\n}\n}\n";
    for target in ["freestanding", "uefi-x86_64"] {
        let img = image(src, target);
        // The two values are `mov r32, imm32` (B8 to BF: the register is the allocator's choice), with `cli`, the port write and `hlt` between.
        let mov = |imm: u32, from: usize| {
            let le = imm.to_le_bytes();
            (from..img.len() - 4).find(|&i| (0xB8..=0xBF).contains(&img[i]) && img[i + 1..i + 5] == le)
        };
        let a = mov(0x5A5A, 0).expect("the first store's value");
        let cli = find(&img, &[0xFA], a).expect("cli");
        let b = mov(0xA5A5, cli).expect("the second store's value after cli");
        let out = find(&img, &[0xBA, 0xF8, 0x03, 0x00, 0x00, 0xEE], b).expect("out8");
        let hlt = find(&img, &[0xF4], out).expect("hlt");
        find(&img, &[0xBA, 0x80, 0x03, 0x00, 0x00, 0xEF], hlt).expect("out32 of the loaded value");
        // Between the two stores of the source there is exactly the instruction: the first store's value is before `cli`, the second after.
        assert!(a < cli && cli < b && b < out && out < hlt);
    }
}

/// The same for the instructions of group (b): a store of a marker before and after each of them stays on its side (the markers are `mov r32, imm32`
/// of 0x1111, 0x2222, ... and the instruction is between each pair).
#[test]
fn group_b_instructions_are_barriers_too() {
    let src = "use std.x86\n\nfn probe(p:Ptr[U32]) !ring0 !unsafe {\nunsafe {\np.write(4369)\nx86.write_cr3(0)\np.write(8738)\nx86.invlpg(4096)\np.write(13107)\nx86.wrmsr(27, 0)\np.write(17476)\nlet c = x86.read_cr2()\np.write(21845)\nx86.write_cr4(c)\np.write(26214)\n}\n}\n\nfn main() !ring0 !unsafe {\nunsafe {\nprobe(Ptr.from_addr(4096))\n}\n}\n";
    let steps: [(u32, &[u8]); 5] = [(0x1111, &[0x0F, 0x22, 0xD8]), (0x2222, &[0x0F, 0x01, 0x38]), (0x3333, &[0x0F, 0x30]), (0x4444, &[0x0F, 0x20, 0xD0]), (0x5555, &[0x0F, 0x22, 0xE0])];
    for target in ["freestanding", "uefi-x86_64"] {
        let img = image(src, target);
        let mov = |imm: u32, from: usize| {
            let le = imm.to_le_bytes();
            (from..img.len() - 4).find(|&i| (0xB8..=0xBF).contains(&img[i]) && img[i + 1..i + 5] == le)
        };
        let mut at = 0;
        for (marker, bytes) in steps {
            let m = mov(marker, at).unwrap_or_else(|| panic!("{target}: the store of {marker:#x} after offset {at}"));
            let i = find(&img, bytes, m).unwrap_or_else(|| panic!("{target}: {bytes:02X?} after the store of {marker:#x}"));
            at = i;
        }
        mov(0x6666, at).expect("the last store comes after the last instruction");
    }
}

#[test]
fn the_effect_and_the_unsafe_block_are_checked() {
    // The instruction outside `unsafe { }`: E0441 with the fix that wraps it.
    let (ok, err) = common::check("use std.x86\n\nfn f() !ring0 !unsafe {\nx86.cli()\n}\n\nfn main() !ring0 !unsafe {\nf()\n}\n");
    assert!(!ok && err.contains("E0441") && err.contains("x86.cli") && err.contains("fix (guess): insert `unsafe { `"), "{err}");
    // A public function that performs `!ring0` without naming it: E0440 and the fix that adds it.
    let (ok, err) = common::check("use std.x86\n\npub fn f() !unsafe {\nunsafe {\nx86.cli()\n}\n}\n\nfn main() !ring0 !unsafe {\nf()\n}\n");
    assert!(!ok && err.contains("E0440") && err.contains("`!ring0`") && err.contains("fix (guess): insert ` !ring0`"), "{err}");
    // Both named, and `!noalloc !nopanic` are accepted.
    let (ok, err) = common::check("use std.x86\n\npub fn f() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nx86.cli()\nx86.out8(0xE9, 65)\n}\n}\n\nfn main() !ring0 !unsafe {\nf()\n}\n");
    assert!(ok, "{err}");
}

#[test]
fn a_package_that_is_not_granted_ring0_is_refused() {
    // The effect is a capability: a ceiling without `ring0` refuses the program before it starts, with it the program starts.
    let dir = common::program("t.sq", "use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nx86.cli()\n}\n}\n");
    let denied = common::siq_in(&dir, &["run", "t.sq", "--ceiling", "stdio,unsafe"]);
    let granted = common::siq_in(&dir, &["run", "t.sq", "--ceiling", "stdio,unsafe,ring0"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(denied.status != 0 && denied.stderr.contains("over the ceiling") && denied.stderr.contains("ring0"), "{}", denied.stderr);
    // Granted, the program starts and stops at the instruction (the interpreter has none).
    assert!(!granted.stderr.contains("over the ceiling") && granted.stderr.contains("bare metal"), "{}", granted.stderr);
}

#[test]
fn every_other_target_refuses_the_instructions() {
    let src = "use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nx86.out8(0xE9, 65)\n}\n}\n";
    for target in ["linux", "windows", "macos", "wasm", "linux-arm64", "linux-riscv64", "freestanding-riscv64"] {
        match common::build_target("t.sq", src, target, false) {
            Some(Err(errs)) => {
                let all = errs.join("\n");
                assert!(all.contains("E0218") && (all.contains("out8") || all.contains("std.x86")), "{target}: {all}");
            }
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
}

#[test]
fn the_interpreter_stops_at_the_call() {
    let src = "use std.x86\n\nfn main() !ring0 !unsafe {\nio.print(\"before\")\nunsafe {\nx86.cli()\n}\nio.print(\"after\")\n}\n";
    let (out, trap) = common::interp_full(src, &[]).expect("the program checks");
    assert_eq!(out, "before\n");
    let msg = trap.expect("a trap");
    assert!(msg.contains("x86.cli") && msg.contains("bare metal"), "{msg}");
}

// ---- 9.581: `@interrupt(N)` on x86-64

/// The entry the compiler writes for each handler: `cld`, the 15 general registers saved in a fixed order, `rbp` kept as the old `rsp`, the frame address
/// in `rdi`; and at the end the registers back, `add rsp, 8` (the error code) for the vectors that have one, and `iretq`.
const ENTRY_SAVES: [u8; 27] = [
    0xFC, 0x50, 0x51, 0x52, 0x53, 0x55, 0x56, 0x57, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x89, 0xE5,
];
const ENTRY_RESTORES: [u8; 23] = [0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x41, 0x5B, 0x41, 0x5A, 0x41, 0x59, 0x41, 0x58, 0x5F, 0x5E, 0x5D, 0x5B, 0x5A, 0x59, 0x58];

const HANDLERS: &str = "use std.x86\n\n@interrupt(3)\nfn on_breakpoint(f:Ptr[x86.InterruptFrame]) !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nx86.out8(0xE9, 66)\n}\n}\n\n@interrupt(14)\nfn on_page_fault(f:Ptr[x86.InterruptFrame], code:U64) !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nx86.out8(0xE9, 67)\n}\n}\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet idt = x86.Idt.new()\nidt.set(3, x86.handler_addr(on_breakpoint), x86.read_cs(), 0, x86.GATE_INTERRUPT, 0)\nidt.set(14, x86.handler_addr(on_page_fault), x86.read_cs(), 0, x86.GATE_INTERRUPT, 0)\nidt.load()\n}\n}\n";

#[test]
fn the_entry_of_a_handler_saves_every_register_and_ends_in_iretq() {
    for target in ["freestanding", "uefi-x86_64"] {
        let img = image(HANDLERS, target);
        // Two entries, in the order of the source: the vector 3 (no error code) and the vector 14 (an error code).
        let first = find(&img, &ENTRY_SAVES, 0).unwrap_or_else(|| panic!("{target}: no entry"));
        let second = find(&img, &ENTRY_SAVES, first + 1).unwrap_or_else(|| panic!("{target}: one entry only"));
        assert!(find(&img, &ENTRY_SAVES, second + 1).is_none(), "{target}: a third entry");
        // The frame address: `lea rdi, [rbp+0x78]` (15 registers, then `rip`), and for the error code vector `lea rdi, [rbp+0x80]` and the code in `rsi`.
        let lea1 = [0x48, 0x8D, 0x7D, 0x78];
        let lea2 = [0x48, 0x8D, 0xBD, 0x80, 0x00, 0x00, 0x00, 0x48, 0x8B, 0x75, 0x78];
        assert_eq!(find(&img, &lea1, first), Some(first + ENTRY_SAVES.len()), "{target}");
        assert_eq!(find(&img, &lea2, second), Some(second + ENTRY_SAVES.len()), "{target}");
        // After the call (and `and rsp, -16` before it): `mov rsp, rbp`, the registers, then the end.
        let end1 = find(&img, &ENTRY_RESTORES, first).expect("the restores of the first entry");
        assert_eq!(&img[end1 + ENTRY_RESTORES.len()..end1 + ENTRY_RESTORES.len() + 2], &[0x48, 0xCF], "{target}: vector 3 ends in iretq at once");
        assert_eq!(&img[end1 - 3..end1], &[0x48, 0x89, 0xEC], "{target}: mov rsp, rbp before the restores");
        let end2 = find(&img, &ENTRY_RESTORES, second).expect("the restores of the second entry");
        assert_eq!(&img[end2 + ENTRY_RESTORES.len()..end2 + ENTRY_RESTORES.len() + 6], &[0x48, 0x83, 0xC4, 0x08, 0x48, 0xCF], "{target}: vector 14 drops the error code, then iretq");
        // The stack is aligned for the call: `and rsp, -16`.
        assert!(find(&img, &[0x48, 0x83, 0xE4, 0xF0], first).is_some_and(|i| i < end1));
    }
}

#[test]
fn a_handler_that_uses_floats_saves_the_xmm_registers_and_one_that_does_not_does_not() {
    let plain = image(HANDLERS, "freestanding");
    let src = HANDLERS.replace("x86.out8(0xE9, 66)", "let x = 1.5\nlet y = x * 2.0\nif y > 2.0 {\nx86.out8(0xE9, 66)\n}");
    let img = image(&src, "freestanding");
    // `sub rsp, 256` and `movdqu [rsp], xmm0` (F3 0F 7F 04 24), then the others: the saves follow the 15 registers at once.
    let saves = [0x48, 0x81, 0xEC, 0x00, 0x01, 0x00, 0x00, 0xF3, 0x0F, 0x7F, 0x04, 0x24];
    let first = find(&img, &ENTRY_SAVES, 0).expect("an entry");
    assert!(find(&img, &saves, first).is_some_and(|i| i < first + 80), "the float handler saves xmm0 to xmm15 below the registers");
    let without = find(&plain, &ENTRY_SAVES, 0).expect("an entry");
    assert!(find(&plain, &saves, without).is_none_or(|i| i > without + 80), "a handler with no float does not");
}

#[test]
fn the_checks_on_a_handler() {
    // Not declared `!noalloc !nopanic`: E0528 with the fix that adds both.
    let (ok, err) = common::check("@interrupt(3)\nfn h() !unsafe {\n}\n\nfn main() {\n}\n");
    assert!(!ok && err.contains("E0528") && err.contains("fix: insert ` !noalloc !nopanic`"), "{err}");
    // One of the two missing: the fix adds that one.
    let (ok, err) = common::check("@interrupt(3)\nfn h() !noalloc {\n}\n\nfn main() {\n}\n");
    assert!(!ok && err.contains("E0528") && err.contains("fix: insert ` !nopanic`"), "{err}");
    // It allocates, or can panic: the checker's bound, E0513 and E0512.
    let (ok, err) = common::check("@interrupt(3)\nfn h() !noalloc !nopanic {\nlet xs = [1, 2, 3]\nlet n = xs.len()\nlet m = n + 1\n}\n\nfn main() {\n}\n");
    assert!(!ok && (err.contains("E0513") || err.contains("E0512")), "{err}");
    // `handler_addr` of a function that is not a handler: E0530.
    let (ok, err) = common::check("use std.x86\n\nfn f() {\n}\n\nfn main() !unsafe {\nlet a = x86.handler_addr(f)\n}\n");
    assert!(!ok && err.contains("E0530"), "{err}");
    // A well-formed program checks.
    let (ok, err) = common::check(HANDLERS);
    assert!(ok, "{err}");
}

#[test]
fn the_vector_decides_the_signature_and_the_target_decides_whether_there_are_interrupts() {
    let build = |attr: &str, sig: &str, target: &str| {
        let src = format!("use std.x86\n\n{attr}\nfn h{sig} !ring0 !unsafe !noalloc !nopanic {{\n}}\n\nfn main() !ring0 !unsafe {{\n}}\n");
        match common::build_target("t.sq", &src, target, false) {
            Some(Err(e)) => e.join("\n"),
            Some(Ok(_)) => String::new(),
            None => panic!("did not check: {src}"),
        }
    };
    // Vector 3 pushes no error code: the code parameter is refused, and the message names the vector.
    let e = build("@interrupt(3)", "(f:Ptr[x86.InterruptFrame], code:U64)", "freestanding");
    assert!(e.contains("E0529") && e.contains("vector 3, breakpoint") && e.contains("no error code"), "{e}");
    // Vector 14 takes either.
    for sig in ["()", "(f:Ptr[x86.InterruptFrame])", "(f:Ptr[x86.InterruptFrame], code:U64)"] {
        assert_eq!(build("@interrupt(14)", sig, "freestanding"), "", "{sig}");
        assert_eq!(build("@interrupt(14)", sig, "uefi-x86_64"), "", "{sig}");
    }
    // A parameter of another type and three parameters are refused by `check` already (no target takes them).
    for sig in ["(f:Int)", "(f:Ptr[x86.InterruptFrame], code:U64, more:U64)"] {
        let src = format!("use std.x86\n\n@interrupt(14)\nfn h{sig} !ring0 !unsafe !noalloc !nopanic {{\n}}\n\nfn main() {{\n}}\n");
        let (ok, err) = common::check(&src);
        assert!(!ok && err.contains("E0529"), "{sig}: {err}");
    }
    // No vector, a vector out of range, two handlers for one vector.
    let e = build("@interrupt", "()", "freestanding");
    assert!(e.contains("E0529") && e.contains("no vector"), "{e}");
    let e = build("@interrupt(300)", "()", "freestanding");
    assert!(e.contains("E0529") && e.contains("0 to 255"), "{e}");
    let twice = "use std.x86\n\n@interrupt(32)\nfn a() !noalloc !nopanic {\n}\n\n@interrupt(32)\nfn b() !noalloc !nopanic {\n}\n\nfn main() {\n}\n";
    match common::build_target("t.sq", twice, "freestanding", false) {
        Some(Err(e)) => assert!(e.join("\n").contains("has another handler"), "{e:?}"),
        other => panic!("{:?}", other.map(|r| r.map(|b| b.len()))),
    }
    // A hosted target has no interrupts.
    for target in ["linux", "windows", "linux-arm64"] {
        let e = build("@interrupt(3)", "()", target);
        assert!(e.contains("E0218") && e.contains("@interrupt"), "{target}: {e}");
    }
}

// ---- 9.591: `x86.fn_addr(f)`, the entry of an ordinary function

const FN_ADDR: &str = "use std.x86\n\nfn kernel_cont() !ring0 !unsafe {\nunsafe {\nx86.out8(0xE9, 90)\n}\n}\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet a = x86.fn_addr(kernel_cont)\nx86.enter_user(a, 0xFFFF880000105000, 2, 8, 16)\n}\n}\n";

/// The targets of every `lea rax, [rip+disp32]` of the image that fall inside it.
fn lea_targets(img: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = find(img, &[0x48, 0x8D, 0x05], at) {
        if i + 7 <= img.len() {
            let d = i32::from_le_bytes([img[i + 3], img[i + 4], img[i + 5], img[i + 6]]) as i64;
            let t = i as i64 + 7 + d;
            if t >= 0 && (t as usize) + 64 <= img.len() {
                out.push(t as usize);
            }
        }
        at = i + 1;
    }
    out
}

#[test]
fn fn_addr_is_the_entry_of_the_function_and_keeps_it_in_the_image() {
    for target in ["freestanding", "uefi-x86_64"] {
        let img = image(FN_ADDR, target);
        // The function is reached by its address only, and it is in the image: one of the address loads leads to code that writes the port 0xE9.
        let hit = lea_targets(&img).into_iter().find(|&t| find(&img[t..t + 64], &[0xE9, 0, 0, 0], 0).is_some() && find(&img[t..t + 64], &[90], 0).is_some());
        assert!(hit.is_some(), "{target}: no load of the address of kernel_cont");
        // `enter_user` follows: the frame for `iretq` is built and run (`48 CF`).
        assert!(find(&img, &[0x48, 0xCF], 0).is_some(), "{target}");
        // Without the call the function is dead code and is not in the image.
        let without = FN_ADDR.replace("let a = x86.fn_addr(kernel_cont)\n", "let a:U64 = 4096\n");
        let img2 = image(&without, target);
        assert!(lea_targets(&img2).into_iter().all(|t| find(&img2[t..t + 64], &[0xE9, 0, 0, 0], 0).is_none() || find(&img2[t..t + 64], &[90], 0).is_none()), "{target}");
    }
    // Two takes of one function lead to the one entry.
    let twice = FN_ADDR.replace("x86.enter_user(a,", "let b = x86.fn_addr(kernel_cont)\nio.print(\"{a == b}\")\nx86.enter_user(b,");
    let img = image(&twice, "uefi-x86_64");
    let hits: Vec<usize> = lea_targets(&img).into_iter().filter(|&t| find(&img[t..t + 64], &[0xE9, 0, 0, 0], 0).is_some() && find(&img[t..t + 64], &[90], 0).is_some()).collect();
    assert!(hits.len() >= 2 && hits.iter().all(|&t| t == hits[0]), "{hits:?}");
}

#[test]
fn fn_addr_takes_the_name_of_a_plain_function_and_nothing_else() {
    let check = |body: &str| {
        let src = format!("use std.x86\n\n{body}\n\nfn main() !unsafe {{\nunsafe {{\n}}\n}}\n");
        common::check(&src)
    };
    let take = |decl: &str, arg: &str| check(&format!("{decl}\nfn t() !ring0 !unsafe {{\nunsafe {{\nlet a = x86.fn_addr({arg})\n}}\n}}"));
    // A plain function with no parameters and no generics: accepted, with or without a result and an effect.
    assert!(take("fn f() {\n}", "f").0);
    assert!(take("fn f() !ring0 !unsafe {\n}", "f").0);
    assert!(take("fn f()->Int {\n1\n}", "f").0);
    // Parameters, generics, a handler, something that is not a name: E0532, with the reason.
    for (decl, arg, why) in [
        ("fn f(x:Int) {\n}", "f", "takes parameters"),
        ("fn f[T]() {\n}", "f", "generic"),
        ("@interrupt(3)\nfn f() !noalloc !nopanic {\n}", "f", "handler_addr"),
        ("fn f() {\n}", "f()", "not the name of a function"),
        ("fn f() {\n}", "1", "not the name of a function"),
        ("fn f() {\n}", "|| 1", "not the name of a function"),
    ] {
        let (ok, err) = take(decl, arg);
        assert!(!ok && err.contains("E0532") && err.contains(why), "{decl} / {arg}: {err}");
    }
    // The address is `U64`.
    let (ok, err) = take("fn f() {\n}", "f");
    assert!(ok, "{err}");
    let (ok, err) = check("use std.x86\n\nfn f() {\n}\n\nfn g() !unsafe {\nunsafe {\nlet a:U64 = x86.fn_addr(f)\nlet b:Int = x86.fn_addr(f)\n}\n}");
    assert!(!ok && err.contains("U64"), "{err}");
    // It is `!unsafe`: a function that does not say so is refused.
    let (ok, err) = check("use std.x86\n\nfn f() {\n}\n\npub fn g() {\nunsafe {\nlet a = x86.fn_addr(f)\n}\n}");
    assert!(!ok && err.contains("unsafe"), "{err}");
}

/// Nothing calls a function reached by its address only, so taking the address is what effect lists, ceilings and grants see of it.
#[test]
fn taking_an_entry_address_performs_what_the_function_performs() {
    let program = |body: &str| format!("use std.x86\n\nfn says() {{\nio.print(\"x\")\n}}\n\n@interrupt(3)\nfn gate(f:Ptr[x86.InterruptFrame]) !ring0 !unsafe !noalloc !nopanic {{\nunsafe {{\nx86.hlt()\n}}\n}}\n\n{body}\n\nfn main() {{\n}}\n");
    let check = |body: &str| common::check(&program(body));
    let (ok, err) = check("fn t() !unsafe !stdio {\nunsafe {\nlet _a = x86.fn_addr(says)\n}\n}");
    assert!(ok, "{err}");
    let (ok, err) = check("fn t() !unsafe {\nunsafe {\nlet _a = x86.fn_addr(says)\n}\n}");
    assert!(!ok && err.contains("E0440") && err.contains("!stdio"), "{err}");
    let (ok, err) = check("fn t() !unsafe {\nunsafe {\nlet _a = x86.handler_addr(gate)\n}\n}");
    assert!(!ok && err.contains("E0440") && err.contains("!ring0"), "{err}");
    let (ok, err) = check("fn run(h: || -> () !unsafe) {\nh()\n}\n\nfn t() !unsafe {\nunsafe {\nrun(|| {\nlet _a = x86.fn_addr(says)\n})\n}\n}");
    assert!(!ok && err.contains("E0488") && err.contains("!stdio"), "{err}");
}

#[test]
fn fn_addr_is_refused_off_bare_metal() {
    let src = "use std.x86\n\nfn f() {\n}\n\nfn main() !unsafe {\nunsafe {\nlet a = x86.fn_addr(f)\nio.print(\"{a}\")\n}\n}\n";
    for target in ["linux", "windows", "macos", "wasm", "linux-arm64", "linux-riscv64", "freestanding-riscv64"] {
        match common::build_target("t.sq", src, target, false) {
            Some(Err(errs)) => {
                let all = errs.join("\n");
                assert!(all.contains("E0218") && (all.contains("fn_addr") || all.contains("std.x86")), "{target}: {all}");
            }
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
    for target in ["freestanding", "uefi-x86_64"] {
        assert!(common::build_target("t.sq", src, target, false).is_some_and(|r| r.is_ok()), "{target}");
    }
    let (out, trap) = common::interp_full(src, &[]).expect("the program checks");
    assert_eq!(out, "");
    let msg = trap.expect("a trap");
    assert!(msg.contains("x86.fn_addr") && msg.contains("bare metal"), "{msg}");
}

// ---- 9.589 and 9.590: `std.serial` and `std.x86_traps`

/// The number of `iretq` (48 CF) in an image: one at the end of every entry the compiler writes for an `@interrupt` function.
fn iretqs(img: &[u8]) -> usize {
    img.windows(2).filter(|w| w == &[0x48, 0xCF]).count()
}

#[test]
fn the_default_trap_is_in_an_image_only_when_the_program_asks_for_it() {
    let plain = "use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet idt = x86.Idt.new()\nidt.load()\n}\n}\n";
    let with = "use std.x86\nuse std.x86_traps\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet idt = x86.Idt.new()\nx86_traps.install(idt)\n}\n}\n";
    // `use std.x86_traps` without a call links no handler: the entries are the roots that `install` names.
    let unused = "use std.x86\nuse std.x86_traps\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet idt = x86.Idt.new()\nidt.load()\n}\n}\n";
    for target in ["freestanding", "uefi-x86_64"] {
        let (a, b, c) = (image(plain, target), image(with, target), image(unused, target));
        assert_eq!(iretqs(&a), 0, "{target}: a program that does not ask for the traps has no handler entry");
        assert_eq!(iretqs(&c), 0, "{target}: the module is linked, no entry is");
        assert_eq!(iretqs(&b), 32, "{target}: one entry for each of the vectors 0 to 31");
        // The ten vectors with an error code drop it (`add rsp, 8` before `iretq`: 48 83 C4 08 48 CF).
        let drops = b.windows(6).filter(|w| w == &[0x48, 0x83, 0xC4, 0x08, 0x48, 0xCF]).count();
        assert_eq!(drops, 10, "{target}: the vectors 8, 10 to 14, 17, 21, 29 and 30 have an error code");
    }
}

#[test]
fn serial_and_the_traps_are_refused_on_every_other_target_and_the_interpreter_stops() {
    let src = "use std.x86\nuse std.serial\n\nfn main() !ring0 !unsafe {\nunsafe {\nserial.put(65)\n}\n}\n";
    for target in ["linux", "windows", "macos", "wasm", "linux-arm64", "linux-riscv64", "freestanding-riscv64"] {
        match common::build_target("t.sq", src, target, false) {
            Some(Err(errs)) => {
                let all = errs.join("\n");
                assert!(all.contains("E0218"), "{target}: {all}");
            }
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
    let traps = "use std.x86\nuse std.x86_traps\n\nfn main() !ring0 !unsafe {\nunsafe {\nx86_traps.install(x86.Idt.new())\n}\n}\n";
    for target in ["linux", "windows", "wasm"] {
        match common::build_target("t.sq", traps, target, false) {
            Some(Err(errs)) => assert!(errs.join("\n").contains("E0218"), "{target}: {errs:?}"),
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
    let (out, trap) = common::interp_full(src, &[]).expect("the program checks");
    assert_eq!(out, "");
    assert!(trap.expect("a trap").contains("bare metal"));
}

/// The bytes of the serial writer in a UEFI image (9.589): the 16550 is programmed with the sequence of `serial.init` (and the runtime's own copy of it), and a byte is
/// sent with `out dx, al` after the line status has been read (`in al, dx`) from 0x3FD.
#[test]
fn the_runtime_programs_the_16550_and_waits_for_the_transmitter() {
    let img = image("fn main() {\nio.print(\"x\")\n}\n", "uefi-x86_64");
    // mov edx, 0x3F9; mov eax, 0; out dx, al ... the first three ports of the sequence: 3F9 <- 0, 3FB <- 0x80, 3F8 <- 1.
    let seq: Vec<u8> = [(0x3F9u32, 0u32), (0x3FB, 0x80), (0x3F8, 1)].iter().flat_map(|(p, v)| [vec![0xBAu8], p.to_le_bytes().to_vec(), vec![0xB8], v.to_le_bytes().to_vec(), vec![0xEE]].concat()).collect();
    assert!(find(&img, &seq, 0).is_some(), "the 16550 initialisation is not in the image of a program that prints");
    // The wait: mov edx, 0x3FD; in al, dx; and eax, 32.
    let wait = [0xBA, 0xFD, 0x03, 0x00, 0x00, 0xEC, 0x48, 0x83, 0xE0, 0x20];
    assert!(find(&img, &wait, 0).is_some(), "the wait for the transmitter is not in the image");
}
