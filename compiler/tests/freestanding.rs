//! The `freestanding` target (4.1d): programs, tasks included, run without an operating system. The
//! image is loaded into this process as a boot loader would load it (its segments at their offsets
//! from each other; the code reaches its data relative to itself) and its entry called; the status
//! comes back with the address of the console the program wrote to.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

use siqod::codegen::Target;
use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::source::SourceFile;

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

#[repr(C)]
struct Exit {
    status: i64,
    console: *const u8,
}

fn word(b: &[u8], at: usize, n: usize) -> u64 {
    let mut w = [0u8; 8];
    w[..n].copy_from_slice(&b[at..at + n]);
    u64::from_le_bytes(w)
}

/// Load the `PT_LOAD` segments of `image` and call its entry: the status and the console's text.
fn boot(image: &[u8]) -> (i64, String) {
    let entry = word(image, 0x18, 8);
    let (phoff, phsize, phnum) = (word(image, 0x20, 8) as usize, word(image, 0x36, 2) as usize, word(image, 0x38, 2) as usize);
    let mut loads = vec![];
    for k in 0..phnum {
        let p = phoff + k * phsize;
        if word(image, p, 4) == 1 {
            loads.push((word(image, p + 8, 8) as usize, word(image, p + 16, 8), word(image, p + 32, 8) as usize, word(image, p + 40, 8) as usize));
        }
    }
    let lo = loads.iter().map(|l| l.1).min().unwrap();
    let hi = loads.iter().map(|l| l.1 + l.3 as u64).max().unwrap();
    let size = (hi - lo) as usize;
    unsafe {
        #[cfg(windows)]
        let mem = VirtualAlloc(std::ptr::null_mut(), size, 0x3000, 0x40);
        #[cfg(target_os = "linux")]
        let mem = mmap(std::ptr::null_mut(), size, 7, 0x22, -1, 0);
        assert!(!mem.is_null() && mem as isize != -1, "no memory for the image");
        for &(off, vaddr, filesz, _) in &loads {
            std::ptr::copy_nonoverlapping(image.as_ptr().add(off), mem.add((vaddr - lo) as usize), filesz);
        }
        let start: extern "sysv64" fn() -> Exit = std::mem::transmute(mem.add((entry - lo) as usize));
        let exit = start();
        let len = (exit.console as *const u64).read() as usize;
        let text = String::from_utf8_lossy(std::slice::from_raw_parts(exit.console.add(8), len)).into_owned();
        #[cfg(windows)]
        VirtualFree(mem, 0, 0x8000);
        #[cfg(target_os = "linux")]
        munmap(mem, size);
        (exit.status, text)
    }
}

fn build(src: &str, leaks: bool) -> Vec<u8> {
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    let Some((prog, mut cx)) = driver::build(&file, &mut diags, Options::default()) else { panic!("{}", siqod::diag::render_human(&diags, &file)) };
    siqod::codegen::executable(&prog, &mut cx, Target::Freestanding, siqod::runtime::RuntimeOptions { check_leaks: leaks, debug: false }).unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

fn interpret(src: &'static str) -> String {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
        let mut it = Interp::new(&prog, &cx);
        it.call(prog.main.unwrap(), vec![]).unwrap();
        let out = it.out.borrow().clone();
        out
    })
}

/// The task programs give the interpreter's output on the console, without leaks.
#[test]
fn task_programs_run_freestanding() {
    for src in [include_str!("cli/run/task_order.sq"), include_str!("cli/run/task_pingpong.sq"), include_str!("lib/task_channels.sq"), include_str!("lib/task_select_par.sq"), include_str!("lib/task_heap_results.sq"), include_str!("lib/task_float_result.sq")] {
        let (status, out) = boot(&build(src, true));
        assert_eq!((status, out), (0, interpret(src)));
    }
}

/// A hundred thousand tasks in a ring fit the arena; a trap returns 101 with the message and the trace
/// on the console, a deadlock too; files and the network are refused.
#[test]
fn freestanding_limits_and_failures() {
    let ring = "use std.task\nlet n=100000\nlet first:task.Channel[Int]=task.channel()\nvar link=first\nlet total=task.scope(|s|{\nfor _i in 0..n{\nlet from=link\nlet to:task.Channel[Int]=task.channel()\nlet _h=s.spawn(||{\nmatch from.recv(){\nsome(v)=>to.send(v+1)\nnone=>to.close()\n}\n})\nlink=to\n}\nfirst.send(0)\nlink.recv().unwrap_or(-1)\n})\nprint(total)\n";
    assert_eq!(boot(&build(ring, true)), (0, "100000\n".to_string()));
    assert_eq!(boot(&build("print(1)\nio.eprint(\"two\")\nprint(3)\n", true)), (0, "1\ntwo\n3\n".to_string()));
    let (status, out) = boot(&build(include_str!("cli/run/task_scope_error.sq"), false));
    assert_eq!(status, 101);
    assert!(out.starts_with("spawned\nerror: index out of bounds\n  in main.closure1.closure2 at t.sq:5\n"), "{out}");
    let (status, out) = boot(&build(include_str!("cli/run/task_deadlock.sq"), false));
    assert_eq!((status, out.as_str()), (101, "waiting\nerror: deadlock: every task is waiting\n  in task.Channel.recv[Int]\n  in main at t.sq:4\n"));
    let file = SourceFile::new("t.sq", "use std.fs\nprint(fs.exists(\"x\"))\n");
    let mut diags = vec![];
    let (prog, mut cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
    let errs = siqod::codegen::executable(&prog, &mut cx, Target::Freestanding, Default::default()).unwrap_err();
    assert!(errs[0].contains("no operating system"), "{errs:?}");
}
