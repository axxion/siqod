//! The SIR optimizer: it must not change what programs do, and each pass must do its job. The compiler under
//! test is driven through its command line: `siq run --opt=LIST` for what a program does, `siq sir --opt=LIST`
//! for the program the passes leave.

mod common;

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

/// Programs with a `main` that finish quickly: the examples and the test programs of the repository.
fn programs() -> Vec<PathBuf> {
    let mut files = vec![];
    for dir in ["../examples", "tests/opt", "tests/opt_traps", "tests/heap", "tests/lib", "tests/comptime"] {
        sources(&root().join(dir), &mut files);
    }
    // `win_main.sq` of the games opens a window and plays until a person closes it; the servers (`http_server.sq`, `netplay_echo/src/server.sq`) serve until stopped.
    // `bake_cache` prints how long it took and whether its files were there (it keeps them in `target/bake-cache`): `art.rs` runs it twice.
    files.retain(|p| !p.ends_with("bake_cache/src/main.sq"));
    // `background_worker` and `chunk_queue` print measured frame times, so two runs differ; `chunk_queue` also takes minutes on the interpreter.
    files.retain(|p| !p.ends_with("background_worker.sq") && !p.ends_with("chunk_queue.sq"));
    // A program that asks of the machine what it does not hold (a listen backlog above the system's limit: macOS keeps 128).
    files.retain(|p| !common::left_out_here(p));
    files.retain(|p| !p.ends_with("errors.sq") && !p.ends_with("concurrency.sq") && !p.ends_with("http_server.sq") && !p.ends_with("server.sq") && !p.ends_with("win_main.sq"));
    files
}

/// The passes, as the bits of a mask.
mod opt {
    pub const FOLD: u32 = 1;
    pub const PARAMS: u32 = 2;
    pub const BRANCH: u32 = 4;
    pub const CFG: u32 = 8;
    pub const DCE: u32 = 16;
    pub const INLINE: u32 = 32;
    pub const SROA: u32 = 64;
    pub const LOOP: u32 = 128;
    pub const PURE: u32 = 256;
    pub const MEMO: u32 = 512;
    pub const ALL: u32 = 1023;
    pub const NAMES: [(&str, u32); 10] = [("fold", FOLD), ("params", PARAMS), ("branch", BRANCH), ("cfg", CFG), ("dce", DCE), ("inline", INLINE), ("sroa", SROA), ("loop", LOOP), ("pure", PURE), ("memo", MEMO)];
}

/// The option that asks for the passes of `mask`.
fn flag(mask: u32) -> String {
    if mask == 0 {
        return "--no-opt".to_string();
    }
    let names: Vec<&str> = opt::NAMES.iter().filter(|(_, m)| mask & m != 0).map(|(n, _)| *n).collect();
    format!("--opt={}", names.join(","))
}

/// What `siq run --opt=...` does with the program: its output, and the trap message if it ends with one;
/// `None` when it does not compile.
fn interpret(text: &str, passes: u32) -> Option<(String, Option<String>)> {
    common::interp_full(text, &[&flag(passes)])
}

const SINGLE: [(&str, u32); 10] = opt::NAMES;

/// `f` on every item of `items`, on as many threads as there are processors (at most 16).
fn in_parallel<T: Sync>(items: &[T], f: impl Fn(&T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(16) {
            s.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    f(item);
                }
            });
        }
    });
}

#[test]
fn the_interpreter_sees_no_difference() {
    // Each run is a task of its own: a few programs take half a minute on the interpreter, and with the twelve runs of one program
    // one after the other they were the whole test (6 minutes). The runs with no pass come first, and the slowest programs start first.
    let programs = programs();
    let texts: Vec<String> = programs.iter().map(|p| std::fs::read_to_string(p).unwrap().replace("\r\n", "\n")).collect();
    let indices: Vec<usize> = (0..texts.len()).collect();
    let wants = std::sync::Mutex::new(vec![None; texts.len()]);
    in_parallel(&indices, |&i| {
        let started = std::time::Instant::now();
        let want = interpret(&texts[i], 0);
        wants.lock().unwrap()[i] = Some((want, started.elapsed()));
    });
    let wants: Vec<(Option<(String, Option<String>)>, std::time::Duration)> = wants.into_inner().unwrap().into_iter().map(Option::unwrap).collect();
    let mut tasks: Vec<(usize, &str, u32)> = vec![];
    for i in 0..texts.len() {
        if wants[i].0.is_some() {
            tasks.push((i, "all passes", opt::ALL));
            tasks.extend(SINGLE.iter().map(|&(pass, mask)| (i, pass, mask)));
        }
    }
    tasks.sort_by_key(|&(i, _, _)| std::cmp::Reverse(wants[i].1));
    in_parallel(&tasks, |&(i, what, mask)| {
        let name = programs[i].file_name().unwrap().to_string_lossy().to_string();
        let label = if mask == opt::ALL { what.to_string() } else { format!("only {what}") };
        assert_eq!(interpret(&texts[i], mask).as_ref(), wants[i].0.as_ref(), "{name}: {label}");
    });
    let compared = wants.iter().filter(|w| w.0.is_some()).count();
    assert!(compared >= 100, "{compared} programs compared");
}

fn siq(args: &[&str]) -> std::process::Output {
    common::output_within(std::process::Command::new(common::siq()).args(args)).unwrap()
}

/// Native executables built with and without the optimizer behave the same (with leak checking).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn native_executables_see_no_difference() {
    let compared = std::sync::atomic::AtomicUsize::new(0);
    in_parallel(&programs(), |path| {
        let dir = common::scratch("opt-native");
        let src = path.to_str().unwrap();
        let (a, b) = (dir.join(if cfg!(windows) { "a.exe" } else { "a" }), dir.join(if cfg!(windows) { "b.exe" } else { "b" }));
        let linux = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        let plain = siq(&["build", src, "-o", a.to_str().unwrap(), "--target", linux, "--no-opt", "--check-leaks"]);
        let fast = siq(&["build", src, "-o", b.to_str().unwrap(), "--target", linux, "--check-leaks"]);
        assert_eq!(plain.status.success(), fast.status.success(), "{src}: only one of the builds succeeds");
        if !plain.status.success() {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let (x, y) = (common::run_exe(&a, &[]), common::run_exe(&b, &[]));
        assert_eq!(x.status.code(), y.status.code(), "{src}: exit status");
        assert_eq!(x.stdout, y.stdout, "{src}: output");
        // A program whose library is missing is stopped by dyld, which names the process and the file.
        if !(x.stderr.starts_with(b"dyld[") && y.stderr.starts_with(b"dyld[")) {
            // The message, without the executable's name (the Linux loader prints it); the call
            // trace after it differs where functions were inlined.
            let first = |e: &[u8], exe: &Path| String::from_utf8_lossy(e).lines().next().map(|l| l.replace(exe.to_str().unwrap(), "EXE"));
            assert_eq!(first(&x.stderr, &a), first(&y.stderr, &b), "{src}: error output");
        }
        compared.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&dir);
    });
    let compared = compared.into_inner();
    assert!(compared >= 60, "{compared} executables compared");
}

#[test]
fn the_command_line_switches_the_passes() {
    let src = root().join("tests/opt/fold_arith.sq");
    let src = src.to_str().unwrap();
    let text = |args: &[&str]| String::from_utf8_lossy(&siq(&[&["sir", src], args].concat()).stdout).to_string();
    let plain = text(&["--no-opt"]);
    let all = text(&[]);
    assert!(plain != all && all.len() < plain.len());
    assert_eq!(text(&["--opt=all"]), all);
    assert_eq!(text(&["--opt=none"]), plain);
    assert!(text(&["--opt=fold"]) != all);
    let bad = siq(&["sir", src, "--opt=bogus"]);
    assert!(!bad.status.success() && String::from_utf8_lossy(&bad.stderr).contains("unknown optimization pass"));
}

/// The program after the passes of `passes` as `siq sir` prints it (after `comptime`, the optimizer, reference
/// counting and the state machines), with the options `extra`; `None` when it does not compile.
fn sir_with(src: &str, passes: u32, extra: &[&str]) -> Option<String> {
    let dir = common::program("t.sq", src);
    let f = flag(passes);
    let mut args = vec!["sir", "t.sq", f.as_str()];
    args.extend_from_slice(extra);
    let o = common::siq_in(&dir, &args);
    let _ = std::fs::remove_dir_all(&dir);
    match o.status {
        0 => Some(o.stdout),
        1 => None,
        s => panic!("`siq sir` ended with status {s}:\n{}{}", o.stdout, o.stderr),
    }
}

// ---------------------------------------------------------------------------------------------------
// Each pass on its own.

fn sir(src: &str, passes: u32) -> String {
    sir_with(src, passes, &[]).expect("builds")
}

/// The text of function `name` (without the others).
fn func(text: &str, name: &str) -> String {
    let head = format!("fn {name} -> ");
    text.split("\n\n").find(|f| f.starts_with(&head)).unwrap_or_else(|| panic!("no function {name} in\n{text}")).to_string()
}

fn count(text: &str, what: &str) -> usize {
    text.matches(what).count()
}

#[test]
fn folding_computes_constants_and_removes_identities() {
    let src = "fn f(x: Int) -> Int {\n    x * 1 + 0 + (2 + 3) * 4 - (x - x)\n}\npub fn main() -> Int {\n    f(1)\n}\n";
    let plain = func(&sir(src, 0), "f");
    assert!(count(&plain, " mul ") == 2 && count(&plain, " sub ") == 2);
    let folded = func(&sir(src, opt::FOLD), "f");
    assert!(folded.contains("const 20"), "{folded}");
    assert_eq!(count(&folded, " mul "), 0, "{folded}");
    assert_eq!(count(&folded, " sub "), 0, "{folded}");
    assert_eq!(count(&folded, " add "), 1, "{folded}");
    // A comparison and a narrow type.
    let src = "fn f() -> Bool {\n    let a: U8 = 200\n    let b: U8 = 55\n    a + b == 255 and 7 / 2 == 3 and -7 / 2 == -3 and -7 % 3 == -1\n}\npub fn main() -> Bool {\n    f()\n}\n";
    let folded = func(&sir(src, opt::ALL), "f");
    assert!(folded.contains("const true") && count(&folded, "branch") == 0, "{folded}");
}

#[test]
fn folding_never_removes_a_trap() {
    // 100 + 100 overflows an I8, 5 / 0 divides by zero, 1 << 70 shifts too far: all stay.
    for (src, op) in [
        ("fn f() -> I8 {\n    let a: I8 = 100\n    a + 100\n}\npub fn main() -> I8 {\n    f()\n}\n", " add "),
        ("fn f() -> Int {\n    let z = 0\n    5 / z\n}\npub fn main() -> Int {\n    f()\n}\n", " div "),
        ("fn f() -> Int {\n    let s = 70\n    1 << s\n}\npub fn main() -> Int {\n    f()\n}\n", " shl "),
        ("fn f() -> I8 {\n    let a: I8 = -128\n    -a\n}\npub fn main() -> I8 {\n    f()\n}\n", " neg "),
    ] {
        let text = func(&sir(src, opt::ALL), "f");
        assert!(text.contains(op), "{op}: {text}");
    }
    // An unused addition that can overflow is kept; an unused comparison is not.
    let src = "fn f(a: Int, b: Int) -> Int {\n    let _x = a + b\n    let _y = a < b\n    a\n}\npub fn main() -> Int {\n    f(1, 2)\n}\n";
    let text = func(&sir(src, opt::ALL), "f");
    assert!(text.contains(" add ") && !text.contains(" lt "), "{text}");
}

/// 4,000,000,000 * 4,000,000,000 is above 2^63: the interpreter took the 64-bit pattern of the product for a `U32` (found by `siq selfcheck-opt`).
#[test]
fn a_u32_product_above_two_to_the_63_traps() {
    let src = std::fs::read_to_string(root().join("tests/opt_traps/u32_product_overflow.sq")).unwrap().replace("\r\n", "\n");
    for passes in [0, opt::ALL] {
        let got = interpret(&src, passes).unwrap();
        assert!(got.1.as_deref().is_some_and(|t| t.contains("integer overflow")), "passes {passes}: {got:?}");
    }
}

#[test]
fn trivial_block_parameters_are_replaced() {
    // `m` and `s` are `var`s that the loop never changes: they are block parameters that get themselves back. (`lower`
    // itself makes none for a parameter or a `let`, SP.10.)
    let src = "fn f(n: Int, step: Int) -> Int {\n    var m = n\n    var s = step\n    var i = 0\n    var t = 0\n    while i < m {\n        t += s\n        i += 1\n    }\n    t\n}\npub fn main() -> Int {\n    f(3, 2)\n}\n";
    let header = |text: &str| text.lines().find(|l| l.starts_with("b1(")).unwrap().to_string();
    let plain = func(&sir(src, 0), "f");
    let fewer = func(&sir(src, opt::PARAMS | opt::DCE), "f");
    assert!(header(&plain).matches("v").count() > header(&fewer).matches("v").count(), "{plain}\n{fewer}");
    assert_eq!(header(&fewer).matches(": Int").count(), 2, "{fewer}");
}

#[test]
fn dead_loop_carried_parameters_are_removed() {
    let src = "fn f(n: Int) -> Int {\n    var i = 0\n    var dead = 0\n    while i < n {\n        dead = dead + 1\n        i += 1\n    }\n    i\n}\npub fn main() -> Int {\n    f(3)\n}\n";
    let plain = func(&sir(src, 0), "f");
    let text = func(&sir(src, opt::DCE), "f");
    // `dead + 1` can overflow, so it stays; the parameter feeding only itself cannot be dropped either.
    assert!(count(&text, " add ") == count(&plain, " add "), "{text}");
    let src = "fn f(n: Int) -> Int {\n    var i = 0\n    var dead = false\n    while i < n {\n        dead = not dead\n        i += 1\n    }\n    i\n}\npub fn main() -> Int {\n    f(3)\n}\n";
    let plain = func(&sir(src, 0), "f");
    let text = func(&sir(src, opt::DCE), "f");
    assert!(plain.contains("not v") && !text.contains("not v"), "{plain}\n{text}");
}

#[test]
fn unused_pure_instructions_are_removed_but_calls_are_not() {
    let src = "struct P { a: Int, b: Int }\nfn g() -> Int {\n    1\n}\nfn f(x: Int) -> Int {\n    let _p = P { a: x, b: x }\n    let _t = (x, x)\n    let _v = g()\n    x\n}\npub fn main() -> Int {\n    f(1)\n}\n";
    let plain = func(&sir(src, 0), "f");
    let text = func(&sir(src, opt::DCE), "f");
    assert!(plain.contains("struct P") && plain.contains("tuple("), "{plain}");
    assert!(!text.contains("struct P") && !text.contains("tuple(") && text.contains("call g"), "{text}");
}

#[test]
fn constant_branches_become_jumps_and_unreachable_blocks_go() {
    let src = "fn f(x: Int) -> Int {\n    if 3 > 4 {\n        x + 1\n    } else {\n        x + 2\n    }\n}\npub fn main() -> Int {\n    f(1)\n}\n";
    let plain = func(&sir(src, 0), "f");
    assert!(plain.contains("branch"), "{plain}");
    let text = func(&sir(src, opt::ALL), "f");
    assert!(!text.contains("branch") && count(&text, " add ") == 1 && !text.contains("const 1\n"), "{text}");
    // Only the branch pass: the branch is a jump, the dead block is still there.
    let text = func(&sir(src, opt::FOLD | opt::BRANCH), "f");
    assert!(!text.contains("branch") && count(&text, " add ") == 2, "{text}");
    // A switch on a constant tag.
    let src = "enum E {\n    A\n    B\n    C\n}\nfn f() -> Int {\n    match E.B {\n        A => 1\n        B => 2\n        C => 3\n    }\n}\npub fn main() -> Int {\n    f()\n}\n";
    let all = func(&sir(src, opt::ALL), "f");
    assert!(!all.contains("switch") && !all.contains("branch"), "{all}");
}

#[test]
fn blocks_are_merged_and_empty_blocks_threaded() {
    // With the branch folded to a jump, the blocks in a row are one block.
    let src = "fn f(x: Int) -> Int {
    if 3 > 4 {
        x + 1
    } else {
        x + 2
    }
}
pub fn main() -> Int {
    f(1)
}
";
    let blocks = |text: &str| text.matches("
b").count() + usize::from(text.starts_with('b'));
    let jumps = func(&sir(src, opt::FOLD | opt::BRANCH), "f");
    assert!(blocks(&jumps) >= 3, "{jumps}");
    let merged = func(&sir(src, opt::FOLD | opt::BRANCH | opt::CFG), "f");
    assert_eq!(blocks(&merged), 1, "{merged}");
    // Without the merge, a jump from a block to its only successor stays.
    let src = "fn f(a: Int) -> Int {
    var r = 0
    if a > 0 {
        r = 1
    }
    r
}
pub fn main() -> Int {
    f(1)
}
";
    let text = func(&sir(src, opt::ALL), "f");
    assert!(!text.contains("unreachable"), "{text}");
}

#[test]
fn and_or_patterns_through_block_parameters_are_threaded() {
    let src = "fn f(a: Bool, b: Bool) -> Int {\n    if a and b {\n        1\n    } else {\n        2\n    }\n}\npub fn main() -> Int {\n    f(true, false)\n}\n";
    let plain = func(&sir(src, 0), "f");
    let text = func(&sir(src, opt::ALL), "f");
    // The block that merged the two truth values (a block parameter of type Bool) is gone.
    assert!(plain.contains("(v") && plain.matches(": Bool)").count() >= 2, "{plain}");
    assert_eq!(text.matches(": Bool)").count(), 1, "{text}");
}

/// Optimizing a second time (the passes in the same order, without inlining: callees have become smaller, so a
/// second run may inline more) changes nothing: `siq sir --opt-again`.
#[test]
fn the_optimizer_converges() {
    let compared = std::sync::atomic::AtomicUsize::new(0);
    in_parallel(&programs(), |path| {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let Some(once) = sir_with(&text, opt::ALL, &[]) else { return };
        let twice = sir_with(&text, opt::ALL, &["--opt-again"]).unwrap();
        assert!(once == twice, "{}: a second run changes the program", path.display());
        compared.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    });
    let compared = compared.into_inner();
    assert!(compared >= 100, "{compared} programs");
}

// ---------------------------------------------------------------------------------------------------
// Inlining and scalar replacement.

#[test]
fn small_callees_are_inlined_but_recursive_ones_are_not() {
    // (Calls with constant arguments would be evaluated by the `pure` pass.)
    let src = "fn inc(x: Int) -> Int {\n    x + 1\n}\nfn fact(n: Int) -> Int {\n    if n <= 1 { 1 } else { n * fact(n - 1) }\n}\npub fn main() -> Int {\n    inc(inc(fact(3)))\n}\n";
    let plain = func(&sir(src, opt::ALL & !opt::INLINE & !opt::PURE), "main");
    assert!(plain.contains("call inc") && plain.contains("call fact"), "{plain}");
    let text = func(&sir(src, opt::ALL & !opt::PURE), "main");
    assert!(!text.contains("call inc") && text.contains("call fact"), "{text}");
}

#[test]
fn the_inline_attribute_inlines_bigger_functions() {
    let body = "    if v < lo {\n        lo\n    } else if v > hi {\n        hi\n    } else if v == 50 {\n        v + 1\n    } else {\n        v + 2\n    }\n}\n";
    let main = "pub fn main() -> Int {\n    clamp(-5, 0, 100) + clamp(500, 0, 100)\n}\n";
    let plain = format!("fn clamp(v: Int, lo: Int, hi: Int) -> Int {{\n{body}{main}");
    let marked = format!("@inline\nfn clamp(v: Int, lo: Int, hi: Int) -> Int {{\n{body}{main}");
    assert!(func(&sir(&plain, opt::ALL & !opt::PURE), "main").contains("call clamp"));
    let text = func(&sir(&marked, opt::ALL & !opt::PURE), "main");
    assert!(!text.contains("call clamp"), "{text}");
}

/// A function over the size limit of inlining (1,500 instructions) still has the small helpers it calls put into it (the per-pixel
/// function of `std.light` is such a function, and its calls kept every float across them on the stack); a callee that is not small
/// is still a call there.
#[test]
fn small_callees_are_inlined_into_big_functions() {
    let mut src = String::from("fn lerp(a: Float, b: Float, t: Float) -> Float {\n    a + (b - a) * t\n}\nfn clampf(v: Float, lo: Float, hi: Float) -> Float {\n    if v < lo { lo } else if v > hi { hi } else { v }\n}\n");
    // A callee of about sixty instructions.
    src += "fn heavy(x: Float) -> Float {\n    var s = x\n";
    for i in 0..12 {
        src += &format!("    if s > {i}.5 {{\n        s = s * 0.5 + {i}.25\n    }} else {{\n        s = s * 1.5 - {i}.75\n    }}\n");
    }
    src += "    s\n}\nfn pixel(x: Float, y: Float) -> Float {\n    var v = x\n";
    for i in 0..300 {
        src += &format!("    v = v * 1.0{i:03} + 0.25 * (y - v) + {i}.5\n");
        if i % 100 == 0 {
            src += "    v = lerp(v, y, 0.5)\n    v = clampf(v, 0.0, 255.0)\n    v = heavy(v)\n";
        }
    }
    src += "    v\n}\npub fn main() -> Float {\n    pixel(1.5, 2.5) + pixel(0.5, 0.25)\n}\n";
    let size = |text: &str| text.lines().count();
    let plain = func(&sir(&src, opt::ALL & !opt::INLINE & !opt::PURE), "pixel");
    assert!(size(&plain) > 1500, "the caller is {} lines, too small for the rule", size(&plain));
    assert!(plain.contains("call lerp") && plain.contains("call clampf") && plain.contains("call heavy"));
    let text = func(&sir(&src, opt::ALL & !opt::PURE), "pixel");
    assert!(!text.contains("call lerp") && !text.contains("call clampf"), "{text}");
    assert!(text.contains("call heavy"), "a big callee is not copied into a big function");
}

/// 9.324: a loop of a few passes, a constant number of them, is written out (and what it computes folds: no loop is left in `five`), a loop of
/// more than eight passes, one whose count is not a constant, one that has a way out besides its test and one round a loop with a variable count stay loops, and `nounroll` keeps all of them.
#[test]
fn a_loop_of_a_constant_few_passes_is_written_out() {
    let src = "fn five(n: Int) -> Int {\n    var s = 0\n    for i in 0..5 {\n        s += i * i + n\n    }\n    s\n}\n\
fn nine(n: Int) -> Int {\n    var s = 0\n    for i in 0..9 {\n        s += i + n\n    }\n    s\n}\n\
fn many(n: Int) -> Int {\n    var s = 0\n    for i in 0..n {\n        s += i\n    }\n    s\n}\n\
fn leaves(n: Int) -> Int {\n    var s = 0\n    for i in 0..4 {\n        if s > n {\n            break\n        }\n        s += i + n\n    }\n    s\n}\n\
fn tri(n: Int) -> Int {\n    var s = 0\n    for i in 0..4 {\n        for j in (i + 1)..4 {\n            s += i * j + n\n        }\n    }\n    s\n}\n\
fn rounds(xs: List[Int]) -> Int {\n    var s = 0\n    for p in 0..6 {\n        for i in 0..xs.len() {\n            s += xs[i] ^ p\n        }\n    }\n    s\n}\n\
pub fn main() -> Int {\n    var k = 1\n    k += 1\n    five(k) + nine(k) + many(k) + leaves(k) + tri(k) + rounds([k, 2, 3])\n}\n";
    let on = sir(src, opt::ALL & !opt::INLINE & !opt::PURE);
    let off = sir_with(src, opt::ALL & !opt::INLINE & !opt::PURE, &["--opt=fold,params,branch,cfg,dce,sroa,loop,memo,nounroll"]).expect("builds");
    let loops = |text: &str, name: &str| count(&func(text, name), " lt ");
    assert_eq!(loops(&on, "five"), 0, "{}", func(&on, "five"));
    assert_eq!(loops(&on, "tri"), 0, "{}", func(&on, "tri"));
    for name in ["nine", "many", "leaves"] {
        assert!(loops(&on, name) >= 1, "{name} is a loop: {}", func(&on, name));
    }
    // six passes round a loop that runs as many times as the list is long: copying it six times would only be more code
    assert!(loops(&on, "rounds") >= 2, "rounds keeps both loops: {}", func(&on, "rounds"));
    for name in ["five", "nine", "many", "leaves", "tri", "rounds"] {
        assert!(loops(&off, name) >= 1, "{name} with nounroll is a loop: {}", func(&off, name));
    }
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
}

/// A function of straight-line float arithmetic is inlined up to 40 instructions anywhere (`art.byte` has 25, `vec.smoothstep` 27: over
/// the 12 of any other callee outside a loop); the same shape in integers, a float function with a loop and a float function of 60
/// instructions stay calls.
#[test]
fn float_arithmetic_leaves_are_inlined_up_to_forty_instructions() {
    let body = |n: usize, lit: &str| {
        let mut s = String::from("    var v = x\n");
        for i in 0..n {
            s += &format!("    v = v * {}{lit} + y\n", i + 2);
        }
        s + "    v\n"
    };
    let mut src = format!("fn fsmall(x: Float, y: Float) -> Float {{\n{}}}\n", body(7, ".5"));
    src += &format!("fn isame(x: Int, y: Int) -> Int {{\n{}}}\n", body(7, ""));
    src += &format!("fn fbig(x: Float, y: Float) -> Float {{\n{}}}\n", body(20, ".5"));
    src += "fn floop(x: Float, y: Float) -> Float {\n    var v = x\n    while v < 1000.0 {\n        v = v * 1.5 + y\n    }\n    v\n}\n";
    src += "pub fn main() -> Float {\n    var k = 1\n    k += 1\n    let f = k.to[Float]()\n    var a = fsmall(f, 2.5) + fsmall(f, 3.5)\n    a += isame(k, 2).to[Float]() + isame(k, 3).to[Float]()\n    a += fbig(f, 2.5) + fbig(f, 3.5)\n    a + floop(f, 1.5) + floop(f, 2.5)\n}\n";
    let plain = func(&sir(&src, opt::ALL & !opt::INLINE & !opt::PURE), "main");
    assert!(plain.contains("call fsmall"), "{plain}");
    let text = func(&sir(&src, opt::ALL & !opt::PURE), "main");
    assert!(!text.contains("call fsmall"), "a float leaf of 25 instructions is a call: {text}");
    assert!(text.contains("call isame"), "an integer function of that size is inlined");
    assert!(text.contains("call fbig"), "a float function of 60 instructions is inlined");
    assert!(text.contains("call floop"), "a float function with a loop is inlined");
    assert_eq!(interpret(&src, opt::ALL), interpret(&src, 0));
}

#[test]
fn a_trap_in_an_inlined_callee_is_the_same_trap() {
    let src = "fn half(x: Int) -> Int {\n    10 / x\n}\nfn twice(x: Int) -> Int {\n    half(x) + half(x + 1)\n}\npub fn main() -> Int {\n    var k = 0\n    k -= 1\n    twice(k)\n}\n";
    for passes in [0, opt::ALL & !opt::INLINE, opt::ALL] {
        let (_, trap) = interpret(src, passes).expect("runs");
        assert_eq!(trap.as_deref(), Some("division by zero"), "passes {passes}");
    }
}

#[test]
fn a_struct_that_goes_around_a_loop_is_not_allocated() {
    let src = "struct P {\n    x: Int\n    y: Int\n}\nfn step(p: P) -> P {\n    P { x: p.x + p.y, y: p.y + 1 }\n}\npub fn main() -> Int {\n    var p = P { x: 0, y: 1 }\n    for _i in 0..1000 {\n        p = step(p)\n    }\n    p.x\n}\n";
    let without = func(&sir(src, opt::ALL & !opt::SROA), "main");
    assert!(without.contains("struct P"), "{without}");
    let text = func(&sir(src, opt::ALL), "main");
    assert!(!text.contains("struct P") && !text.contains("field"), "{text}");
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
}

#[test]
fn an_option_that_is_built_and_matched_is_not_allocated() {
    let src = "fn find(xs: List[Int], k: Int) -> Opt[Int] {\n    if k >= 0 and k < xs.len() { some(xs[k]) } else { none }\n}\npub fn main() -> Int {\n    let xs = [4, 5, 6]\n    match find(xs, 1) {\n        some(v) => v\n        none => 0\n    }\n}\n";
    let without = func(&sir(src, opt::ALL & !opt::SROA), "main");
    assert!(without.contains("variant Opt"), "{without}");
    let text = func(&sir(src, opt::ALL), "main");
    assert!(!text.contains("variant"), "{text}");
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
}

/// 9.723: the aggregates that stay in one function (a `Res` made, `?`-ed and matched in a loop; a user enum chosen by a branch and matched)
/// are not allocated: the audit of the std.ui editor found none left in the optimized program, and these keep it so. The mutant is the build
/// without `sroa`, which has to show the constructors.
#[test]
fn a_result_and_an_enum_that_stay_in_one_function_are_not_allocated() {
    let res = "fn parse(n: Int) -> Res[Int, Str] {\n    if n > 5 { err(\"big\") } else { ok(n + 1) }\n}\nfn twice(n: Int) -> Res[Int, Str] {\n    let a = parse(n)?\n    let b = parse(a)?\n    ok(a + b)\n}\npub fn main() -> Int {\n    var total = 0\n    for i in 0..4 {\n        match twice(i) {\n            ok(v) => total += v\n            err(_) => total += 100\n        }\n    }\n    total\n}\n";
    let en = "enum Shape {\n    Dot(Int)\n    Pair(Int, Int)\n    Empty\n}\nfn area(s: Shape) -> Int {\n    match s {\n        Shape.Dot(a) => a\n        Shape.Pair(a, b) => a * b\n        Shape.Empty => 0\n    }\n}\npub fn main() -> Int {\n    var total = 0\n    for i in 0..9 {\n        let s = if i % 3 == 0 { Shape.Dot(i) } else if i % 3 == 1 { Shape.Pair(i, 2) } else { Shape.Empty }\n        total += area(s)\n    }\n    total\n}\n";
    for src in [res, en] {
        let without = func(&sir(src, opt::ALL & !opt::SROA), "main");
        assert!(without.contains("variant"), "{without}");
        let text = func(&sir(src, opt::ALL), "main");
        assert!(!text.contains("variant") && !text.contains("tuple("), "{text}");
        assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
    }
}

#[test]
fn a_call_inside_an_in_place_update_keeps_it_in_place() {
    // `s.items.push(pick(x))` must keep updating `items` in place: the receiver is taken after the arguments, so the
    // callee (inlined or not) is done before `items` is taken and its branches never stand between the take and the put
    // (they would make the field look shared and copy the list on every call).
    let src = "struct S {\n    items: List[Int]\n}\nfn pick(x: Int) -> Int {\n    if x > 2 { x } else { 0 - x }\n}\nfn add(mut s: S, x: Int) {\n    s.items.push(pick(x))\n}\npub fn main() -> Int {\n    var s = S { items: [] }\n    add(mut s, 5)\n    s.items.len()\n}\n";
    let text = func(&sir(src, opt::ALL), "add");
    assert!(text.contains("take_field") && text.contains("put_field") && !text.contains(" = field v0.0"), "{text}");
    let (taken, last_branch) = (text.find("take_field"), text.rfind("branch"));
    assert!(last_branch.is_none() || taken > last_branch, "{text}");
}

// ---------------------------------------------------------------------------------------------------
// Loops.

/// The lines of the block of `text` that starts with `head` (`b2(`), up to the next block.
fn block_text(text: &str, head: &str) -> String {
    let mut out = vec![];
    let mut inside = false;
    for l in text.lines() {
        if l.starts_with(head) {
            inside = true;
        } else if inside && (l.starts_with('b') || l == "}") {
            break;
        }
        if inside {
            out.push(l);
        }
    }
    out.join("\n")
}

#[test]
fn work_that_does_not_change_in_a_loop_moves_in_front_of_it() {
    let src = "fn f(xs: List[Int], a: Int, b: Int) -> Int {\n    var t = 0\n    for i in 0..xs.len() {\n        t += xs[i] + (a & b) + (a ^ 5) % 7\n    }\n    t\n}\npub fn main() -> Int {\n    f([1, 2, 3], 12, 10)\n}\n";
    let without = func(&sir(src, opt::ALL & !opt::LOOP), "f");
    let body = block_text(&without, "b2(");
    assert!(body.contains(" and ") && body.contains(" xor ") && body.contains(" rem "), "{without}");
    let with = func(&sir(src, opt::ALL), "f");
    let (entry, body) = (block_text(&with, "b0("), block_text(&with, "b2("));
    assert!(entry.contains(" and ") && entry.contains(" xor ") && entry.contains(" rem "), "{with}");
    assert!(!body.contains(" and ") && !body.contains(" xor ") && !body.contains(" rem "), "{with}");
    // The constants it needs are copied; the others stay for the loop.
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
    // Field and length loads of values that stay the same.
    let src = "struct C {\n    scale: Int\n    names: List[Str]\n}\nfn f(c: C, n: Int) -> Int {\n    var t = 0\n    for i in 0..n {\n        t += c.names.len() + c.scale * i\n    }\n    t\n}\npub fn main() -> Int {\n    f(C { scale: 2, names: [\"a\"] }, 4)\n}\n";
    let with = func(&sir(src, opt::ALL), "f");
    let (entry, body) = (block_text(&with, "b0("), block_text(&with, "b2("));
    assert!(entry.contains("List.len") && entry.contains("field v0.0"), "{with}");
    assert!(!body.contains("List.len") && !body.contains("field") && body.contains(" mul "), "{with}");
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
}

#[test]
fn work_that_can_trap_stays_in_the_loop() {
    // `a / b` and `a * b` do not change, but a loop that runs zero times must not trap.
    let src = "fn f(n: Int, a: Int, b: Int) -> Int {\n    var t = 0\n    for _i in 0..n {\n        t += a / b + a * b\n    }\n    t\n}\npub fn main() -> Int {\n    f(0, 1, 0)\n}\n";
    let with = func(&sir(src, opt::ALL), "f");
    let body = block_text(&with, "b2(");
    assert!(body.contains(" div ") && body.contains(" mul "), "{with}");
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
    assert_eq!(interpret(src, opt::ALL).unwrap().1, None);
    // With iterations, the division traps as before.
    let src = src.replace("f(0, 1, 0)", "f(2, 1, 0)");
    assert_eq!(interpret(&src, opt::ALL).unwrap().1.as_deref(), Some("division by zero"));
}

#[test]
fn bounds_checks_go_where_the_index_is_proven() {
    let make = |loop_: &str| format!("fn f(xs: List[Int], ys: List[Int], n: Int) -> Int {{\n    var t = 0\n{loop_}    t\n}}\npub fn main() -> Int {{\n    f([1, 2, 3], [4], 3)\n}}\n");
    let text = |loop_: &str| func(&sir(&make(loop_), opt::ALL), "f");
    // A counter below the length of the list it indexes.
    let t = text("    for i in 0..xs.len() {\n        t += xs[i] * 2\n    }\n");
    assert!(t.contains("index_unchecked") && !t.contains("builtin index("), "{t}");
    // A plain sum of the list becomes `List.sum_from` (V.3).
    let t = text("    for i in 0..xs.len() {\n        t += xs[i]\n    }\n");
    assert!(t.contains("List.sum_from(") && !t.contains("index"), "{t}");
    // A strided plain sum becomes `List.sum_step` (V.3a); a strided non-sum keeps `index_unchecked`.
    let t = text("    var i = 1\n    while i < xs.len() {\n        t += xs[i]\n        i += 2\n    }\n");
    assert!(t.contains("List.sum_step(") && !t.contains("index"), "{t}");
    let t = text("    var i = 1\n    while i < xs.len() {\n        t += xs[i] * 2\n        i += 2\n    }\n");
    assert!(t.contains("index_unchecked") && !t.contains("builtin index("), "{t}");
    let t = text("    for x in xs {\n        t += x * 2\n    }\n");
    assert!(t.contains("index_unchecked"), "{t}");
    let t = text("    for x in xs {\n        t += x\n    }\n");
    assert!(t.contains("List.sum_from("), "{t}");
    // Not proven: another bound, another list, a bound one past the length, a counter that starts below
    // zero, a list that is replaced in the loop.
    for l in [
        "    for i in 0..n {\n        t += xs[i]\n    }\n",
        "    for i in 0..xs.len() {\n        t += ys[i]\n    }\n",
        "    for i in 0..xs.len() + 1 {\n        t += xs[i]\n    }\n",
        "    for i in -1..xs.len() {\n        t += xs[i + 1]\n    }\n",
        "    var zs = xs\n    for i in 0..xs.len() {\n        t += zs[i]\n        zs = ys\n    }\n",
    ] {
        let t = text(l);
        // The checking loop is still there (a bound that is not the length is tested before the loop, P.13c: the copy has no check).
        assert!(t.contains("builtin index("), "{l}\n{t}");
    }
    // The index in the loop at hand only: after the loop the check stays.
    let t = text("    for i in 0..xs.len() {\n        t += xs[i] * 2\n    }\n    t += xs[n]\n");
    assert!(t.contains("index_unchecked") && t.contains("builtin index("), "{t}");
}

#[test]
fn an_unproven_index_still_traps_in_a_loop() {
    let src = "fn f(xs: List[Int]) -> Int {\n    var t = 0\n    for i in 0..xs.len() + 1 {\n        t += xs[i]\n    }\n    t\n}\npub fn main() -> Int {\n    f([1, 2, 3])\n}\n";
    for passes in [0, opt::ALL] {
        let trap = interpret(src, passes).unwrap().1.unwrap();
        assert!(trap.contains("out of bounds"), "passes {passes}: {trap}");
    }
    assert_eq!(interpret(src, 0), interpret(src, opt::ALL));
}

#[test]
fn calls_with_constant_arguments_are_evaluated_when_the_program_is_compiled() {
    let src = std::fs::read_to_string(root().join("tests/opt/pure_calls.sq")).unwrap().replace("\r\n", "\n");
    let plain = func(&sir(&src, opt::ALL & !opt::PURE), "main");
    let folded = func(&sir(&src, opt::ALL), "main");
    // The small callees (`sq`, `even`, `initial`, `tiny`) are inlined and folded as before; `fib(15)` is recursive and
    // `spin(1000)` has a loop, so only the evaluation at compile time reaches them. `spin(300000)` runs out of steps.
    for what in ["const 610", "const 499500"] {
        assert!(folded.contains(what) && !plain.contains(what), "{what}\n{folded}");
    }
    assert!(folded.contains("call spin") && !folded.contains("call fib"), "{folded}");
    assert!(plain.contains("call fib"), "{plain}");
    assert_eq!(interpret(&src, opt::ALL), interpret(&src, 0));
    // A trap, or a call that is not evaluated at all, stays where it was.
    let trap = std::fs::read_to_string(root().join("tests/opt_traps/trap_in_pure_call.sq")).unwrap().replace("\r\n", "\n");
    let t = func(&sir(&trap, opt::ALL), "main");
    assert!(t.contains("div") && t.contains("const 0"), "{t}");
    let got = interpret(&trap, opt::ALL).unwrap();
    assert_eq!(got, interpret(&trap, 0).unwrap());
    assert!(got.0.starts_with("50") && got.1.as_deref() == Some("division by zero"), "{got:?}");
}

#[test]
fn pure_recursive_functions_get_a_cache() {
    let src = std::fs::read_to_string(root().join("tests/opt/memo.sq")).unwrap().replace("\r\n", "\n");
    let text = sir(&src, opt::ALL);
    for f in ["fib", "binom", "ack", "paths", "collatz", "big"] {
        let t = func(&text, f);
        assert!(t.contains("builtin memo.table.") && t.contains("builtin memo.store"), "{f} has no cache\n{t}");
    }
    // Not: one call, four parameters, an effect, a text parameter, no call of itself.
    for f in ["tri", "four", "noisy", "weight", "even", "odd"] {
        assert!(!func(&text, f).contains("memo."), "{f} was cached");
    }
    assert!(!sir(&src, opt::ALL & !opt::MEMO).contains("memo."));
    assert_eq!(interpret(&src, opt::ALL), interpret(&src, 0));
    assert_eq!(interpret(&src, opt::MEMO), interpret(&src, 0));
}

/// `fib(80)` takes a few hundred years without the cache and no time with it, natively.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn a_cached_function_is_fast_natively_and_traps_every_time() {
    let dir = common::scratch("memo");
    let exe = dir.join(if cfg!(windows) { "m.exe" } else { "m" });
    let src = dir.join("m.sq");
    std::fs::write(&src, "use std.io\nfn fib(n: Int) -> Int {\n    if n < 2 {\n        n\n    } else {\n        fib(n - 1) + fib(n - 2)\n    }\n}\nfn boom(n: Int) -> Int {\n    if n <= 0 {\n        1 / n\n    } else {\n        boom(n - 1) + boom(n - 2)\n    }\n}\nfn grow(n: Int) -> Int {\n    if n < 2 {\n        n\n    } else {\n        grow(n - 1) * 2 + grow(n - 2)\n    }\n}\npub fn main() !io {\n    var n = 80\n    io.print(\"{fib(n)}\")\n    io.print(\"{fib(n + 5)}\")\n    io.print(\"{grow(70)}\")\n}\n").unwrap();
    let target = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let build = siq(&["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap(), "--target", target, "--check-leaks"]);
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let start = std::time::Instant::now();
    let out = common::run_exe(&exe, &[]);
    // Without the cache the program does not end in this life: the limit only tells the two apart, a loaded machine is no reason to fail.
    assert!(start.elapsed().as_secs() < 90, "took {:?}", start.elapsed());
    // fib(80) is 23416728348467685; fib(85) is 259695496911122585; the third overflows and traps, as without the cache.
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert!(stdout.starts_with("23416728348467685\n259695496911122585\n"), "{stdout}");
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("overflow"), "{}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// P.13c: the test before the loop costs about as much as the checks of two iterations, so a loop that would lose one check an iteration (the
/// swap loop of `fannkuch_redux`: `perm[i]` and `perm[k - i]`, three or four iterations) is not versioned, and one that loses two is.
#[test]
fn a_loop_that_loses_one_check_is_not_versioned() {
    let src = "fn swaps(mut perm: List[Int], k: Int, half: Int) {
    for i in 0..half {
        let t = perm[i]
        perm[i] = perm[k - i]
        perm[k - i] = t
    }
}
fn window(xs: List[Int], off: Int, w: Int) -> Int {
    var t = 0
    for j in 0..w {
        t += xs[off + j]
    }
    t
}
fn main() {
    var p = [1, 2, 3, 4, 5, 6]
    swaps(mut p, 5, 3)
    print(\"{p} {window(p, 1, 4)}\")
}
";
    let text = sir(src, opt::ALL);
    assert!(!func(&text, "swaps").contains("index_unchecked"), "{}", func(&text, "swaps"));
    assert!(func(&text, "window").contains("index_unchecked"), "{}", func(&text, "window"));
    assert_eq!(interpret(src, opt::ALL), interpret(src, 0));
}

/// 9.437: counted loops with a step above one, constants added to the index and two-element vector loads are versioned too. The loop of the packed
/// tile (`base + p + 3`, `p`, `p + 2` of two lists, step 4) has one guard and a copy that reads at displacements (`index_unchecked.K`,
/// `F64x2.load_unchecked.K`) with no `index` or `F64x2.load` left in it and no checked sum; the original loop is still there and is the one that
/// traps. A loop that writes the list it reads is left as it was, and so is a read in the header. Every program of `tests/opt_traps/loop_version_*.sq`
/// ends with the same output and message with the passes and without.
#[test]
fn strided_loops_with_offsets_and_vector_loads_are_versioned_and_the_original_traps() {
    let src = std::fs::read_to_string(root().join("tests/opt/loop_version_k.sq")).unwrap().replace("
", "
");
    let text = sir(&src, opt::ALL);
    let t = func(&text, "tile");
    assert_eq!(count(&t, "builtin F64x2.load_unchecked.0("), 1, "{t}");
    assert_eq!(count(&t, "builtin F64x2.load_unchecked.2("), 1, "{t}");
    assert_eq!(count(&t, "builtin index_unchecked("), 1, "{t}");
    for k in 1..4 {
        assert_eq!(count(&t, &format!("builtin index_unchecked.{k}(")), 1, "{t}");
    }
    // The original loop is kept for the guard that fails: its reads still have their tests.
    assert_eq!(count(&t, "builtin F64x2.load("), 2, "{t}");
    assert_eq!(count(&t, "builtin index(v0, "), 4, "{t}");
    assert!(t.contains("Int.wrap_sub") && t.contains("builtin List.len"), "no guard
{t}");
    // The guard has its division (`last`): step 4.
    assert!(t.contains("Int.wrap_mul") && t.contains(" div "), "no last value of the counter
{t}");
    for f in ["stride3", "sum_pairs", "two"] {
        let t = func(&text, f);
        assert!(t.contains("index_unchecked.") || t.contains("load_unchecked."), "{f} has no copy
{t}");
    }
    // The list that the loop writes: its loads keep their tests (the length is not known to be the one that entered).
    let st = func(&text, "store_loop");
    assert!(!st.contains("load_unchecked"), "{st}");
    // The copy has no sum of its own for the reads at an offset (the displacement does it) and its counter does not test for overflow: the
    // only `Int.wrap_add` of the loop are `base + p` and `p + 4`.
    assert_eq!(count(&t, "Int.wrap_add"), 3, "{t}");
    let plain = sir(&src, opt::ALL & !opt::LOOP);
    assert!(!plain.contains("unchecked.") && !plain.contains("load_unchecked") && !plain.contains("Int.wrap_sub"), "versioned without the loop pass");
    assert_eq!(interpret(&src, opt::ALL), interpret(&src, 0));
    assert_eq!(interpret(&src, opt::ALL & !opt::LOOP), interpret(&src, 0));
    let wanted = [
        ("loop_version_vec_straddle", "index 10 out of bounds for length 10"),
        ("loop_version_k_last_step", "index 13 out of bounds for length 13"),
        ("loop_version_k_negative_base", "index -1 out of bounds for length 10"),
        ("loop_version_k_overflow", "integer overflow"),
        ("loop_version_header_read", "index 6 out of bounds for length 6"),
    ];
    for (name, message) in wanted {
        let p = std::fs::read_to_string(root().join(format!("tests/opt_traps/{name}.sq"))).unwrap().replace("
", "
");
        let with = interpret(&p, opt::ALL).unwrap_or_else(|| panic!("{name} does not compile"));
        assert_eq!(with, interpret(&p, 0).unwrap(), "{name}: the passes change what happens");
        assert!(with.1.as_deref().is_some_and(|m| m.contains(message)), "{name}: {with:?}");
    }
    // Natively (the register checker on) the same lines, to the bit.
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let want = interpret(&src, 0).unwrap().0;
        let exe = common::build_exe("loop-version-k", &src, &["--verify-regs"]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("
", "
"), want);
    }
}

/// P.13c: a counted loop over `xs[row + j]` is versioned: a test before the loop (`n >= 0`, `n <= len`, `row >= 0`, `row <= len - n`
/// with the wrapping `Int.wrap_sub`), a copy without the tests (`index_unchecked`, `Int.wrap_add`) and the original loop, which is the
/// one that traps. Without the loop pass nothing of it exists; a loop with an early exit is left alone; every program of
/// `tests/opt_traps/loop_version_*.sq` ends with the same output and message with the passes and without.
#[test]
fn counted_loops_over_a_window_are_versioned_and_the_original_traps() {
    let src = std::fs::read_to_string(root().join("tests/opt/loop_version.sq")).unwrap().replace("\r\n", "\n");
    let text = sir(&src, opt::ALL);
    for f in ["matmul", "window", "window_rev", "scale", "copy_from", "after", "stride", "windows"] {
        let t = func(&text, f);
        assert!(t.contains("builtin index_unchecked"), "{f} has no copy\n{t}");
        assert!(t.contains("Int.wrap_sub") && t.contains("builtin List.len"), "{f} has no test before the loop\n{t}");
    }
    assert!(func(&text, "matmul").contains("Int.wrap_add"), "{}", func(&text, "matmul"));
    // The loop that can leave early is not versioned.
    assert!(!func(&text, "first_over").contains("index_unchecked"), "{}", func(&text, "first_over"));
    let plain = sir(&src, opt::ALL & !opt::LOOP);
    assert!(!plain.contains("index_unchecked") && !plain.contains("Int.wrap_sub"), "versioned without the loop pass");
    assert_eq!(interpret(&src, opt::ALL), interpret(&src, 0));
    assert_eq!(interpret(&src, opt::ALL & !opt::LOOP), interpret(&src, 0));
    let wanted = [
        ("loop_version_row_negative", "index -1 out of bounds for length 10"),
        ("loop_version_one_past", "index 10 out of bounds for length 10"),
        ("loop_version_count_past", "index 4 out of bounds for length 4"),
        ("loop_version_written", "index 6 out of bounds for length 6"),
        ("loop_version_overflow", "index 9223372036854775806 out of bounds for length 4"),
        ("loop_version_shared", "index 3 out of bounds for length 3"),
    ];
    for (name, message) in wanted {
        let p = std::fs::read_to_string(root().join(format!("tests/opt_traps/{name}.sq"))).unwrap().replace("\r\n", "\n");
        let with = interpret(&p, opt::ALL).unwrap_or_else(|| panic!("{name} does not compile"));
        assert_eq!(with, interpret(&p, 0).unwrap(), "{name}: the passes change what happens");
        assert!(with.1.as_deref().is_some_and(|m| m.contains(message)), "{name}: {with:?}");
    }
}

/// 9.664: a branch on a value made outside an inner loop is decided once before it: the loop of `count_if` has two copies and no branch on `big` in either, and
/// the results are the same with and without the pass. A loop with a test of bounds is left to the versioning (the exit block of both copies would be shared).
#[test]
fn a_branch_on_a_value_made_outside_the_loop_is_decided_before_it() {
    let src = std::fs::read_to_string(root().join("tests/opt/unswitch.sq")).unwrap();
    let text = sir(&src, opt::ALL);
    let f = func(&text, "count_if");
    // The only branch on the parameter `big` (v1) is the one before the loops.
    assert_eq!(count(&f, "branch v1,"), 1, "{f}");
    assert_eq!(count(&f, "= lt "), 2, "{f}");
    assert_eq!(interpret(&src, opt::ALL), interpret(&src, 0));
    let without = sir(&src, opt::ALL & !opt::LOOP);
    assert!(count(&func(&without, "count_if"), "branch v1,") >= 1);
}
