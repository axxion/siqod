//! 9.722: the interpreter's frame has one slot for each group of values that are never alive together (`color_slots` in `selfhost/src/interp.sq`),
//! not one for each value, so a call copies a frame a quarter of the size. The parallel moves of a jump (`edge_plan`, `transfer`) are decided on
//! slots: a jump may move its arguments one at a time only when no argument sits in the slot of a parameter written before it, and a value
//! computed late may sit in the slot of a parameter that died early. `frame_slots/swaps.sq` has the shapes where that goes wrong (a swap, cycles
//! of three to five, `a=t; b=y` with `y` in the slot of `a`, more than three parameters, branches that move the same parameters in different
//! orders, nested loops, lists, texts and structs swapped and then changed in place, a recursion with five parameters) and prints the lines of
//! `swaps.out`, made by the interpreter before the change, on the interpreter with and without the optimizer and as native code. The frame
//! of a call and the limit of 12,000 calls: a recursion that never ends must trap with the same message, 11,900 calls must run.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SWAPS: &str = include_str!("frame_slots/swaps.sq");
const WANT: &str = include_str!("frame_slots/swaps.out");

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for flags in [vec![], vec!["--no-opt"]] {
        let (out, trap) = common::interp_full(&lf(SWAPS), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap.as_deref()), (lf(WANT), None), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_same() {
    for (tag, flags) in [("opt", vec!["--check-leaks"]), ("noopt", vec!["--no-opt", "--check-leaks"])] {
        let exe = common::build_exe(&format!("slots_{tag}"), &lf(SWAPS), &flags).expect("it builds");
        let out = common::run_exe(&exe, &[]);
        assert_eq!(out.status.code(), Some(0), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{tag}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The calls of the interpreter are counted (12,000) and each keeps a native frame of `Interp.run`: a frame that grew would turn the count into a
/// stack overflow of the host with another message, and a recursion through many slots must still end with the counter's message.
#[test]
fn the_call_limit_is_the_counters() {
    let deep = "fn f(n:Int,a:Int,b:Int,c:Int,d:Int)->Int{\nif n==0{\na+b+c+d\n}else{\nf(n-1,b,c,d,a+1)\n}\n}\nfn main(){\nprint(f(11900,1,2,3,4))\n}\n";
    let (out, trap) = common::interp_full(deep, &["--no-opt"]).expect("it compiles");
    assert_eq!((out.as_str(), trap), ("11910\n", None));
    let endless = "fn f(n:Int,a:Int,b:Int)->Int{\nf(n+1,b,a)+1\n}\nfn main(){\nprint(f(0,1,2))\n}\n";
    let (out, trap) = common::interp_full(endless, &["--no-opt"]).expect("it compiles");
    assert_eq!((out.as_str(), trap.as_deref()), ("", Some("stack overflow: recursion too deep")));
}

/// 9.354: a frame larger than the pages the system has ready (`main` with 80 arrays, not optimized) stepped over the guard page and the program crashed. The
/// frame is touched page by page, so the stack grows, and one that ends is `stack overflow` as with small frames, on a thread too.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn frames_larger_than_the_guard_of_the_stack() {
    // (every element another number: equal ones are computed once and the frame of an optimized build shrinks, which would test nothing)
    let arrays = |n: usize, len: usize, from: &str| -> String {
        (0..n).map(|i| format!("    let a{i}: Array[Int, {len}] = [{}]\n", (0..len).map(|j| format!("{from}{}", i * len + j)).collect::<Vec<_>>().join(", "))).collect()
    };
    let sum = |n: usize, at: &str| (0..n).map(|i| format!("a{i}[{at}]")).collect::<Vec<_>>().join(" + ");
    let wide = |n: usize, len: usize| format!("fn main() {{\n{}    print({})\n}}\n", arrays(n, len, ""), sum(n, "7"));
    let deep = |main: &str| {
        let body = arrays(30, 256, "n + ");
        format!("use std.task\nfn deep(n: Int) -> Int {{\n{body}    let r = if n == 0 {{ 0 }} else {{ deep(n - 1) }}\n    r + {}\n}}\nfn main() {{\n    {main}\n}}\n", sum(30, "n % 256"))
    };
    let cases = [
        ("80 arrays", wide(80, 256), true),
        ("150 arrays", wide(150, 300), true),
        ("a few calls", deep("print(deep(9))"), true),
        ("a few calls on a thread", deep("print(task.spawn_thread(|| deep(9)).join())"), true),
        ("without end", deep("print(deep(100000000))"), false),
        ("without end on a thread", deep("print(task.spawn_thread(|| deep(100000000)).join())"), false),
    ];
    common::parallel(&cases, |(name, src, ends)| {
        let want = if *ends { common::interp(src).unwrap_or_else(|e| panic!("{name}: {e}")) } else { String::new() };
        for flags in [vec!["--no-opt"], vec![]] {
            let exe = common::build_exe("frame", src, &flags).unwrap_or_else(|e| panic!("{name}: {e}"));
            let o = common::run_limited(std::process::Command::new(&exe), 60);
            if *ends {
                assert_eq!((o.status, lf(&o.stdout), o.stderr.as_str()), (0, lf(&want), ""), "{name} {flags:?}");
            } else {
                assert!(o.status == 101 && o.stderr.contains("stack overflow"), "{name} {flags:?}: {} {}", o.status, o.stderr);
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    });
}

/// The C memory of a struct that a call passes by value, or gets back, is touched page by page as a frame is, on both sides of the call: a struct larger than the guard of the
/// stack works, on a thread too, and a recursion through such calls ends as `stack overflow`, whatever the size of the struct is against the guard.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn structs_by_value_larger_than_the_guard_of_the_stack() {
    let program = |words: usize, main: &str| {
        format!("use std.task\n@layout(c)\nstruct Big {{\n    a: Array[U64, {words}]\n}}\nextern \"c\" {{\n    @fnptr\n    fn turn(f: Ptr[U8], b: Big) -> Big\n}}\n@export(c)\nfn next(b: Big) -> Big {{\n    let n = b.a[0]\n    Big {{ a: Array.fill(if n == 0 {{ 7 }} else {{ again(n - 1) + 1 }}) }}\n}}\nfn again(n: U64) -> U64 {{\n    unsafe {{ turn(Ptr.from_addr(Ptr.of(next).addr()), Big {{ a: Array.fill(n) }}).a[7] }}\n}}\nfn main() {{\n    print({main})\n}}\n")
    };
    let mut cases = vec![];
    for words in [300, 2000, 9000] {
        cases.push((words, "again(3)", true));
        cases.push((words, "task.spawn_thread(|| again(3)).join()", true));
    }
    // (The handler of macOS calls a fault that is more than 64 KiB below the stack pointer an invalid access.)
    if !cfg!(target_os = "macos") {
        for words in [300, 2000, 9000] {
            cases.push((words, "again(1099511627776)", false));
            cases.push((words, "task.spawn_thread(|| again(1099511627776)).join()", false));
        }
    }
    common::parallel(&cases, |(words, main, ends)| {
        let exe = common::build_exe("byvalue", &program(*words, main), &[]).unwrap_or_else(|e| panic!("{words} {main}: {e}"));
        let o = common::run_limited(std::process::Command::new(&exe), 60);
        if *ends {
            assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, "10\n", ""), "{words} {main}");
        } else {
            assert!(o.status == 101 && o.stderr.contains("stack overflow"), "{words} {main}: {} {}", o.status, o.stderr);
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    });
}

/// A bad access is not called an overflow, however the address is to the stack: one near zero, and one far below the stack of the program, with pages between the two that are not there.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn an_access_far_below_the_stack_is_not_an_overflow() {
    for call in ["peek(16)", "peek(at)", "task.spawn_thread(|| peek(16)).join()", "task.spawn_thread(|| peek(at)).join()"] {
        let src = format!("use std.fs\nuse std.task\n\nfn peek(at: Int) -> U64 {{\n    unsafe {{\n        let p: Ptr[U64] = Ptr.from_addr(at.to[U64]())\n        p.read()\n    }}\n}}\n\nfn hex(s: Str) -> Int {{\n    var n = 0\n    for b in s.bytes() {{\n        let d = b.to[Int]()\n        n = n * 16 + (if d > 96 {{ d - 87 }} else {{ d - 48 }})\n    }}\n    n\n}}\n\nfn main() {{\n    let line = fs.read_text(\"/proc/self/maps\").unwrap().lines().filter(|l| l.ends_with(\"[stack]\"))[0]\n    let low = hex(line.split(\"-\")[0])\n    let at = low - 67108864\n    if at < 0 {{\n        return\n    }}\n    print(\"start\")\n    print({call})\n}}\n");
        let exe = common::build_exe("wild", &src, &[]).unwrap_or_else(|e| panic!("{call}: {e}"));
        let o = common::run_limited(std::process::Command::new(&exe), 60);
        assert!(o.status == 101 && o.stderr.starts_with("error: invalid memory access\n  in peek at wild.sq:"), "{call}: {} {}", o.status, o.stderr);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
