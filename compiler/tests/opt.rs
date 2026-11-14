//! The SIR optimizer (`opt.rs`): it must not change what programs do, and each pass must do its job.

use std::path::{Path, PathBuf};

use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::opt;
use siqod::source::SourceFile;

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
    files.retain(|p| !p.ends_with("errors.sq") && !p.ends_with("concurrency.sq") && !p.ends_with("http_server.sq"));
    files
}

/// What the interpreter does with the program: its output, and the trap message if it ends with one.
fn interpret(text: &str, passes: u32) -> Option<(String, Option<String>)> {
    let text = text.to_string();
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", text);
        let mut diags = vec![];
        let (prog, cx) = driver::build(&file, &mut diags, Options { opt: passes, ..Options::default() })?;
        assert!(prog.verify().is_empty(), "{:?}", prog.verify());
        let main = prog.main?;
        let mut it = Interp::new(&prog, &cx);
        let r = it.call(main, vec![]);
        let out = it.out.borrow().clone();
        Some((out, r.err().map(|t| t.msg)))
    })
}

const SINGLE: [(&str, u32); 10] = [("fold", opt::FOLD), ("params", opt::PARAMS), ("branch", opt::BRANCH), ("cfg", opt::CFG), ("dce", opt::DCE), ("sroa", opt::SROA), ("inline", opt::INLINE), ("loop", opt::LOOP), ("pure", opt::PURE), ("memo", opt::MEMO)];

#[test]
fn the_interpreter_sees_no_difference() {
    let mut compared = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let Some(want) = interpret(&text, 0) else { continue };
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(interpret(&text, opt::ALL).as_ref(), Some(&want), "{name}: all passes");
        for (pass, mask) in SINGLE {
            assert_eq!(interpret(&text, mask).as_ref(), Some(&want), "{name}: only {pass}");
        }
        compared += 1;
    }
    assert!(compared >= 100, "{compared} programs compared");
}

fn siq(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_siq")).args(args).output().unwrap()
}

/// Native executables built with and without the optimizer behave the same (with leak checking).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn native_executables_see_no_difference() {
    let dir = std::env::temp_dir().join(format!("siqod-opt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut compared = 0;
    for path in programs() {
        let src = path.to_str().unwrap();
        let (a, b) = (dir.join(if cfg!(windows) { "a.exe" } else { "a" }), dir.join(if cfg!(windows) { "b.exe" } else { "b" }));
        let linux = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        let plain = siq(&["build", src, "-o", a.to_str().unwrap(), "--target", linux, "--no-opt", "--check-leaks"]);
        let fast = siq(&["build", src, "-o", b.to_str().unwrap(), "--target", linux, "--check-leaks"]);
        assert_eq!(plain.status.success(), fast.status.success(), "{src}: only one of the builds succeeds");
        if !plain.status.success() {
            continue;
        }
        let run = |exe: &Path| std::process::Command::new(exe).output().unwrap();
        let (x, y) = (run(&a), run(&b));
        assert_eq!(x.status.code(), y.status.code(), "{src}: exit status");
        assert_eq!(x.stdout, y.stdout, "{src}: output");
        // A program whose library is missing is stopped by dyld, which names the process and the file.
        if !(x.stderr.starts_with(b"dyld[") && y.stderr.starts_with(b"dyld[")) {
            // The message, without the executable's name (the Linux loader prints it); the call
            // trace after it differs where functions were inlined.
            let first = |e: &[u8], exe: &Path| String::from_utf8_lossy(e).lines().next().map(|l| l.replace(exe.to_str().unwrap(), "EXE"));
            assert_eq!(first(&x.stderr, &a), first(&y.stderr, &b), "{src}: error output");
        }
        compared += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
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

// ---------------------------------------------------------------------------------------------------
// Each pass on its own.

fn sir(src: &str, passes: u32) -> String {
    driver::built_text_opt(src, passes).expect("checks").expect("builds")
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

#[test]
fn trivial_block_parameters_are_replaced() {
    // `step` and `n` never change in the loop: they are block parameters that get themselves back.
    let src = "fn f(n: Int, step: Int) -> Int {\n    var i = 0\n    var t = 0\n    while i < n {\n        t += step\n        i += 1\n    }\n    t\n}\npub fn main() -> Int {\n    f(3, 2)\n}\n";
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

#[test]
fn the_optimizer_converges_and_the_result_verifies() {
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let Some(Ok(once)) = driver::built_text_opt(&text, opt::ALL) else { continue };
        // Optimizing a second time (with the passes in the same order) changes nothing but numbering.
        let file = SourceFile::new("t.sq", text.as_str());
        let mut diags = vec![];
        let (mut prog, cx) = driver::lowered(&file, &mut diags, Options::default()).unwrap();
        siqod::comptime::evaluate(&mut prog, &cx, 100_000_000, &mut diags);
        opt::run(&mut prog, &cx, opt::ALL);
        let first = prog.print(&cx);
        assert!(prog.verify().is_empty(), "{}: {:?}", path.display(), prog.verify());
        // (A second run with inlining may inline more: callees have become smaller.)
        opt::run(&mut prog, &cx, opt::ALL & !opt::INLINE);
        assert_eq!(first, prog.print(&cx), "{}: a second run changes the program", path.display());
        let _ = once;
    }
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

#[test]
fn a_call_inside_an_in_place_update_is_not_inlined() {
    // `s.items.push(pick(x))` must keep updating `items` in place: a copy of the callee's branches in the
    // middle would make the field look shared and copy the list on every call.
    let src = "struct S {\n    items: List[Int]\n}\nfn pick(x: Int) -> Int {\n    if x > 2 { x } else { 0 - x }\n}\nfn add(mut s: S, x: Int) {\n    s.items.push(pick(x))\n}\npub fn main() -> Int {\n    var s = S { items: [] }\n    add(mut s, 5)\n    s.items.len()\n}\n";
    let text = func(&sir(src, opt::ALL), "add");
    assert!(text.contains("call pick") && text.contains("take_field") && text.contains("put_field"), "{text}");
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
    let t = text("    var i = 1\n    while i < xs.len() {\n        t += xs[i]\n        i += 2\n    }\n");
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
        assert!(!t.contains("index_unchecked"), "{l}\n{t}");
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
    let dir = std::env::temp_dir().join(format!("siqod-memo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(if cfg!(windows) { "m.exe" } else { "m" });
    let src = dir.join("m.sq");
    std::fs::write(&src, "use std.io\nfn fib(n: Int) -> Int {\n    if n < 2 {\n        n\n    } else {\n        fib(n - 1) + fib(n - 2)\n    }\n}\nfn boom(n: Int) -> Int {\n    if n <= 0 {\n        1 / n\n    } else {\n        boom(n - 1) + boom(n - 2)\n    }\n}\nfn grow(n: Int) -> Int {\n    if n < 2 {\n        n\n    } else {\n        grow(n - 1) * 2 + grow(n - 2)\n    }\n}\npub fn main() !io {\n    var n = 80\n    io.print(\"{fib(n)}\")\n    io.print(\"{fib(n + 5)}\")\n    io.print(\"{grow(70)}\")\n}\n").unwrap();
    let target = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    let build = siq(&["build", src.to_str().unwrap(), "-o", exe.to_str().unwrap(), "--target", target, "--check-leaks"]);
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let start = std::time::Instant::now();
    let out = spawn_output(&mut std::process::Command::new(&exe));
    assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
    // fib(80) is 23416728348467685; fib(85) is 259695496911122585; the third overflows and traps, as without the cache.
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert!(stdout.starts_with("23416728348467685\n259695496911122585\n"), "{stdout}");
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("overflow"), "{}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs a freshly written executable. On Linux another test forking at the moment the file
/// was written can hold it open for writing, so the start retries on "Text file busy".
#[allow(dead_code)]
fn spawn_output(cmd: &mut std::process::Command) -> std::process::Output {
    let mut tries = 0;
    loop {
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            r => break r.unwrap(),
        }
    }
}
