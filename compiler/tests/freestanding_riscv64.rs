//! The `freestanding-riscv64` target (5.4a): the programs of `freestanding.rs` run as the image of a kernel on the
//! `virt` machine of QEMU (`qemu-system-riscv64 -machine virt -bios none -kernel`), writing to its UART and ending it
//! with their status (the test finisher). Skipped where there is no `qemu-system-riscv64`; on Windows
//! the machine of the WSL distribution that `SIQ_QEMU_WSL` names is used.

mod common;

use std::path::PathBuf;
use std::process::Command;

/// The command that starts the emulator: itself, or `wsl` with the distribution of `SIQ_QEMU_WSL`.
fn qemu() -> Option<Vec<String>> {
    static Q: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();
    Q.get_or_init(|| {
        let mut ways = vec![vec!["qemu-system-riscv64".to_string()]];
        let works = |w: &Vec<String>| Command::new(&w[0]).args(&w[1..]).arg("--version").output().is_ok_and(|o| o.status.success());
        if cfg!(windows) && !works(&ways[0]) {
            // Stops the test when the distribution is named and does not answer.
            if let Some(d) = common::qemu_wsl() {
                ways.push(["wsl", "-d", &d, "--", "qemu-system-riscv64"].map(String::from).to_vec());
            }
        }
        ways.into_iter().find(works)
    })
    .clone()
}

/// `path` as the emulator sees it (`/mnt/c/..` in WSL).
fn seen_by(cmd: &[String], path: &std::path::Path) -> String {
    let s = path.to_string_lossy().into_owned();
    match s.replace('\\', "/").trim_start_matches("//?/").split_once(':') {
        Some((d, rest)) if cmd[0] == "wsl" => format!("/mnt/{}{rest}", d.to_lowercase()),
        _ => s,
    }
}

fn build(src: &str, leaks: bool) -> Vec<u8> {
    match common::build_target("t.sq", src, "freestanding-riscv64", leaks) {
        Some(Ok(image)) => image,
        other => panic!("not built: {:?}", other.map(|r| r.err())),
    }
}

fn interpret(src: &'static str) -> String {
    common::interp(src).unwrap()
}

fn word(b: &[u8], at: usize, n: usize) -> u64 {
    let mut w = [0u8; 8];
    w[..n].copy_from_slice(&b[at..at + n]);
    u64::from_le_bytes(w)
}

/// The image has one loadable segment at the start of the machine's RAM, entered at its first word, and the machine
/// type of RISC-V.
fn check_image(image: &[u8]) {
    assert_eq!(&image[..4], b"\x7fELF");
    assert_eq!(word(image, 16, 2), 2, "an executable file");
    assert_eq!(word(image, 18, 2), 243, "RISC-V");
    assert_eq!(word(image, 56, 2), 1, "one program header");
    let (off, vaddr, paddr, filesz, memsz) = (word(image, 64 + 8, 8), word(image, 64 + 16, 8), word(image, 64 + 24, 8), word(image, 64 + 32, 8), word(image, 64 + 40, 8));
    assert_eq!((vaddr, paddr), (0x8000_0000, 0x8000_0000));
    assert!(memsz > filesz && off as usize + filesz as usize <= image.len());
    let entry = word(image, 24, 8);
    assert!(entry >= vaddr && entry < vaddr + filesz, "the entry is in the code");
    // The first word is a jump: `auipc t6` (0x17 with rd = 31) for the far jump to the entry.
    assert_eq!(word(image, off as usize, 4) & 0xfff, 0xf97);
}

/// Boot the image: the standard output of the emulator (the UART) and the status the program ended it with (an
/// emulator that was stopped has none).
fn boot(image: &[u8]) -> (i32, String) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path: PathBuf = common::tmp_base().join(format!("siqod-rv64-boot-{}-{n}.elf", std::process::id()));
    std::fs::write(&path, image).unwrap();
    let q = qemu().unwrap();
    let mut cmd = Command::new(&q[0]);
    cmd.args(&q[1..]);
    cmd.args(["-machine", "virt", "-bios", "none", "-m", "512M", "-display", "none", "-serial", "stdio", "-monitor", "none", "-no-reboot", "-kernel"]).arg(seen_by(&q, &path));
    let out = common::output_within(&mut cmd).unwrap();
    let _ = std::fs::remove_file(&path);
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
}

#[test]
fn images_are_loadable_kernels() {
    for src in ["print(1)\n", include_str!("cli/run/task_order.sq"), include_str!("lib/task_channels.sq")] {
        check_image(&build(src, false));
    }
    // Files, the network and C are refused as on `freestanding`.
    let errs = common::build_target("t.sq", "use std.fs\nprint(fs.exists(\"x\"))\n", "freestanding-riscv64", false).unwrap().unwrap_err();
    assert!(errs[0].contains("E0218") && errs[0].contains("no operating system"), "{errs:?}");
}

/// The task programs give the interpreter's output on the UART, without leaks.
#[test]
fn task_programs_run_freestanding_on_riscv64() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    for src in [include_str!("cli/run/task_order.sq"), include_str!("cli/run/task_pingpong.sq"), include_str!("lib/task_channels.sq"), include_str!("lib/task_select_par.sq"), include_str!("lib/task_heap_results.sq"), include_str!("lib/f32_bits.sq"), include_str!("lib/task_float_result.sq")] {
        let (status, out) = boot(&build(src, true));
        assert_eq!((status, out), (0, interpret(src)));
    }
}

/// A hundred thousand tasks in a ring fit the arena; a trap ends the machine with 101 and the message and the trace on
/// the UART, a deadlock too, and a wild access is a trap with the trace that starts at the faulting instruction.
#[test]
fn freestanding_riscv64_limits_and_failures() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    // The arena is the program's to choose (`@arena` on `main`): a hundred thousand tasks need more than the 64 MiB of
    // the default, one that is too small ends in `out of memory`.
    let ring = "use std.task\n@arena(268435456)\npub fn main() !io !async {\nlet n=100000\nlet first:task.Channel[Int]=task.channel()\nlet total=task.scope(|s|{\nvar link=first\nfor _i in 0..n{\nlet from=link\nlet to:task.Channel[Int]=task.channel()\nlet _h=s.spawn(||{\nmatch from.recv(){\nsome(v)=>to.send(v+1)\nnone=>to.close()\n}\n})\nlink=to\n}\nfirst.send(0)\nlink.recv().unwrap_or(-1)\n})\nprint(total)\n}\n";
    assert_eq!(boot(&build(ring, true)), (0, "100000\n".to_string()));
    let small = "@arena(262144)\npub fn main() !io {\nlet xs: List[Int] = List.with_capacity(1000000)\nprint(xs.len())\n}\n";
    let (status, out) = boot(&build(small, false));
    assert_eq!((status, out.lines().next()), (101, Some("error: out of memory")));
    assert_eq!(boot(&build("print(1)\nio.eprint(\"two\")\nprint(3)\n", true)), (0, "1\ntwo\n3\n".to_string()));
    let (status, out) = boot(&build(include_str!("cli/run/task_scope_error.sq"), false));
    assert_eq!(status, 101);
    // The numbers of the closures count those of the library before them (they change when the library's do).
    let named = out.lines().nth(2).unwrap_or("");
    assert!(out.starts_with("spawned\nerror: index 3 out of bounds for length 0\n  in main.closure") && named.starts_with("  in main.closure") && named.ends_with(" at t.sq:5") && named.matches(".closure").count() == 2, "{out}");
    let (status, out) = boot(&build(include_str!("cli/run/task_deadlock.sq"), false));
    assert_eq!((status, out.as_str()), (101, "waiting\nerror: deadlock: every task is waiting\n  in task.Channel.recv[Int]\n  in main at t.sq:4\n"));
    let wild = "use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n";
    let (status, out) = boot(&build(wild, false));
    assert_eq!(status, 101);
    assert!(out.starts_with("error: invalid memory access\n  in peek at t.sq:8\n"), "{out}");
}

/// 9.895: the arena is used up: the fallible functions of a list say so as a value, and a trap keeps its message.
#[test]
fn an_arena_that_is_used_up_is_a_value_on_riscv64() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    let (status, out) = boot(&build(include_str!("bare/no_memory.sq"), false));
    assert_eq!(out.lines().take(7).collect::<Vec<_>>(), ["err(OutOfMemory) err(OutOfMemory) ok(0)", "true", "true true true true", "true true true true", "true true true true", "item 999", "error: index 1000 out of bounds for length 1000"], "{out}");
    assert_eq!(status, 101, "{out}");
}

/// `io.write` puts its text on the UART as `io.print` and `io.eprint` do (it wrote nothing here and ended with status 0), in the order of the calls: with the passes and without them.
#[test]
fn every_way_to_write_reaches_the_uart() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    let src = "fn main() {\n    io.write(\"w1 \")\n    io.eprint(\"e\")\n    io.write(\"w2\\n\")\n    print(\"p\")\n    io.write(\"\")\n    let xs = [1, 2, 3]\n    let i = xs.len()\n    io.write(\"{xs}\\n\")\n    print(xs[i])\n}\n";
    for flags in [&[][..], &["--no-opt"][..]] {
        let image = common::build_target_with("t.sq", src, "freestanding-riscv64", flags).unwrap().unwrap();
        let (status, out) = boot(&image);
        assert_eq!(status, 101, "{flags:?}: {out}");
        assert!(out.starts_with("w1 e\nw2\np\n[1, 2, 3]\nerror: index 3 out of bounds for length 3\n"), "{flags:?}: {out}");
    }
}

/// A kernel with a timer interrupt (`@interrupt(7)`, the machine timer of the `virt` machine) and tasks: the handler
/// counts ticks in memory the main program waits on, and every register of the interrupted code comes back.
#[test]
fn a_kernel_with_a_timer_interrupt_and_tasks() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    let src = include_str!("freestanding/rv_timer.sq");
    assert_eq!(boot(&build(src, false)), (0, "kernel up\ntask a\ntask b\ntasks 3\nticks 3\n".to_string()));
}

/// The stack of the image has a bound: recursion past it is a trap, also with a heap below it that stays as it was, with
/// the timer interrupting and inside a handler. A few thousand frames fit.
#[test]
fn freestanding_riscv64_stack_overflow_is_a_trap() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    let message = "error: stack overflow: recursion too deep for the stack of the image";
    let deep = "fn deep(n: Int) -> Int {\n    let a = [n, n + 1]\n    if n == 0 {\n        return 0\n    }\n    let r = deep(n - 1)\n    (r + a[0] + a[1]) % 1000003\n}\npub fn main() !io {\n    print(\"{deep(2000)}\")\n    var xs: List[Int] = []\n    for i in 0..100000 {\n        xs.push(i)\n    }\n    print(\"{deep(1000000)} {xs.len()}\")\n}\n";
    let (status, out) = boot(&build(deep, false));
    assert_eq!((status, out.lines().take(2).collect::<Vec<_>>()), (101, vec!["3988", message]), "{out}");
    let forever = "fn down(n: Int) -> Int {\n    if n < 0 {\n        return 0\n    }\n    down(n + 1) + 1\n}\n";
    let plain = format!("{forever}pub fn main() !io {{\n    print(\"start\")\n    print(\"{{down(0)}}\")\n}}\n");
    let ticking = format!("@interrupt(7)\nfn tick() !unsafe !noalloc !nopanic {{\n    unsafe {{\n        let now: Ptr[U64] = Ptr.from_addr(0x0200BFF8)\n        let cmp: Ptr[U64] = Ptr.from_addr(0x02004000)\n        cmp.write_volatile(now.read_volatile().wrap_add(500))\n    }}\n}}\n{forever}pub fn main() !io !unsafe {{\n    print(\"start\")\n    unsafe {{\n        asm(\"sti\")\n    }}\n    print(\"{{down(0)}}\")\n}}\n");
    let in_handler = "fn down(n: U64) -> U64 !nopanic !noalloc {\n    if n == 0 {\n        return 0\n    }\n    down(n.wrap_sub(1)).wrap_add(1)\n}\n@interrupt(3)\nfn soft() !unsafe !noalloc !nopanic {\n    unsafe {\n        let msip: Ptr[U32] = Ptr.from_addr(0x02000000)\n        msip.write_volatile(0)\n        let out: Ptr[U64] = Ptr.from_addr(0x87000000)\n        out.write_volatile(down(100000000))\n    }\n}\npub fn main() !io !unsafe {\n    print(\"start\")\n    unsafe {\n        let msip: Ptr[U32] = Ptr.from_addr(0x02000000)\n        msip.write_volatile(1)\n        asm(\"sti\")\n    }\n    print(\"end\")\n}\n";
    for src in [plain.as_str(), ticking.as_str(), in_handler] {
        let (status, out) = boot(&build(src, false));
        assert_eq!((status, out.lines().take(2).collect::<Vec<_>>()), (101, vec!["start", message]), "{out}");
    }
}

/// An interrupt that arrives with no `@interrupt` handler for its cause is a trap that names the cause; the timer, which
/// is pending at a reset, does not arrive in a program without a handler for it.
#[test]
fn freestanding_riscv64_interrupts_without_a_handler() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv64");
        return;
    }
    let program = |cause: u32, arm: &str| format!("@interrupt({cause})\nfn handler() !unsafe !noalloc !nopanic {{\n}}\npub fn main() !io !unsafe {{\n    print(\"start\")\n    unsafe {{\n{arm}        asm(\"sti\")\n    }}\n    var i = 0\n    while i < 100000000 {{\n        i += 1\n    }}\n    print(\"end\")\n}}\n");
    let timer = "        let now: Ptr[U64] = Ptr.from_addr(0x0200BFF8)\n        let cmp: Ptr[U64] = Ptr.from_addr(0x02004000)\n        cmp.write_volatile(now.read_volatile().wrap_add(1000))\n";
    let software = "        let msip: Ptr[U32] = Ptr.from_addr(0x02000000)\n        msip.write_volatile(1)\n";
    for (src, cause) in [(program(11, timer), "7 (timer)"), (program(7, software), "3 (software)")] {
        let (status, out) = boot(&build(&src, false));
        let message = format!("error: interrupt {cause} has no @interrupt handler");
        assert_eq!((status, out.lines().take(2).collect::<Vec<_>>()), (101, vec!["start", message.as_str()]), "{out}");
    }
    assert_eq!(boot(&build(&program(11, ""), false)), (0, "start\nend\n".to_string()));
}

/// A handler has no parameters: `check` refuses what no target takes, and the RISC-V build the frame of x86-64 too.
#[test]
fn an_interrupt_handler_takes_no_parameters_on_riscv64() {
    let main = "fn main() {\n}\n";
    for attr in ["@interrupt(7)", "@interrupt"] {
        let src = format!("{attr}\nfn tick(p: Ptr[U64], n: U64) !unsafe !noalloc !nopanic {{\n}}\n{main}");
        let (ok, err) = common::check(&src);
        assert!(!ok && err.contains("E0529"), "{err}");
    }
    let frame = format!("use std.x86\n\n@interrupt(7)\nfn tick(f: Ptr[x86.InterruptFrame]) !unsafe !noalloc !nopanic {{\n}}\n{main}");
    let (ok, err) = common::check(&frame);
    assert!(ok, "{err}");
    let errs = common::build_target("t.sq", &frame, "freestanding-riscv64", false).unwrap().unwrap_err();
    assert!(errs[0].contains("E0529") && errs[0].contains("no parameters"), "{errs:?}");
}

/// The guard under the stack of the image is one region of a fixed size, so a function that could step over it is refused (E0481): what a call takes for its arguments counts with the frame.
/// Here the frame alone would do: 129,000 numbers that are alive together, and a call with 4,000 arguments on the stack. A stack slot for each of so many values is the only way to a frame of
/// this size, and the compiler takes time that grows with their square (more than half an hour), so the limit of the tests must go up too:
/// `SIQ_TEST_LIMIT=7200 cargo test --release --test freestanding_riscv64 -- --ignored`.
#[test]
#[ignore = "slow"]
fn the_arguments_of_a_call_count_with_the_frame_against_the_guard() {
    const REFUSED_FROM: usize = (1 << 20) - 4096;
    let (values, stack_args) = (129_000, 4_000);
    let count = stack_args + 6;
    let params: Vec<String> = (0..count).map(|i| format!("p{i}: Int")).collect();
    let src = format!(
        "fn many({}) -> Int {{\n    if p0 > 5 {{\n        return p1\n    }}\n    p{}\n}}\nfn wide(k: Int) -> Int {{\n    let xs = [{}]\n    many({}) + xs[k]\n}}\nfn main() {{\n    print(wide(3))\n}}\n",
        params.join(", "),
        count - 1,
        vec!["k & 7"; values].join(", "),
        vec!["k"; count].join(", ")
    );
    let errors = common::build_target_with("t.sq", &src, "freestanding-riscv64", &["--no-opt"]).expect("it checks").expect_err("it is refused");
    let text = errors.join("\n");
    let bytes: usize = text.split("error[E0481]: `wide` needs a stack frame of ").nth(1).and_then(|t| t.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{text}"));
    assert!(bytes >= REFUSED_FROM && bytes - 8 * stack_args < REFUSED_FROM, "{bytes}: the frame alone, or no reason to refuse");
}
