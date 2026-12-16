//! What the in-process tests of the `uefi-x86_64` target share (`tests/uefi.rs`, `tests/uefi_std.rs`): a PE32+ parser written from the specification, a loader that maps
//! an image at an address of its own and applies its base relocations, a shim that calls `efi_main` in the Microsoft x64 convention with sentinels in the registers
//! the firmware expects back, and the fake `OutputString` of a console that records the UTF-16 text and the alignment of the stack it was called with.
#![allow(dead_code)]

use std::arch::{asm, naked_asm};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(windows)]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, kind: u32) -> i32;
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
}

pub fn word(b: &[u8], at: usize, n: usize) -> u64 {
    let mut w = [0u8; 8];
    w[..n].copy_from_slice(&b[at..at + n]);
    u64::from_le_bytes(w)
}

/// The fields of a PE32+ image the tests look at.
pub struct Pe {
    pub machine: u64,
    pub characteristics: u64,
    pub entry: u64,
    pub image_base: u64,
    pub section_align: u64,
    pub file_align: u64,
    pub image_size: u64,
    pub headers_size: u64,
    pub subsystem: u64,
    pub dll_characteristics: u64,
    pub dirs: Vec<(u64, u64)>,
    /// name, virtual size, rva, raw size, raw pointer, flags
    pub sections: Vec<(String, u64, u64, u64, u64, u64)>,
}

pub fn parse(img: &[u8]) -> Pe {
    assert_eq!(&img[..2], b"MZ");
    let pe = word(img, 60, 4) as usize;
    assert_eq!(&img[pe..pe + 4], b"PE\0\0");
    let machine = word(img, pe + 4, 2);
    let nsec = word(img, pe + 6, 2) as usize;
    let optsize = word(img, pe + 20, 2) as usize;
    let characteristics = word(img, pe + 22, 2);
    let o = pe + 24;
    assert_eq!(word(img, o, 2), 0x20b, "PE32+ magic");
    let ndirs = word(img, o + 108, 4) as usize;
    let dirs = (0..ndirs).map(|k| (word(img, o + 112 + 8 * k, 4), word(img, o + 116 + 8 * k, 4))).collect();
    assert_eq!(optsize, 112 + 8 * ndirs);
    let sh = o + optsize;
    let sections = (0..nsec)
        .map(|k| {
            let s = sh + 40 * k;
            let name: Vec<u8> = img[s..s + 8].iter().cloned().take_while(|&c| c != 0).collect();
            (String::from_utf8(name).unwrap(), word(img, s + 8, 4), word(img, s + 12, 4), word(img, s + 16, 4), word(img, s + 20, 4), word(img, s + 36, 4))
        })
        .collect();
    Pe {
        machine,
        characteristics,
        entry: word(img, o + 16, 4),
        image_base: word(img, o + 24, 8),
        section_align: word(img, o + 32, 4),
        file_align: word(img, o + 36, 4),
        image_size: word(img, o + 56, 4),
        headers_size: word(img, o + 60, 4),
        subsystem: word(img, o + 68, 2),
        dll_characteristics: word(img, o + 70, 2),
        dirs,
        sections,
    }
}

/// What the fake firmware saw.
pub static CONOUT: Mutex<Vec<u16>> = Mutex::new(Vec::new());
pub static STDERR: Mutex<Vec<u16>> = Mutex::new(Vec::new());
pub static CALLS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// rsp modulo 16 at the first instruction of each `OutputString` (the Microsoft x64 convention wants 8: the call has pushed the return address).
pub static MISALIGNED: AtomicUsize = AtomicUsize::new(0);
pub static CONOUT_AT: AtomicUsize = AtomicUsize::new(0);
pub static STDERR_AT: AtomicUsize = AtomicUsize::new(0);
/// Non-zero once a fake `ExitBootServices` has succeeded; the console calls made after it are counted (the console is gone then: there must be none).
pub static EXITED: AtomicUsize = AtomicUsize::new(0);
pub static CONSOLE_AFTER_EXIT: AtomicUsize = AtomicUsize::new(0);
/// Serializes the tests that use the statics above.
pub static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub extern "win64" fn output_string(this: usize, text: *const u16) -> usize {
    let mut units = vec![];
    unsafe {
        let mut p = text;
        while *p != 0 {
            units.push(*p);
            p = p.add(1);
        }
    }
    CALLS.lock().unwrap().push(units.len());
    if EXITED.load(Ordering::SeqCst) != 0 {
        CONSOLE_AFTER_EXIT.fetch_add(1, Ordering::SeqCst);
    }
    if this == CONOUT_AT.load(Ordering::SeqCst) {
        CONOUT.lock().unwrap().extend(units);
    } else if this == STDERR_AT.load(Ordering::SeqCst) {
        STDERR.lock().unwrap().extend(units);
    } else {
        panic!("OutputString called with a protocol that is not ConOut or StdErr: {this:#x}");
    }
    0
}

/// The entry the fake protocols point at: it records `rsp % 16` and jumps to `output_string` with the registers as they came.
#[unsafe(naked)]
pub unsafe extern "win64" fn output_string_stub() {
    naked_asm!(
        "mov rax, rsp",
        "and eax, 15",
        "cmp eax, 8",
        "je 2f",
        "lock inc qword ptr [rip + {bad}]",
        "2:",
        "jmp {real}",
        bad = sym MISALIGNED,
        real = sym output_string,
    );
}

/// An image mapped at an address of its own.
pub struct Mapped {
    pub mem: *mut u8,
    #[allow(dead_code)]
    pub size: usize,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        unsafe {
            #[cfg(windows)]
            VirtualFree(self.mem, 0, 0x8000);
            #[cfg(target_os = "linux")]
            munmap(self.mem, self.size);
        }
    }
}

/// Load `img` as a firmware does: headers and sections copied to their RVAs, what the file does not hold left zero, the base relocations applied.
pub fn load(img: &[u8]) -> (Mapped, usize) {
    let pe = parse(img);
    let size = pe.image_size as usize;
    unsafe {
        #[cfg(windows)]
        let mem = VirtualAlloc(std::ptr::null_mut(), size, 0x3000, 0x40);
        #[cfg(target_os = "linux")]
        let mem = mmap(std::ptr::null_mut(), size, 7, 0x22, -1, 0);
        assert!(!mem.is_null() && mem as isize != -1, "no memory for the image");
        std::ptr::copy_nonoverlapping(img.as_ptr(), mem, pe.headers_size as usize);
        for (_, _vsize, rva, raw, ptr, _) in &pe.sections {
            std::ptr::copy_nonoverlapping(img.as_ptr().add(*ptr as usize), mem.add(*rva as usize), *raw as usize);
        }
        let delta = (mem as u64).wrapping_sub(pe.image_base);
        let (rva, size_of_dir) = pe.dirs[5];
        let mut at = rva as usize;
        let end = at + size_of_dir as usize;
        while at < end {
            let page = (mem.add(at) as *const u32).read_unaligned() as usize;
            let block = (mem.add(at + 4) as *const u32).read_unaligned() as usize;
            assert!(block >= 8 && block % 4 == 0 && at + block <= end, "a block of the relocation directory is malformed");
            for k in 0..(block - 8) / 2 {
                let e = (mem.add(at + 8 + 2 * k) as *const u16).read_unaligned();
                match e >> 12 {
                    0 => {}
                    10 => {
                        let p = mem.add(page + (e & 0xfff) as usize) as *mut u64;
                        p.write_unaligned(p.read_unaligned().wrapping_add(delta));
                    }
                    t => panic!("a relocation of type {t}"),
                }
            }
            at += block;
        }
        (Mapped { mem, size }, pe.entry as usize)
    }
}

/// The registers the firmware keeps for itself, as `call_efi` found them after the entry returned.
pub struct Kept {
    pub status: u64,
    pub gpr: [u64; 8],
    pub xmm: [[u64; 2]; 10],
}

pub const GPR_SENTINELS: [u64; 8] = [0x1111_1111_1111_1111, 0x2222_2222_2222_2222, 0x3333_3333_3333_3333, 0x4444_4444_4444_4444, 0x5555_5555_5555_5555, 0x6666_6666_6666_6666, 0x7777_7777_7777_7777, 0x8888_8888_8888_8888];

/// Call `efi_main(handle, table)` with a misaligned stack the shim aligns, sentinels in rbx, rbp, rdi, rsi, r12 to r15 and xmm6 to xmm15.
pub unsafe fn call_efi(entry: usize, handle: usize, table: usize) -> Kept {
    use std::arch::x86_64::{__m128i, _mm_set_epi64x};
    let status: u64;
    let (mut rbx, mut rbp): (u64, u64);
    let (mut rdi, mut rsi, mut r12, mut r13, mut r14, mut r15) = (GPR_SENTINELS[2], GPR_SENTINELS[3], GPR_SENTINELS[4], GPR_SENTINELS[5], GPR_SENTINELS[6], GPR_SENTINELS[7]);
    let s = |k: i64| unsafe { _mm_set_epi64x(0x0F0F_0000_0000_0000 + k, 0x00AA_0000_0000_0000 + k) };
    let (mut x6, mut x7, mut x8, mut x9, mut x10) = (s(6), s(7), s(8), s(9), s(10));
    let (mut x11, mut x12, mut x13, mut x14, mut x15) = (s(11), s(12), s(13), s(14), s(15));
    unsafe {
        asm!(
            // The old stack pointer is kept in the shadow space's neighbour (a register would not show a callee that spoils the callee-saved ones).
            "push rbx",
            "push rbp",
            "mov rax, rsp",
            "and rsp, -16",
            "sub rsp, 48",
            "mov [rsp + 32], rax",
            "mov rbx, {s0}",
            "mov rbp, {s1}",
            "call r8",
            "mov rsp, [rsp + 32]",
            "mov r9, rbx",
            "mov r10, rbp",
            "pop rbp",
            "pop rbx",
            s0 = const 0x1111_1111_1111_1111u64,
            s1 = const 0x2222_2222_2222_2222u64,
            inout("r8") entry => _,
            out("r9") rbx,
            out("r10") rbp,
            in("rcx") handle,
            in("rdx") table,
            out("rax") status,
            inout("rdi") rdi,
            inout("rsi") rsi,
            inout("r12") r12,
            inout("r13") r13,
            inout("r14") r14,
            inout("r15") r15,
            inout("xmm6") x6,
            inout("xmm7") x7,
            inout("xmm8") x8,
            inout("xmm9") x9,
            inout("xmm10") x10,
            inout("xmm11") x11,
            inout("xmm12") x12,
            inout("xmm13") x13,
            inout("xmm14") x14,
            inout("xmm15") x15,
            out("r11") _,
            out("xmm0") _,
            out("xmm1") _,
            out("xmm2") _,
            out("xmm3") _,
            out("xmm4") _,
            out("xmm5") _,
        );
    }
    let lanes = |x: __m128i| unsafe { std::mem::transmute::<__m128i, [u64; 2]>(x) };
    Kept { status, gpr: [rbx, rbp, rdi, rsi, r12, r13, r14, r15], xmm: [lanes(x6), lanes(x7), lanes(x8), lanes(x9), lanes(x10), lanes(x11), lanes(x12), lanes(x13), lanes(x14), lanes(x15)] }
}

