//! The `freestanding` target (4.1d): programs, tasks included, run without an operating system. The
//! image is loaded into this process as a boot loader would load it (its segments at their offsets
//! from each other; the code reaches its data relative to itself) and its entry called; the status
//! comes back with the address of the console the program wrote to.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

// The images are built by the compiler under test (`siq build --target freestanding`).
mod common;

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
    boot_then(image, |_| ())
}

/// `boot`, and `look` at the console's text while the memory of the image is still there.
fn boot_then(image: &[u8], look: impl Fn(&str)) -> (i64, String) {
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
        look(&text);
        #[cfg(windows)]
        VirtualFree(mem, 0, 0x8000);
        #[cfg(target_os = "linux")]
        munmap(mem, size);
        (exit.status, text)
    }
}

fn build(src: &str, leaks: bool) -> Vec<u8> {
    match common::build_target("t.sq", src, "freestanding", leaks) {
        Some(Ok(image)) => image,
        other => panic!("not built: {:?}", other.map(|r| r.err())),
    }
}

fn interpret(src: &'static str) -> String {
    common::interp(src).unwrap()
}

/// The task programs give the interpreter's output on the console, without leaks.
#[test]
fn task_programs_run_freestanding() {
    for src in [include_str!("cli/run/task_order.sq"), include_str!("cli/run/task_pingpong.sq"), include_str!("lib/task_channels.sq"), include_str!("lib/task_select_par.sq"), include_str!("lib/task_heap_results.sq"), include_str!("lib/task_float_result.sq")] {
        let (status, out) = boot(&build(src, true));
        assert_eq!((status, out), (0, interpret(src)));
    }
}

/// The wide loads and stores, and constant lists in the static data of the image.
#[test]
fn wide_words_and_constant_lists_run_freestanding() {
    for src in [include_str!("lib/wide_words.sq"), include_str!("lib/const_lists.sq")] {
        let (status, out) = boot(&build(src, true));
        assert_eq!((status, out), (0, interpret(src)));
    }
}

/// A hundred thousand tasks in a ring fit the arena; a trap returns 101 with the message and the trace
/// on the console, a deadlock too; files and the network are refused.
#[test]
fn freestanding_limits_and_failures() {
    let ring = "use std.task\nlet n=100000\nlet first:task.Channel[Int]=task.channel()\nlet total=task.scope(|s|{\nvar link=first\nfor _i in 0..n{\nlet from=link\nlet to:task.Channel[Int]=task.channel()\nlet _h=s.spawn(||{\nmatch from.recv(){\nsome(v)=>to.send(v+1)\nnone=>to.close()\n}\n})\nlink=to\n}\nfirst.send(0)\nlink.recv().unwrap_or(-1)\n})\nprint(total)\n";
    assert_eq!(boot(&build(ring, true)), (0, "100000\n".to_string()));
    assert_eq!(boot(&build("print(1)\nio.eprint(\"two\")\nprint(3)\n", true)), (0, "1\ntwo\n3\n".to_string()));
    let (status, out) = boot(&build(include_str!("cli/run/task_scope_error.sq"), false));
    assert_eq!(status, 101);
    // The numbers of the closures count those of the library before them (they change when the library's do).
    let named = out.lines().nth(2).unwrap_or("");
    assert!(out.starts_with("spawned\nerror: index 3 out of bounds for length 0\n  in main.closure") && named.starts_with("  in main.closure") && named.ends_with(" at t.sq:5") && named.matches(".closure").count() == 2, "{out}");
    let (status, out) = boot(&build(include_str!("cli/run/task_deadlock.sq"), false));
    assert_eq!((status, out.as_str()), (101, "waiting\nerror: deadlock: every task is waiting\n  in task.Channel.recv[Int]\n  in main at t.sq:4\n"));
    // `io.write` has no newline and `proc.exit` ends the entry with its status; standard input is refused.
    assert_eq!(boot(&build("use std.proc\nio.write(\"a\")\nio.write(\"b\")\nproc.exit(5)\nprint(\"not reached\")\n", true)), (5, "ab".to_string()));
    let errs = common::build_target("t.sq", "use std.fs\nprint(fs.exists(\"x\"))\n", "freestanding", false).unwrap().unwrap_err();
    assert!(errs[0].contains("E0218") && errs[0].contains("no operating system"), "{errs:?}");
    let errs = common::build_target("t.sq", "print(io.read_line().unwrap_or(\"\"))\n", "freestanding", false).unwrap().unwrap_err();
    assert!(errs[0].contains("no standard input"), "{errs:?}");
}

/// 9.895: the arena is used up: the fallible functions of a list say so as a value, and a trap keeps its message.
#[test]
fn an_arena_that_is_used_up_is_a_value() {
    let (status, out) = boot(&build(include_str!("bare/no_memory.sq"), false));
    assert_eq!(out.lines().take(7).collect::<Vec<_>>(), ["err(OutOfMemory) err(OutOfMemory) ok(0)", "true", "true true true true", "true true true true", "true true true true", "item 999", "error: index 1000 out of bounds for length 1000"], "{out}");
    assert_eq!(status, 101, "{out}");
}

/// The program runs on a stack of the image (1 MiB) and checks it: a recursion ten thousand deep runs, one without end is the trap with its message and trace, the caller gets
/// its registers and stack back, and nothing was written further below the limit than a small frame needs: with small frames, with frames of 60 KB (they are compared before they
/// are taken, whichever way they are entered), and with calls that pass a hundred arguments on the stack.
#[test]
fn a_stack_overflow_traps_and_writes_nothing_below_the_stack() {
    let small = "fn down(n: Int) -> Int {\nif n == 0 {\n0\n} else {\n1 + down(n - 1)\n}\n}\n".to_string();
    let sum = |n: usize, at: &str| (0..n).map(|i| format!("a{i}{at}")).collect::<Vec<_>>().join(" + ");
    // (every element another number: equal ones are computed once and the frame shrinks to a few values, which would test nothing)
    let arrays: String = (0..30).map(|i| format!("let a{i}: Array[Int, 256] = [{}]\n", (0..256).map(|j| format!("n + {}", i * 256 + j)).collect::<Vec<_>>().join(", "))).collect();
    let large = format!("fn down(n: Int) -> Int {{\n{arrays}let r = if n == 0 {{ 0 }} else {{ down(n - 1) }}\nr + {}\n}}\n", sum(30, "[n % 256]"));
    let params: Vec<String> = (0..100).map(|i| format!("a{i}: Int")).collect();
    let turned: Vec<String> = (0..100).map(|i| format!("a{}", (i + 1) % 100)).collect();
    let many = format!("fn turn(n: Int, {}) -> Int {{\nif n == 0 {{\n{}\n}} else {{\n1 + turn(n - 1, {})\n}}\n}}\nfn down(n: Int) -> Int {{\nturn(n, {})\n}}\n", params.join(", "), sum(100, ""), turned.join(", "), (0..100).map(|i| format!("n + {i}")).collect::<Vec<_>>().join(", "));
    for (name, f, fits, named) in [("small frames", &small, 10_000, "down"), ("large frames", &large, 9, "down"), ("many arguments", &many, 200, "turn")] {
        for flags in [&[][..], &["--no-opt"]] {
            let program = |n: u64| {
                let src = format!("use std.x86\n{f}fn main() !ring0 !unsafe {{\nunsafe {{\nio.print(\"{{x86.stack_limit()}}\")\n}}\nio.print(\"{{down({n})}}\")\n}}\n");
                common::build_target_with("t.sq", &src, "freestanding", flags).expect("it checks").unwrap_or_else(|e| panic!("{name}: {e:?}"))
            };
            let clean = |text: &str| {
                let limit: usize = text.lines().next().unwrap().parse().unwrap();
                // The room below the limit (8 KiB) but for its first 512 bytes: the memory was zero when the image was loaded.
                let room = unsafe { std::slice::from_raw_parts((limit - 8192) as *const u8, 8192 - 512) };
                assert!(room.iter().all(|&b| b == 0), "{name} {flags:?}: written below the stack");
            };
            let (status, out) = boot_then(&program(fits), clean);
            assert_eq!((status, out.lines().count()), (0, 2), "{name} {flags:?}: {out}");
            for _ in 0..2 {
                let (status, out) = boot_then(&program(1 << 40), clean);
                let rest = out.split_once('\n').unwrap().1;
                assert_eq!(status, 101, "{name} {flags:?}: {out}");
                assert!(rest.starts_with(&format!("error: stack overflow: recursion too deep for the stack of the image\n  in {named} at t.sq:")) && out.contains("  in main at t.sq:"), "{name} {flags:?}: {out}");
            }
        }
    }
}

/// What a function takes of the stack below its frame has the check of a frame: the C memory of a struct that goes to a C function by value, and that of a struct that comes back.
/// Nothing is written further below the limit than a small frame needs.
#[test]
fn what_a_call_takes_of_the_stack_is_checked() {
    let head = "use std.x86\n@layout(c)\nstruct Big {\na: Array[U64, 300]\n}\nextern \"c\" {\n@fnptr\nfn give(f: Ptr[U8], s: Big) -> U64\n@fnptr\nfn get(f: Ptr[U8]) -> Big\n}\n@naked\nfn same() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"mov rax, rdi; ret\")\n}\n}\n";
    for (name, call) in [("an argument", "give(Ptr.from_addr(x86.fn_addr(same)), Big { a: Array.fill(0x1122334455667788) })"), ("a result", "get(Ptr.from_addr(x86.fn_addr(same))).a[0]")] {
        for flags in [&[][..], &["--no-opt"]] {
            let program = |n: u64| {
                let src = format!("{head}fn down(n: Int) -> Int !ring0 !unsafe !ffi {{\nlet k = unsafe {{ {call} }}\nif n == 0 {{ 0 }} else {{ 1 + down(n - 1) + (k & 0).to[Int]() }}\n}}\n@arena(67108864)\nfn main() !ring0 !unsafe !ffi {{\nunsafe {{\nio.print(\"{{x86.stack_limit()}}\")\nio.print(\"{{down({n})}}\")\n}}\n}}\n");
                common::build_target_with("t.sq", &src, "freestanding", flags).unwrap().unwrap_or_else(|e| panic!("{name} {flags:?}: {e:?}"))
            };
            let (status, out) = boot_then(&program(50), |t| nothing_below(name, t, 512));
            assert_eq!((status, out.lines().nth(1)), (0, Some("50")), "{name}: {out}");
            let (status, out) = boot_then(&program(1 << 40), |t| nothing_below(name, t, 512));
            assert_eq!(status, 101, "{name}: {out}");
            assert!(out.contains("\nerror: stack overflow: recursion too deep for the stack of the image\n  in down at t.sq:") && out.contains("  in main at t.sq:"), "{name}: {out}");
        }
    }
}

/// The room below the limit that the first line of `text` names is as it was when the image was loaded, zero, but for its first `spare` bytes.
fn nothing_below(name: &str, text: &str, spare: usize) {
    let limit: usize = text.lines().next().unwrap().parse().unwrap();
    let room = unsafe { std::slice::from_raw_parts((limit - 8192) as *const u8, 8192 - spare) };
    assert!(room.iter().all(|&b| b == 0), "{name}: written below the stack");
}

/// The drop functions do not compare the stack: a value whose type is nested hundreds deep, with no recursive type in it, is dropped in the room below the limit too.
#[test]
fn a_value_of_a_deeply_nested_type_is_dropped_on_a_bounded_stack() {
    let n = 600;
    let types: String = (1..n).map(|i| format!("struct S{i} {{\na: S{}\nb: Int\n}}\nfn m{i}(n: Int) -> S{i} {{\nS{i} {{ a: m{}(n), b: n }}\n}}\n", i - 1, i - 1)).collect();
    // Once the value is made the limit goes up to a little below the stack pointer, and the 8 KiB under it are cleared.
    let src = format!(
        "use std.x86\nstruct S0 {{\na: List[Int]\n}}\nfn m0(n: Int) -> S0 {{\nS0 {{ a: [n, n] }}\n}}\n{types}@arena(67108864)\nfn main() !ring0 !unsafe {{\nvar kept = [m{}(3)]\nunsafe {{\nx86.set_stack_limit(x86.stack_limit() + 1048576 - 1000)\nlet from = x86.stack_limit() - 8192\nfor k in 0..1024 {{\nlet p: Ptr[U64] = Ptr.from_addr(from + 8 * k.to[U64]())\np.write(0)\n}}\nio.print(\"{{x86.stack_limit()}}\")\n}}\nkept.clear()\nio.print(\"{{kept.len()}}\")\n}}\n",
        n - 1
    );
    let (status, out) = boot_then(&build(&src, false), |t| nothing_below("a drop", t, 4096));
    assert_eq!((status, out.lines().nth(1)), (0, Some("0")), "a drop: {out}");
}

/// 7.9: the callbacks of `tests/bounds/ok_callbacks.sq` (bounded, so they neither allocate nor stop) print the same console on a
/// machine without an operating system as on the interpreter.
#[test]
fn bounded_callbacks_run_freestanding() {
    let src = include_str!("bounds/ok_callbacks.sq");
    let (status, out) = boot(&build(src, true));
    assert_eq!((status, out), (0, interpret(src)));
}

/// 4.1g3: a freed large block (above the size classes) is taken back: a later allocation uses it, neighbours become one block, and a block at the end of what the arena gave out goes
/// back to the arena. Each program asks for many times its arena over its life and never holds more than it at once. The image is run here as a boot loader would run it.
#[test]
fn freed_large_blocks_are_taken_back() {
    // Two hundred lists, each larger than the one before (400 KB to 2.8 MB), one at a time: no size comes twice.
    let growing = "@arena(8388608)\npub fn main() !io {\nvar total = 0\nfor i in 0..200 {\nvar xs: List[Int] = List.with_capacity(50000 + i * 1500)\nxs.push(i)\ntotal += xs[0]\n}\nprint(total)\n}\n";
    assert_eq!(boot(&build(growing, true)), (0, "19900\n".to_string()));
    // Four lists of 1.6 MB held together and freed, then one of 6.4 MB in an arena of 8 MiB: it fits only where the four were, as one block.
    let merged = "@arena(8388608)\nfn small(n: Int) -> Int {\nvar keep: List[List[Int]] = []\nfor i in 0..4 {\nvar xs: List[Int] = List.with_capacity(200000)\nxs.push(i + n)\nkeep.push(xs)\n}\nkeep[0][0] + keep[3][0]\n}\nfn big(n: Int) -> Int {\nvar xs: List[Int] = List.with_capacity(800000)\nxs.push(n)\nxs[0]\n}\npub fn main() !io {\nvar total = 0\nfor round in 0..50 {\ntotal += small(round) + big(round)\n}\nprint(total)\n}\n";
    assert_eq!(boot(&build(merged, true)), (0, "3825\n".to_string()));
    // Freed in the other order and with a small block kept between rounds: the lists of one round are merged whichever goes first.
    let kept = "@arena(8388608)\npub fn main() !io {\nvar names: List[Str] = []\nfor round in 0..100 {\nvar a: List[Int] = List.with_capacity(100000 + (round % 7) * 9000)\nvar b: List[Int] = List.with_capacity(300000 - (round % 5) * 11000)\nvar c: List[Int] = List.with_capacity(150000 + (round % 3) * 30000)\na.push(round)\nb.push(a[0])\nc.push(b[0])\nnames.push(\"round {c[0]}\")\n}\nprint(names.len())\nprint(names[99])\n}\n";
    assert_eq!(boot(&build(kept, true)), (0, "100\nround 99\n".to_string()));
    // Memory taken back is not clean: buffers, maps and sets made in it still start as they must (a buffer all zeros, a table empty), and a live buffer keeps its own.
    let dirty = "@arena(8388608)\nfn dirty(n: Int) -> Int {\n    var b: Buf[U8] = Buf.new(n)\n    b.fill(255.to[U8]())\n    var xs: List[Int] = List.with_capacity(n / 8)\n    for _i in 0..n / 8 {\n        xs.push(-1)\n    }\n    b[0].to[Int]() + xs[n / 8 - 1]\n}\nfn clean(n: Int) -> Int {\n    let b: Buf[U8] = Buf.new(n)\n    var bad = 0\n    for i in 0..n {\n        if b[i] != 0.to[U8]() { bad += 1 }\n    }\n    let w: Buf[U32] = Buf.new(n / 4)\n    for i in 0..n / 4 {\n        if w[i] != 0.to[U32]() { bad += 1 }\n    }\n    var m: Map[Int, Int] = Map.new()\n    for i in 0..20000 {\n        let _p = m.insert(i, i)\n    }\n    for i in 0..40000 {\n        match m.get(i) {\n            some(v) => if i >= 20000 or v != i { bad += 1 }\n            none => if i < 20000 { bad += 1 }\n        }\n    }\n    var s: Set[Int] = Set.new()\n    for i in 0..20000 {\n        let _q = s.insert(i * 3)\n    }\n    for i in 0..60000 {\n        if s.contains(i) != (i % 3 == 0) { bad += 1 }\n    }\n    bad\n}\npub fn main() !io {\n    var total = 0\n    for round in 0..6 {\n        total += dirty(1500000 + round * 1000) - 254\n        total += clean(900000 + round * 5000)\n        total += dirty(300000)\n        let keep: Buf[U8] = Buf.new(200000)\n        total += dirty(700000) - 254 + clean(1000000) + keep[199999].to[Int]()\n    }\n    print(total)\n}\n";
    assert_eq!(boot(&build(dirty, true)), (0, "1524\n".to_string()));
}
