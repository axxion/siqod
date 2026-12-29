//! 9.629: the size of an allocation is checked before it is computed, on every back end (finding F-002 of an independent review: `List.with_capacity(1 << 61)`
//! multiplied the count by 8 in 64 bits, got 0, asked the allocator for 24 bytes and let `push` write past them). A list, buffer, deque or heap of 2^40
//! elements or more, and a text of 2^40 bytes or more, is `out of memory` on the interpreter, natively and on wasm, whatever the machine has, with status
//! 101; a negative `Buf.new` length is `bad buffer length`; below the limit the machine decides (wasm: 2^28 elements, a 32-bit memory) and nothing wraps.
//!
//! One program holds every constructor (`SITES`), the first argument names the one to run and the second is the size, so each back end builds it once
//! and runs it many times: the fixed sizes of the report (2^61, 2^62, `Int.max_value()`, 2^61 + 1, 2^43, 2^40), the places where a 64-bit product
//! wraps (the sizes whose product with 8 or 16 is 0, a few below and above 2^61, 2^62, 2^63 and 2^40), and a seeded random walk over them. The
//! same size must give the same first line on every back end. The mutant removes the guard of one site from the compiler's own source and
//! builds that compiler (the guard is generated code, so only a compiler built without it can show that the test sees the loss).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The constructors, `NAME` of the first argument. Each ends by printing a number that depends on the result, so the optimizer cannot drop it.
const SOURCE: &str = r#"use std.io
use std.env
use std.deque
use std.heap
use std.rand
use std.png
use std.slotmap
use std.bigint
use std.decimal
struct P {
    a: Int
    b: Int
}
pub fn main() !io !env !rand {
    let args = env.args()
    let site = args[0]
    let n = args[1].int()
    if site == "list_cap" {
        var xs: List[Int] = List.with_capacity(n)
        xs.push(42)
        io.print("{xs.len()}")
    } else if site == "list_cap_flat" {
        var xs: List[P] = List.with_capacity(n)
        xs.push(P { a: 1, b: 2 })
        io.print("{xs.len()}")
    } else if site == "list_cap_str" {
        var xs: List[Str] = List.with_capacity(n)
        xs.push("a")
        io.print("{xs.len()}")
    } else if site == "buf_int" {
        let b: Buf[Int] = Buf.new(n)
        io.print("{b.len()}")
    } else if site == "buf_u8" {
        let b: Buf[U8] = Buf.new(n)
        io.print("{b.len()}")
    } else if site == "buf_f32" {
        let b: Buf[F32] = Buf.new(n)
        io.print("{b.len()}")
    } else if site == "str_repeat" {
        io.print("{"x".repeat(n).byte_len()}")
    } else if site == "str_repeat2" {
        io.print("{"ab".repeat(n).byte_len()}")
    } else if site == "pad_left" {
        io.print("{"ab".pad_left(n).byte_len()}")
    } else if site == "deque_cap" {
        var d: deque.Deque[Int] = deque.Deque.with_capacity(n)
        d.push_back(1)
        io.print("{d.len()}")
    } else if site == "heap_cap" {
        var h: heap.Heap[Int] = heap.Heap.with_capacity(n)
        h.push(1)
        io.print("{h.len()}")
    } else if site == "slotmap_cap" {
        var m: slotmap.SlotMap[Int] = slotmap.SlotMap.with_capacity(n)
        let k = m.insert(7)
        io.print("{m.len()}")
    } else if site == "rand_bytes" {
        io.print("{rand.bytes(n).len()}")
    } else if site == "png_new" {
        io.print("{png.Image.new(n, 1).rgba.len()}")
    } else if site == "list_times" {
        io.print("{([1, 2] * n).len()}")
    } else if site == "bigint_shl" {
        io.print("{bigint.one().shl(n).bits()}")
    } else if site == "bigint_pow" {
        io.print("{bigint.of(3).pow(n).bits()}")
    } else if site == "decimal_pi" {
        io.print("{decimal.pi(n).scale()}")
    } else if site == "join_shared" {
        let big = "x".repeat(1 << 20)
        var parts: List[Str] = []
        var i = 0
        while i < n {
            parts.push(big)
            i += 1
        }
        io.print("{Str.join_all(parts).byte_len()}")
    } else {
        io.print("no site {site}")
    }
}
"#;

/// The `NAME` of each constructor the program above runs (the first argument).
const SITES: [&str; 18] = [
    "list_cap", "list_cap_flat", "list_cap_str", "buf_int", "buf_u8", "buf_f32", "str_repeat", "str_repeat2", "pad_left", "deque_cap", "heap_cap", "slotmap_cap",
    "rand_bytes", "png_new", "list_times", "bigint_shl", "bigint_pow", "decimal_pi",
];

/// 9.661: the sites that are not constructors of a size but loops over a count (`List * n`, the shifts, powers and scales of the numbers of any size): a count of 2^40 or more is refused
/// before the first element is made, and below it the work is the program's own (a shift by 2^28 bits is 9 million limbs: a wasm memory has them, so no size under the limit is tried there).
const COUNTED: [&str; 4] = ["list_times", "bigint_shl", "bigint_pow", "decimal_pi"];

const OOM: &str = "out of memory";
const LIMIT: i64 = 1 << 40;

/// What a run ended with: the trap line (`None` when it ended normally), what it printed, the status.
#[derive(Debug, PartialEq, Clone)]
struct Ended {
    trap: Option<String>,
    out: String,
    status: i32,
}

fn ended(status: i32, out: &str, err: &str) -> Ended {
    let trap = err.lines().filter(|l| l.starts_with("error: ")).last().map(|l| l["error: ".len()..].to_string());
    Ended { trap, out: out.replace("\r\n", "\n").trim().to_string(), status }
}

fn interp(dir: &Path, name: &str, site: &str, n: i64) -> Ended {
    let o = common::siq_in(dir, &["run", name, "--", site, &n.to_string()]);
    ended(o.status, &o.stdout, &o.stderr)
}

fn native(exe: &Path, site: &str, n: i64) -> Ended {
    let o = common::run_exe(exe, &[site, &n.to_string()]);
    ended(o.status.code().unwrap_or(-1), &String::from_utf8_lossy(&o.stdout), &String::from_utf8_lossy(&o.stderr))
}

/// The command that runs a module (`wasm.rs` has the same): `SIQOD_WASMTIME`, `wasmtime` or node's `wasi`.
fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

fn wasm(module: &Path, rt: &[String], site: &str, n: i64) -> Ended {
    let mut c = Command::new(&rt[0]);
    c.args(&rt[1..]).arg(module).arg(site).arg(n.to_string());
    let o = common::output_within(&mut c).unwrap();
    // A module leaves by `proc_exit(101)` only. 143 is 128 + SIGTERM: a POSIX shell on Windows gives it to the native children of a process it ends (`timeout`, a stopped job), also
    // when the module had written its report already; seen once here and reproduced that way (9.895).
    assert_ne!(o.status.code(), Some(143), "the runtime was ended from outside (a time limit around the test run?), not by the module: {site}({n})\n{}", String::from_utf8_lossy(&o.stderr));
    ended(o.status.code().unwrap_or(-1), &String::from_utf8_lossy(&o.stdout), &String::from_utf8_lossy(&o.stderr))
}

/// The sizes of the report and the places a 64-bit product wraps.
fn fixed_sizes() -> Vec<i64> {
    let mut v = vec![1i64 << 61, 1 << 62, i64::MAX, (1 << 61) + 1, 1 << 43, 1 << 40, i64::MAX - 7, (1 << 61) - 1, (1 << 61) - 4, (1 << 61) - 5, (1 << 60) + 1];
    v.extend([(1i64 << 62) - 1, (1 << 62) + (1 << 61), i64::MAX - 8, i64::MAX - 15, (1 << 40) + 1, (1 << 41), (1 << 44), (1 << 59), (1 << 60)]);
    v
}

/// A seeded walk over the wrap points: `2^k` and `2^k` minus 0 to 40 for k = 40, 41, 42, 43, 59, 60, 61, 62, 63, with sizes between them.
fn random_sizes(seed: u64, count: usize) -> Vec<i64> {
    let mut x = seed;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut v = vec![];
    for _ in 0..count {
        let k = [40u32, 41, 42, 43, 59, 60, 61, 62][(next() % 8) as usize];
        let d = (next() % 41) as i64;
        let base = 1i64 << k;
        v.push(match next() % 4 {
            0 => base.wrapping_sub(d).max(LIMIT),
            1 => base + d,
            2 => i64::MAX - d,
            _ => ((next() >> 1) as i64) | LIMIT,
        });
    }
    v
}

struct Built {
    dir: PathBuf,
    exe: PathBuf,
}

fn build_native(name: &str) -> Built {
    let exe = common::build_exe(name, SOURCE, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    Built { dir: exe.parent().unwrap().to_path_buf(), exe }
}

fn expect_oom(who: &str, site: &str, n: i64, e: &Ended) {
    assert_eq!((e.trap.as_deref(), e.status), (Some(OOM), 101), "{who}: {site}({n}) must end with `error: out of memory`: {e:?}");
}

/// For `png_new` the product of the width and the 4 bytes of a pixel is checked by `png.Image.new` itself (a size of more than `math.MAX_SAMPLES` bytes, or one whose
/// product does not fit, is refused with a message of its own) before the buffer is asked for.
fn oom_or_overflow(site: &str, e: &Ended) -> bool {
    site == "png_new" && e.trap.as_deref().is_some_and(|t| t.starts_with("png.Image.new: ") && t.contains("is too large")) && e.status == 101
}

fn check_huge(who: &str, site: &str, n: i64, e: &Ended) {
    if oom_or_overflow(site, e) {
        return;
    }
    expect_oom(who, site, n, e);
}

#[test]
fn every_constructor_refuses_a_size_over_the_limit_natively() {
    let b = build_native("alloc_limits_native");
    for site in SITES {
        for n in fixed_sizes() {
            let e = native(&b.exe, site, n);
            check_huge("native", site, n, &e);
        }
    }
    // The report's program: it printed `1` and ended with status 0.
    let e = native(&b.exe, "list_cap", i64::MAX);
    expect_oom("native", "list_cap", i64::MAX, &e);
    // A buffer of a negative length is `bad buffer length`, a list of one is empty and works.
    for n in [-1i64, i64::MIN, -(1 << 61)] {
        let e = native(&b.exe, "buf_int", n);
        assert_eq!((e.trap.as_deref(), e.status), (Some("bad buffer length"), 101), "{e:?}");
        let e = native(&b.exe, "list_cap", n);
        assert_eq!((e.trap.as_deref(), e.out.as_str(), e.status), (None, "1", 0), "{e:?}");
    }
    // Below the limit the program works (small sizes are the machine's to give).
    for site in SITES {
        let e = native(&b.exe, site, 5);
        assert!(e.trap.is_none() && e.status == 0, "{site}(5): {e:?}");
    }
    let _ = std::fs::remove_dir_all(&b.dir);
}

/// 9.731: one heap limit on every system. A native program may take 4 GiB from the system (`runtime.HEAP_LIMIT`) and no more: Windows and macOS counted it, the
/// Linux runtime did not, so the same program trapped on two systems and went on to 6 GiB on the third. This one keeps a 1 GiB list at a time (the pages are not
/// touched) and must stop with `error: out of memory`, status 101, after the third, on whichever system the test runs on (the sweep runs it on all three).
const HEAP_SOURCE: &str = r#"use std.io
fn main() !io {
    var keep: List[List[Int]] = []
    for i in 0..6 {
        var xs: List[Int] = List.with_capacity(134217728)
        xs.push(i)
        keep.push(xs)
        io.print("held {i + 1} GiB")
    }
    io.print("kept {keep.len()}")
}
"#;

#[test]
fn a_program_that_takes_more_than_the_heap_limit_traps_on_every_system() {
    let exe = common::build_exe("alloc_limits_heap", HEAP_SOURCE, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let e = ended(o.status.code().unwrap_or(-1), &String::from_utf8_lossy(&o.stdout), &String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((e.trap.as_deref(), e.status), (Some(OOM), 101), "{e:?}");
    assert_eq!(e.out, "held 1 GiB\nheld 2 GiB\nheld 3 GiB", "{e:?}");
}

/// 9.732: the allocator census (`SIQ_ALLOC_CENSUS=1 siq build --target linux`, `bench/perf/census.py`). A build without the variable has none of its code; with it the
/// program writes, when `main` returns, the word `SIQ1` and per size class the blocks allocated, the bytes asked for, the blocks live and the most live at once. Where
/// the test runs on x86-64 Linux the program is run and the table read: a thousand texts of 20 bytes are about 1,000 blocks of one small class, all of them live at once, and no other count is near it.
const CENSUS_SOURCE: &str = r#"use std.io
fn main() !io {
    var keep: List[Str] = []
    for i in 0..1000 {
        keep.push("{i}".pad_left(20))
    }
    io.print("{keep.len()}")
}
"#;

#[test]
fn the_allocator_census_counts_blocks_by_size_class_and_costs_nothing_when_off() {
    let dir = common::scratch("alloc_census");
    std::fs::write(dir.join("census.sq"), CENSUS_SOURCE).unwrap();
    let build = |env: bool| -> Vec<u8> {
        let args = ["build", "--target", "linux", "census.sq", "-o", if env { "on" } else { "off" }];
        let o = if env { common::siq_in_env(&dir, &args, "SIQ_ALLOC_CENSUS", "1".as_ref()) } else { common::siq_in(&dir, &args) };
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        std::fs::read(dir.join(if env { "on" } else { "off" })).unwrap()
    };
    let (off, on) = (build(false), build(true));
    assert!(on.len() > off.len(), "the census build has no code more than the plain one ({} and {} bytes)", on.len(), off.len());
    assert!(!off.windows(4).any(|w| w == b"SIQ1"), "a build without the census has its table");
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let exe = dir.join("on");
        let o = common::run_exe(&exe, &[]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let err = o.stderr;
        let at = err.windows(8).rposition(|w| w == b"SIQ1\0\0\0\0").expect("the table is not on standard error");
        let word = |k: usize| i64::from_le_bytes(err[at + 16 + 8 * k..at + 24 + 8 * k].try_into().unwrap());
        // 14 classes of four words each: blocks, bytes asked for, blocks live, most live at once. The thousand texts are in one small class, all live together.
        let one = (0..13).find(|c| word(c * 4) >= 1000).expect("no class holds the thousand texts");
        assert!(word(one * 4 + 3) >= 1000, "class {one}: {} blocks, {} at most live", word(one * 4), word(one * 4 + 3));
        assert!(word(one * 4 + 1) >= 1000 * 20, "bytes asked for: {}", word(one * 4 + 1));
        let total: i64 = (0..14).map(|c| word(c * 4)).sum();
        assert!(total >= 1000 && total < 10000, "{total} blocks in all");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_interpreter_says_the_same() {
    let dir = common::program("alloc_limits_interp.sq", SOURCE);
    for site in SITES {
        for n in fixed_sizes() {
            let e = interp(&dir, "alloc_limits_interp.sq", site, n);
            check_huge("interpreter", site, n, &e);
        }
    }
    for n in [-1i64, i64::MIN] {
        let e = interp(&dir, "alloc_limits_interp.sq", "buf_int", n);
        assert_eq!((e.trap.as_deref(), e.status), (Some("bad buffer length"), 101), "{e:?}");
    }
    for site in SITES {
        let e = interp(&dir, "alloc_limits_interp.sq", site, 5);
        assert!(e.trap.is_none() && e.status == 0, "{site}(5): {e:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A 32-bit memory has 2^28 elements at most (8 bytes each is 2 GiB, the most a block holds): the same text, from a lower size.
#[test]
fn wasm_says_the_same() {
    let Some(rt) = wasm_runtime() else {
        eprintln!("no WASI runtime (wasmtime or node): the wasm half is skipped");
        return;
    };
    let dir = common::program("alloc_limits_wasm.sq", SOURCE);
    let module = dir.join("m.wasm");
    let o = common::siq_in(&dir, &["build", "alloc_limits_wasm.sq", "--target", "wasm", "--check-leaks", "-o", "m.wasm"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = |site: &str| site.starts_with("str_repeat") || site == "pad_left" || site == "rand_bytes";
    for site in SITES {
        // A text may be up to what a block holds (2 GiB); the others are counted in elements, 2^28 at most.
        let mut sizes = fixed_sizes();
        if COUNTED.contains(&site) {
            for &n in &sizes {
                check_huge("wasm", site, n, &wasm(&module, &rt, site, n));
            }
            continue;
        }
        sizes.extend(if text(site) { vec![1i64 << 31, 1 << 32, (1 << 32) + 1, 1 << 35] } else { vec![(1i64 << 28) + 1, 1 << 31, 1 << 32, (1 << 32) + 1, 1 << 35] });
        for &n in &sizes {
            let e = wasm(&module, &rt, site, n);
            check_huge("wasm", site, n, &e);
        }
    }
    for n in [-1i64, i64::MIN] {
        let e = wasm(&module, &rt, "buf_int", n);
        assert_eq!((e.trap.as_deref(), e.status), (Some("bad buffer length"), 101), "{e:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same seeded sizes on the three back ends give the same line and status (the wasm half where there is a runtime).
#[test]
fn a_random_walk_over_the_wrap_points_ends_the_same_everywhere() {
    let b = build_native("alloc_limits_walk");
    let dir = common::program("alloc_limits_walk_i.sq", SOURCE);
    let rt = wasm_runtime();
    let module = dir.join("m.wasm");
    if rt.is_some() {
        let o = common::siq_in(&dir, &["build", "alloc_limits_walk_i.sq", "--target", "wasm", "-o", "m.wasm"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    }
    let mut checked = 0;
    for (k, site) in SITES.iter().enumerate() {
        for n in random_sizes(0x9E3779B97F4A7C15 ^ (k as u64 + 1), 12) {
            let nat = native(&b.exe, site, n);
            check_huge("native", site, n, &nat);
            if let Some(rt) = &rt {
                let w = wasm(&module, rt, site, n);
                assert_eq!((&w.trap, w.status), (&nat.trap, nat.status), "wasm and native differ at {site}({n}): {w:?} {nat:?}");
            }
            // The interpreter is the slowest to start: a third of the sizes.
            if checked % 3 == 0 {
                let i = interp(&dir, "alloc_limits_walk_i.sq", site, n);
                assert_eq!((&i.trap, i.status), (&nat.trap, nat.status), "the interpreter and native differ at {site}({n}): {i:?} {nat:?}");
            }
            checked += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&b.dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The total of the parts of a join is never wrapped: a list of copies of one text of a mebibyte joins to 2^40 bytes or more
/// at 2^20 copies: `out of memory` on every back end (a 32-bit memory refuses 2^13 copies, 8 GiB, the same way).
#[test]
fn a_join_of_shared_parts_is_checked_as_a_sum() {
    let b = build_native("alloc_limits_join");
    for n in [1i64 << 20, (1 << 20) + 5, 1 << 21] {
        let e = native(&b.exe, "join_shared", n);
        expect_oom("native", "join_shared", n, &e);
    }
    let e = native(&b.exe, "join_shared", 3);
    assert_eq!((e.trap, e.out.as_str(), e.status), (None, "3145728", 0));
    let dir = common::program("alloc_limits_join_i.sq", SOURCE);
    for n in [1i64 << 20, 1 << 21] {
        let e = interp(&dir, "alloc_limits_join_i.sq", "join_shared", n);
        expect_oom("interpreter", "join_shared", n, &e);
    }
    if let Some(rt) = wasm_runtime() {
        let o = common::siq_in(&dir, &["build", "alloc_limits_join_i.sq", "--target", "wasm", "-o", "m.wasm"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let module = dir.join("m.wasm");
        for n in [1i64 << 13, (1 << 13) + 1, 1 << 20, 1 << 21] {
            let e = wasm(&module, &rt, "join_shared", n);
            expect_oom("wasm", "join_shared", n, &e);
        }
        let e = wasm(&module, &rt, "join_shared", 3);
        assert_eq!((e.trap, e.out.as_str(), e.status), (None, "3145728", 0));
    }
    let _ = std::fs::remove_dir_all(&b.dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Ptr.alloc` (`!unsafe`, outside the safe language, but it computes a size from a count as the others do): refused past the allocator's
/// limit, natively and on the interpreter.
#[test]
fn ptr_alloc_is_checked_too() {
    let src = r#"use std.io
use std.env
pub fn main() !io !env !unsafe {
    let n = env.args()[0].int()
    let p: Ptr[Int] = Ptr.alloc(n)
    io.print("{p.is_null()}")
    p.free()
}
"#;
    let exe = common::build_exe("alloc_limits_ptr", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let dir = common::program("alloc_limits_ptr_i.sq", src);
    for n in [1i64 << 61, 1 << 62, i64::MAX, (1 << 61) + 1, 1 << 47, 1 << 44] {
        let e = ended_run(common::run_exe(&exe, &[&n.to_string()]));
        expect_oom("native", "Ptr.alloc", n, &e);
        let o = common::siq_in(&dir, &["run", "alloc_limits_ptr_i.sq", "--", &n.to_string()]);
        expect_oom("interpreter", "Ptr.alloc", n, &ended(o.status, &o.stdout, &o.stderr));
    }
    let e = ended_run(common::run_exe(&exe, &["-1"]));
    assert_eq!(e.status, 101, "{e:?}");
    let e = ended_run(common::run_exe(&exe, &["4"]));
    assert_eq!((e.out.as_str(), e.status), ("false", 0), "{e:?}");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

fn ended_run(o: std::process::Output) -> Ended {
    ended(o.status.code().unwrap_or(-1), &String::from_utf8_lossy(&o.stdout), &String::from_utf8_lossy(&o.stderr))
}

/// `net.Udp.with_max_size(n)` made the buffer of a receive from `n + 1`: a negative `n` was a small block, and the system wrote the datagram into it
/// as a count of 2^64 - 15 (a heap overflow on Linux; Windows refused the length). The size is taken from 0 to 65535 now, and the receive of a datagram
/// larger than the size is dropped, as the sheet says.
#[test]
fn a_negative_or_huge_datagram_size_is_a_size_not_a_buffer_overflow() {
    let src = r#"use std.io
use std.env
use std.net
pub fn main() !io !env !net {
    let n = env.args()[0].int()
    let a = net.udp_bind("127.0.0.1:0").unwrap()
    let b = net.udp_bind("127.0.0.1:0").unwrap()
    let a2 = a.with_max_size(n).with_timeout(300)
    let _s = b.send_to(a2.local_addr(), Bytes.of([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50]))
    match a2.recv_from() {
        ok(p) => io.print("ok {p.0.len()}")
        err(e) => io.print("err {e}")
    }
}
"#;
    let exe = common::build_exe("alloc_limits_udp", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let dir = common::program("alloc_limits_udp_i.sq", src);
    for (n, want) in [(100i64, "ok 50"), (50, "ok 50"), (49, "err Timeout"), (0, "err Timeout"), (-1, "err Timeout"), (-16, "err Timeout"), (-100, "err Timeout"), (i64::MIN, "err Timeout"), (i64::MAX, "ok 50"), (1 << 61, "ok 50")] {
        let e = ended_run(common::run_exe(&exe, &[&n.to_string()]));
        assert_eq!((e.out.as_str(), e.status), (want, 0), "native, with_max_size({n}): {e:?}");
        let o = common::siq_in(&dir, &["run", "alloc_limits_udp_i.sq", "--", &n.to_string()]);
        let e = ended(o.status, &o.stdout, &o.stderr);
        assert_eq!((e.out.as_str(), e.status), (want, 0), "interpreter, with_max_size({n}): {e:?}");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The mutant: the guard of `List.with_capacity` is cut out of the compiler's source, that compiler is built, and the program of the report ends
/// the way the review found it (it printed `1`). Without this the test above would pass for a guard that is not there.
#[test]
#[cfg(feature = "slow")]
fn a_compiler_without_the_guard_of_with_capacity_is_caught() {
    let root = common::root().join("selfhost");
    let src = std::fs::read_to_string(root.join("src/codegen.sq")).unwrap();
    let anchor = "self.a.jcc(x64.CC_AE,big)\nif fw>0{";
    assert_eq!(src.matches(anchor).count(), 1, "the anchor of the mutant is gone from codegen.sq");
    // The count is not compared: the product wraps, and only the allocator's own limit (the second layer) is left, which a wrapped size does not reach.
    let dir = common::scratch("alloc_limits_mutant");
    copy_dir(&root, &dir.join("selfhost"));
    let mutated = src.replace(anchor, "if fw>0{");
    std::fs::write(dir.join("selfhost/src/codegen.sq"), mutated).unwrap();
    let mutant = dir.join("siq-mutant.exe");
    let o = common::siq_in(&dir.join("selfhost"), &["build", ".", "-o", &mutant.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let prog = dir.join("p.sq");
    std::fs::write(&prog, SOURCE).unwrap();
    let exe = dir.join("p.exe");
    let o = Command::new(&mutant).current_dir(&dir).args(["build", "p.sq", "-o", "p.exe"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let e = native(&exe, "list_cap", 1 << 61);
    assert!(e.trap.as_deref() != Some(OOM), "the mutant still says out of memory: the test cannot see a lost guard ({e:?})");
    let _ = std::fs::remove_dir_all(&dir);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if name == "target" {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(&name));
        } else {
            std::fs::copy(&p, to.join(&name)).unwrap();
        }
    }
}
