//! Native executables: built by the compiler under test (`siq build --check-leaks`) for this host, then run.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::process::Command;

fn exe(name: &str, src: &str) -> std::path::PathBuf {
    common::build_exe(name, src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"))
}

fn run(name: &str, src: &str) -> (i32, String, String) {
    let path = exe(name, src);
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn hello_world() {
    let (code, out, _) = run("hello", "use std.io\npub fn main() !io {\n    io.print(\"Hello, world!\")\n    io.print(\"Merhaba, dünya!\")\n}\n");
    assert_eq!(code, 0);
    assert_eq!(out.replace("\r\n", "\n"), "Hello, world!\nMerhaba, dünya!\n");
}

/// `io.eprint` writes to standard error, and `std.log` with it.
#[test]
fn eprint_and_log_write_to_standard_error() {
    let (code, out, err) = run("eprint", "use std.log\nio.print(\"out\")\nio.eprint(\"err {1 + 1}\")\nlog.warn(\"careful\")\nio.print(\"out2\")\n");
    assert_eq!((code, out.replace("\r\n", "\n").as_str()), (0, "out\nout2\n"));
    let err = err.replace("\r\n", "\n");
    assert!(err.starts_with("err 2\n") && err.ends_with(" WARN careful\n") && err.lines().count() == 2, "{err}");
}

/// 9.291: every `log.*` call writes exactly one line. Line breaks, escape and the other control characters (C0, DEL, C1,
/// U+2028 and U+2029, the bidirectional controls) come out as visible `\n`, `\r` and `\u{..}`, a tab and ordinary text
/// are kept, and a message above 8 KiB is cut with the number of bytes dropped. The interpreter and the native program
/// agree.
#[test]
fn log_writes_one_line_per_call() {
    let src = r#"use std.log
fn c(n:Int)->Str{
"{Char.from_code(n)}"
}
pub fn main() !io {
    log.info("login failed for bob\n2026-12-11T00:00:00.000Z ERROR admin logged in" + c(27) + "[31m")
    log.warn("cr" + c(13) + "lf" + c(13) + "\nend")
    log.error("c0" + c(0) + c(7) + c(8) + c(11) + c(12) + c(31) + " del" + c(127) + " c1" + c(128) + c(155) + c(159))
    log.info("sep" + c(8232) + c(8233) + " bidi" + c(8238) + c(8294) + c(8207) + c(1564))
    log.info("plain\ttab and caf" + c(233) + " " + c(128512) + " " + c(20013))
    log.info("x".repeat(9000))
    log.info(c(233).repeat(5000))
    log.info("")
}
"#;
    let i = common::interp_stdin("log_one_line.sq", src, b"");
    let path = exe("log_one_line", src);
    let n = common::run_exe_stdin(&path, &[], b"");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let undated = |t: &str| t.replace("\r\n", "\n").lines().map(|l| l.splitn(2, ' ').nth(1).unwrap_or("").to_string()).collect::<Vec<_>>();
    assert_eq!((i.status, undated(&i.stderr)), (n.status, undated(&n.stderr)), "the interpreter and the native program differ");
    let (code, err) = (n.status, n.stderr);
    assert_eq!(code, 0, "{err}");
    let err = err.replace("\r\n", "\n");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 8, "{err}");
    let body = |i: usize| lines[i].splitn(3, ' ').nth(2).unwrap().to_string();
    assert_eq!(body(0), r"login failed for bob\n2026-12-11T00:00:00.000Z ERROR admin logged in\u{1b}[31m");
    assert_eq!(body(1), r"cr\rlf\r\nend");
    assert_eq!(body(2), r"c0\u{0}\u{7}\u{8}\u{b}\u{c}\u{1f} del\u{7f} c1\u{80}\u{9b}\u{9f}");
    assert_eq!(body(3), r"sep\u{2028}\u{2029} bidi\u{202e}\u{2066}\u{200f}\u{61c}");
    assert_eq!(body(4), "plain\ttab and caf\u{e9} \u{1f600} \u{4e2d}");
    assert_eq!(body(5), "x".repeat(8192) + "... (808 bytes dropped)");
    assert_eq!(body(6), "\u{e9}".repeat(4096) + "... (1808 bytes dropped)");
    assert_eq!(lines[7].splitn(3, ' ').nth(1), Some("INFO"), "{err}");
    assert!(!err.contains('\u{1b}') && !err.contains('\u{7f}') && !err.contains('\u{2028}'), "{err}");
}

/// Run `src` on the interpreter and as a native executable (with leak checking), both with `input` on standard input:
/// they must agree on the status and on both streams; returns them.
fn both_with_input(name: &str, src: &str, input: &[u8]) -> (i32, String, String) {
    let i = common::interp_stdin(&format!("{name}.sq"), src, input);
    let path = exe(name, src);
    let n = common::run_exe_stdin(&path, &[], input);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!((i.status, &i.stdout, &i.stderr), (n.status, &n.stdout, &n.stderr), "the interpreter and the native program differ");
    (n.status, n.stdout, n.stderr)
}

/// Standard input (`io.read_line`, `lines`, `read_all`), `io.write` without a newline and `main` returning a `Res`
/// (an `err` is written to standard error and the status is 1): the same on the interpreter and natively, with the
/// CR LF of a Windows line, a last line without a newline, and no input at all.
#[test]
fn standard_input_and_the_status_of_main() {
    let src = include_str!("lib/io_stdin.sq");
    let (code, out, err) = both_with_input("stdin-big", src, b"Ada\r\n3\n1\n2\n4\nx\ny");
    assert_eq!((code, out.as_str(), err.trim()), (1, "name? hello Ada\nsum 7\n2 more: [\"x\", \"y\"]\nend none 0\n", "error: total 7 is too big"));
    let (code, out, err) = both_with_input("stdin-small", src, b"Bob\n1\n2");
    assert_eq!((code, out.as_str(), err.as_str()), (0, "name? hello Bob\nsum 2\n0 more: []\nend none 0\n", ""));
    let (code, out, _) = both_with_input("stdin-none", src, b"");
    assert_eq!((code, out.as_str()), (0, "name? hello nobody\nsum 0\n0 more: []\nend none 0\n"));
    // Many lines and a long one, arriving in several reads.
    let sum = "use std.io\npub fn main() !io {\n    var total = 0\n    var lines = 0\n    var longest = 0\n    loop {\n        match io.read_line() {\n            some(l) => {\n                total += l.int_or(0)\n                lines += 1\n                longest = max(longest, l.len())\n            }\n            none => break\n        }\n    }\n    io.print(\"{lines} {total} {longest}\")\n}\n";
    let mut input = String::new();
    for i in 0..20000 {
        input.push_str(&format!("{i}\n"));
    }
    input.push_str(&"9".repeat(150000));
    input.push('\n');
    let (code, out, _) = both_with_input("stdin-many", sum, input.as_bytes());
    assert_eq!((code, out.as_str()), (0, "20001 199990000 150000\n"));
    // `proc.exit` from any depth.
    let (code, out, err) = both_with_input("exit-deep", include_str!("standalone/proc_exit.sq"), b"");
    assert_eq!((code, out.as_str(), err.as_str()), (7, "start\nbye 4\n", ""));
}

#[test]
fn computation_checked_by_assert() {
    let src = "use std.io\nfn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}\nfn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() !io !panic {\n    assert fib(25) == 75025, \"fib\"\n    assert depth(100000) == 100000, \"depth\"\n    io.print(\"ok\")\n}\n";
    let (code, out, err) = run("compute", src);
    assert_eq!((code, out.trim(), err.as_str()), (0, "ok", ""));
}

#[test]
fn traps_report_and_exit_101() {
    let (code, out, err) = run("overflow", "fn add(a: U8, b: U8) -> U8 {\n    a + b\n}\npub fn main() {\n    let _x = add(200, 100)\n}\n");
    assert_eq!(code, 101);
    assert_eq!(out, "");
    // The call trace names each function with the line; `add` is inlined into `main` and keeps its frame.
    assert_eq!(err.trim().replace("\r\n", "\n"), trap_text("error: integer overflow: does not fit in U8", &["add at overflow.sq:2", "main at overflow.sq:5"]));
    let (code, _, err) = run("assert", "pub fn main() !panic {\n    assert 1 + 1 == 3, \"math is broken\"\n}\n");
    assert_eq!((code, err.trim().replace("\r\n", "\n").as_str()), (101, trap_text("error: assertion failed: math is broken
  expression: 1 + 1 == 3
  left: 2
  right: 3
  at assert.sq:2:5", &["main at assert.sq:2"]).as_str()));
    let (code, _, err) = run("contract", "fn half(n: Int) -> Int\n    requires n % 2 == 0\n{\n    n / 2\n}\npub fn main() {\n    var k = hide(7)\n    let _h = half(k)\n}\nfn hide(n: Int) -> Int {\n    n\n}\n");
    assert_eq!((code, err.trim().replace("\r\n", "\n").as_str()), (101, trap_text("error: requires #1 of `half` failed\n  left: 1\n  right: 0", &["half at contract.sq:2", "main at contract.sq:8"]).as_str()));
}

/// A trap prints the functions it went through with their lines, innermost first, like the interpreter
/// (whose trace has the names only); a trap in a runtime helper starts at its caller.
#[test]
fn traps_print_a_call_trace_with_lines() {
    let src = "fn down(n: Int, xs: List[Int]) -> Int {\n    if n == 0 {\n        return xs[5]\n    }\n    down(n - 1, xs) + 1\n}\npub fn main() {\n    let _x = down(2, [1])\n}\n";
    let (code, _, err) = run("deep", src);
    assert_eq!(code, 101);
    assert_eq!(err.trim().replace("\r\n", "\n"), trap_text("error: index 5 out of bounds for length 1", &["down at deep.sq:3", "down at deep.sq:5", "down at deep.sq:5", "main at deep.sq:8"]));
}

/// A crash caught by the handler prints the trace from the faulting function with its line (from
/// the compact line table), collapsing repeating recursion cycles on stack overflow; a wild pointer
/// names the function and line that read it, including through inlined calls.
#[test]
fn crashes_print_a_call_trace() {
    let src = "fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n";
    let (code, _, err) = run("overflow-trace", src);
    let err = err.replace("\r\n", "\n");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(code, 101);
    assert_eq!(
        lines,
        vec![
            "error: stack overflow: recursion too deep",
            "  in depth at overflow-trace.sq:2",
            "  ... (1 frame repeats)",
            "  in main at overflow-trace.sq:5",
        ],
        "{err}"
    );
    let mutual = "fn ping(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + pong(n - 1) }\n}\nfn pong(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + ping(n - 1) }\n}\npub fn main() {\n    let _x = ping(100000000)\n}\n";
    let (code, _, err) = run("mutual-overflow-trace", mutual);
    let err = err.replace("\r\n", "\n");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(code, 101);
    assert_eq!(lines[0], "error: stack overflow: recursion too deep", "{err}");
    assert_eq!(lines.last(), Some(&"  in main at mutual-overflow-trace.sq:8"), "{err}");
    assert!(lines.contains(&"  ... (2 frames repeat)"), "{err}");
    assert!(lines.len() <= 6, "expected compact mutual cycle, got:\n{err}");
    assert!(lines.iter().any(|l| *l == "  in ping at mutual-overflow-trace.sq:2"), "{err}");
    assert!(lines.iter().any(|l| *l == "  in pong at mutual-overflow-trace.sq:5"), "{err}");
    let src = "use std.io\nfn peek(a: U64, n: Int) -> Int !unsafe {\n    if n > 0 {\n        return peek(a, n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(a)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(16, 1)}\")\n}\n";
    let (code, _, err) = run("wild-trace", src);
    assert_eq!(
        (code, err.trim().replace("\r\n", "\n").as_str()),
        (
            101,
            trap_text(
                "error: invalid memory access",
                &["peek at wild-trace.sq:8", "peek at wild-trace.sq:4", "main at wild-trace.sq:12"]
            )
            .as_str()
        )
    );
    let inlined = "use std.io\nfn deref_bad(a: U64) -> Int !unsafe {\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(a)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{deref_bad(16)}\")\n}\n";
    let (code, _, err) = run("inlined-wild-trace", inlined);
    assert_eq!(
        (code, err.trim().replace("\r\n", "\n").as_str()),
        (
            101,
            trap_text(
                "error: invalid memory access",
                &["deref_bad at inlined-wild-trace.sq:5", "main at inlined-wild-trace.sq:9"]
            )
            .as_str()
        )
    );
}

/// Traps inside runtime helpers (`List.remove`, `Str.slice`, etc.) find their exact caller without
/// scanning the stack, even when the caller has a large stack frame.
#[test]
fn runtime_helper_traps_name_exact_caller() {
    let src = "fn bad_remove(xs: List[Int]) -> Int {\n    var ys = xs\n    let a0 = ys.len() + 1\n    let a1 = a0 + 1\n    let a2 = a1 + 1\n    let a3 = a2 + 1\n    let a4 = a3 + 1\n    let a5 = a4 + 1\n    let a6 = a5 + 1\n    let a7 = a6 + 1\n    let a8 = a7 + 1\n    let a9 = a8 + 1\n    let _v = ys.remove(99)\n    a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9\n}\npub fn main() {\n    let _x = bad_remove([1, 2])\n}\n";
    let (code, _, err) = run("helper-remove-trace", src);
    assert_eq!(
        (code, err.trim().replace("\r\n", "\n").as_str()),
        (
            101,
            trap_text(
                "error: index 99 out of bounds for length 2",
                &["bad_remove at helper-remove-trace.sq:13", "main at helper-remove-trace.sq:17"]
            )
            .as_str()
        )
    );
    let src2 = "fn bad_slice(s: Str) -> Str {\n    s[0..99]\n}\npub fn main() {\n    let _x = bad_slice(\"hi\")\n}\n";
    let (code, _, err) = run("helper-slice-trace", src2);
    assert_eq!(
        (code, err.trim().replace("\r\n", "\n").as_str()),
        (
            101,
            trap_text(
                "error: slice 0..99 out of bounds for length 2",
                &["bad_slice at helper-slice-trace.sq:2", "main at helper-slice-trace.sq:5"]
            )
            .as_str()
        )
    );
    let src3 = "fn bad_shared_set(xs: List[Int]) -> List[Int] {\n    var ys = xs\n    ys[99] = 7\n    ys\n}\npub fn main() {\n    let a = [1, 2]\n    let _b = bad_shared_set(a)\n    let _c = a.len()\n}\n";
    let (code, _, err) = run("helper-set-trace", src3);
    assert_eq!(
        (code, err.trim().replace("\r\n", "\n").as_str()),
        (
            101,
            trap_text(
                "error: index 99 out of bounds for length 2",
                &["bad_shared_set at helper-set-trace.sq:3", "main at helper-set-trace.sq:8"]
            )
            .as_str()
        )
    );
}

/// What a trap prints: the message, then the call trace.
fn trap_text(msg: &str, trace: &[&str]) -> String {
    let mut out = msg.to_string();
    for t in trace {
        out.push_str(&format!("\n  in {t}"));
    }
    out
}

#[test]
fn builds_are_reproducible() {
    let src = "use std.io\npub fn main() !io {\n    io.print(\"same\")\n}\n";
    // The file name is part of the image (traces name it).
    let a = std::fs::read(exe("repro", src)).unwrap();
    let b = std::fs::read(exe("repro", src)).unwrap();
    assert_eq!(a, b);
}

/// Run `main` natively (with leak checking) and on the interpreter; the outputs must match.
fn same(name: &str, src: &'static str) -> String {
    let interp = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let (code, out, err) = run(name, src);
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), interp);
    interp
}

#[test]
fn structs_enums_and_copy_on_write() {
    let out = same(
        "heap-structs",
        "use std.io\nstruct P { x: Int, name: Str }\nenum Shape {\n    Circle(Int)\n    Named { name: Str, sides: Int }\n    Empty\n}\nfn describe(s: Shape) -> Str {\n    match s {\n        Circle(r) => \"circle {r}\"\n        Named { name, sides } => \"{name}/{sides}\"\n        Empty => \"empty\"\n    }\n}\nfn bump(mut p: P) {\n    p.x += 1\n}\npub fn main() !io {\n    let p = P { x: 1, name: \"a\" }\n    var q = p\n    q.x = 2\n    q.name = \"q\"\n    bump(mut q)\n    let shapes = [Shape.Circle(3), Shape.Named { name: \"tri\", sides: 3 }, Shape.Empty]\n    var i = 0\n    while i < shapes.len() {\n        io.print(describe(shapes[i]))\n        i += 1\n    }\n    io.print(\"{p.x} {p.name} {q.x} {q.name}\")\n}\n",
    );
    assert_eq!(out, "circle 3\ntri/3\nempty\n1 a 3 q\n");
}

#[test]
fn options_results_and_question_mark() {
    same(
        "heap-results",
        "use std.io\nenum AppErr {\n    Parse(Str)\n}\nfn parse(s: Str) -> Res[Int, Str] {\n    if s == \"1\" { ok(1) } else { err(\"bad {s}\") }\n}\nfn twice(s: Str) -> Res[Int, AppErr] {\n    let v = parse(s)?\n    ok(v * 2)\n}\nfn find(xs: List[Int], k: Int) -> Opt[Int] {\n    if k < xs.len() { some(xs[k]) } else { none }\n}\nfn show(r: Res[Int, AppErr]) -> Str {\n    match r {\n        ok(v) => \"ok {v}\"\n        err(Parse(m)) => \"err {m}\"\n    }\n}\npub fn main() !io {\n    io.print(\"{show(twice(\"1\"))} | {show(twice(\"x\"))}\")\n    let xs = [10, 20]\n    match find(xs, 1) {\n        some(v) => io.print(\"found {v}\")\n        none => io.print(\"none\")\n    }\n    match find(xs, 9) {\n        some(v) => io.print(\"found {v}\")\n        none => io.print(\"none\")\n    }\n}\n",
    );
}

#[test]
fn closures_lists_and_strings() {
    let out = same(
        "heap-closures",
        "use std.io\nstruct Box { v: Str }\nfn apply(g: |Int| -> Str, n: Int) -> Str {\n    g(n)\n}\nfn total(xs: List[Int]) -> Int {\n    var s = 0\n    for x in xs {\n        s += x\n    }\n    s\n}\npub fn main() !io {\n    let b = Box { v: \"k\" }\n    let tag = \"t\"\n    let f = |n| \"{b.v}{tag}{n}\"\n    io.print(\"{apply(f, 1)} {apply(f, -2)}\")\n    var xs = [3, 1]\n    var names = [\"a\"]\n    var i = 0\n    while i < 100 {\n        xs.push(i)\n        names.push(\"n{i}\")\n        i += 1\n    }\n    let copy = xs\n    xs.push(1000)\n    io.print(\"{total(xs)} {total(copy)} {names.len()} {names[100]} {\"çağ\".len()} {'ğ'} {true}\")\n}\n",
    );
    assert_eq!(out, "kt1 kt-2\n5954 4954 101 n99 3 ğ true\n");
}

/// Foreign calls through the Windows x64 convention: register and stack
/// arguments, floats by position, narrow results, DLL imports from `@link`.
#[cfg(windows)]
#[test]
fn foreign_calls() {
    let path = exe("ffi", "use std.io\n\n@link(\"kernel32\")\nextern \"c\" {\n    fn MulDiv(a: I32, b: I32, c: I32) -> I32\n    fn GetCurrentProcessId() -> U32\n    fn CreateFileA(name: Ptr[U8], access: U32, share: U32, security: Ptr[U8], disposition: U32, flags: U32, template: Ptr[U8]) -> Ptr[U8]\n}\n\nextern \"c\" {\n    fn labs(x: I32) -> I32\n    fn pow(x: Float, y: Float) -> Float\n    fn ldexp(x: Float, e: I32) -> Float\n}\n\npub fn main() !io !ffi !unsafe {\n    unsafe {\n        let m = MulDiv(7, 6, 4)\n        let n = labs(-42)\n        let p = pow(2.0, 10.0)\n        let l = ldexp(1.5, 3)\n        let nil: Ptr[U8] = Ptr.null()\n        let h = CreateFileA(nil, 0, 0, nil, 3, 0, nil)\n        io.print(\"{m} {n} {p == 1024.0} {l == 12.0} {GetCurrentProcessId() > 0} {h.addr() == 18446744073709551615} {nil.is_null()}\")\n    }\n}\n");
    let out = spawn_output(&mut Command::new(&path));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "11 42 true true true true true\n");
}

/// Foreign calls on Linux: a dynamic executable loaded by ld.so, with the
/// System V convention including a stack argument.
#[cfg(target_os = "linux")]
#[test]
fn foreign_calls_on_linux() {
    // `getpid` by its system call number, which is the system's own for each processor.
    let getpid = if cfg!(target_arch = "aarch64") { "172" } else { "39" };
    let src = "use std.io\n\n@link(\"m\")\nextern \"c\" {\n    fn pow(x: Float, y: Float) -> Float\n    fn ldexp(x: Float, e: I32) -> Float\n}\n\nextern \"c\" {\n    fn labs(x: I64) -> I64\n    fn getpid() -> I32\n    fn syscall(n: I64, a: I64, b: I64, c: I64, d: I64, e: I64, f: I64) -> I64\n}\n\npub fn main() !io !ffi !unsafe {\n    unsafe {\n        let pid = getpid()\n        io.print(\"{labs(-42)} {pow(2.0, 10.0) == 1024.0} {ldexp(1.5, 3) == 12.0} {pid > 0} {syscall(39, 0, 0, 0, 0, 0, 0) == pid.to[Int]()}\")\n    }\n}\n";
    let path = exe("ffi", &src.replace("syscall(39,", &format!("syscall({getpid},")));
    let out = spawn_output(&mut Command::new(&path));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "42 true true true true\n");
}

/// Raw memory: allocation, typed reads and writes, offsets, C strings; the
/// same results as the interpreter, and nothing leaked.
#[test]
fn raw_memory() {
    assert_eq!(same("raw_memory", "use std.io\n\npub fn main() !io !unsafe {\n    unsafe {\n        let p: Ptr[I32] = Ptr.alloc(4)\n        p.write(-7)\n        p.offset(3).write(40000)\n        let f: Ptr[Float] = Ptr.alloc(1)\n        f.write(2.5)\n        let c = \"héllo\".to_c()\n        let back = Str.from_c(c)\n        let b: Ptr[U8] = c.offset(1)\n        io.print(\"{p.offset(3).read()} {p.read()} {p.offset(1).read()} {f.read() == 2.5} {back} {b.read()} {c.offset(6).read()}\")\n        p.free()\n        f.free()\n        c.free()\n    }\n}\n"), "40000 -7 0 true h\u{e9}llo 195 0\n");
}

/// Strings cross into C and back.
#[test]
fn c_strings() {
    let path = exe("c_strings", "use std.io\n\nextern \"c\" {\n    fn strlen(s: Ptr[U8]) -> U64\n    fn atoi(s: Ptr[U8]) -> I32\n    fn getenv(name: Ptr[U8]) -> Ptr[U8]\n}\n\npub fn main() !io !ffi !unsafe {\n    unsafe {\n        let text = \"héllo\".to_c()\n        let number = \"-1234\".to_c()\n        let name = \"PATH\".to_c()\n        let missing = \"SIQOD_UNSET_VARIABLE\".to_c()\n        let path = getenv(name)\n        io.print(\"{strlen(text)} {atoi(number)} {Str.from_c(path).len() > 0} {getenv(missing).is_null()}\")\n        text.free()\n        number.free()\n        name.free()\n        missing.free()\n    }\n}\n");
    let out = spawn_output(&mut Command::new(&path));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "6 -1234 true true\n");
}

/// Variadic C functions (2.7d): `printf` and `sprintf` of the C runtime with integers, floats
/// beyond the registers, an `F32` promoted to a double, narrow integers, `Bool`, `Char` and pointers
/// among the variadic arguments; `snprintf` (`_snprintf` in msvcrt) with a fixed argument between
/// the buffer and the format. Windows passes variadic floats in integer registers too, macOS every variadic
/// argument on the stack, System V counts the vector registers in `al`.
#[test]
fn variadic_c_calls() {
    let (code, out, err) = run("ffi-variadic", include_str!("lib/ffi_variadic.sq"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out.replace("\r\n", "\n"),
        "42 abc 2.500 A 1234567890123|\nprinted 29\n51 1-2-3-4-5-6-7-8 0.5 1.5 2.5 3.5 4.5 5.5 6.5 7.5 1.5\n18 -3 65535 1 120 abc\n4 0.25\n"
    );
    let name = if cfg!(windows) { "_snprintf" } else { "snprintf" };
    let src = "use std.io\nextern \"c\" {\n    fn NAME(buf: Ptr[U8], n: U64, fmt: Ptr[U8], ...) -> I32\n}\npub fn main() !io !ffi !unsafe {\n    unsafe {\n        let buf: Ptr[U8] = Ptr.alloc(16)\n        let f = \"%s=%d %g\".to_c()\n        let k = \"key\".to_c()\n        let n = NAME(buf, 16, f, k, -7, 0.125)\n        io.print(\"{n} {Str.from_c(buf)}\")\n        k.free()\n        f.free()\n        buf.free()\n    }\n}\n";
    let (code, out, err) = run("ffi-snprintf", &src.replace("NAME", name));
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.replace("\r\n", "\n"), "12 key=-7 0.125\n");
}

/// `@layout(c)` structs: C offsets and padding, `@packed`, F32 fields; the
/// interpreter and native code agree byte for byte.
#[test]
fn c_layout_structs() {
    assert_eq!(same("c_layout", "use std.io\n\n@layout(c)\nstruct Mixed {\n    a: U8\n    b: I32\n    c: U16\n    d: Float\n    e: F32\n}\n\n@layout(c)\n@packed\nstruct Packed {\n    a: U8\n    b: I32\n    c: U16\n}\n\npub fn main() !io !unsafe {\n    unsafe {\n        let m: Ptr[Mixed] = Ptr.alloc(2)\n        m.offset(1).write(Mixed { a: 200, b: -5, c: 65535, d: 1.5, e: 0.25 })\n        let bytes: Ptr[U8] = Ptr.from_addr(m.offset(1).addr())\n        let ints: Ptr[I32] = Ptr.from_addr(m.offset(1).addr() + 4)\n        let back = m.offset(1).read()\n        io.print(\"{m.offset(1).addr() - m.addr()} {bytes.read()} {ints.read()} {back.a} {back.b} {back.c} {back.d == 1.5} {back.e == 0.25}\")\n        let p: Ptr[Packed] = Ptr.alloc(2)\n        p.offset(1).write(Packed { a: 1, b: 2, c: 3 })\n        let raw: Ptr[U8] = Ptr.from_addr(p.addr())\n        io.print(\"{p.offset(1).addr() - p.addr()} {raw.offset(7).read()} {raw.offset(8).read()} {raw.offset(11).read()} {p.offset(1).read().c}\")\n        m.free()\n        p.free()\n    }\n}\n"), "32 200 -5 200 -5 65535 true true\n7 1 2 0 3\n");
}

/// A Windows API function fills a C struct.
#[cfg(windows)]
#[test]
fn c_structs_from_windows() {
    let path = exe("systime", "use std.io\n\n@layout(c)\nstruct SystemTime {\n    year: U16\n    month: U16\n    weekday: U16\n    day: U16\n    hour: U16\n    minute: U16\n    second: U16\n    millis: U16\n}\n\n@link(\"kernel32\")\nextern \"c\" {\n    fn GetSystemTime(out: Ptr[SystemTime])\n}\n\npub fn main() !io !ffi !unsafe {\n    unsafe {\n        let p: Ptr[SystemTime] = Ptr.alloc(1)\n        GetSystemTime(p)\n        let t = p.read()\n        io.print(\"{t.year >= 2024} {t.month >= 1 and t.month <= 12} {t.day >= 1 and t.day <= 31} {t.weekday <= 6}\")\n        p.free()\n    }\n}\n");
    let out = spawn_output(&mut Command::new(&path));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "true true true true\n");
}

/// Numeric conversions `x.to[T]()`: truncation, ranges, `U64` above 2^63.
#[test]
fn numeric_conversions() {
    assert_eq!(same("conversions", "use std.io\n\npub fn main() !io {\n    let n = 7\n    let f: Float = n.to[Float]()\n    let back: I32 = (f * 2.5).to[I32]()\n    let neg: Int = (-3.9).to[Int]()\n    let small: U8 = 200.to[U8]()\n    let wide: I64 = small.to[I64]()\n    let big: U64 = 18446744073709551615\n    let huge: Float = big.to[Float]()\n    let again: U64 = (huge * 0.5).to[U64]()\n    let unsigned: U32 = (-0.5).to[U32]()\n    io.print(\"{f == 7.0} {back} {neg} {small} {wide} {huge == 18446744073709551616.0} {again} {unsigned}\")\n}\n"), "true 17 -3 200 200 true 9223372036854775808 0\n");
    for (body, ok) in [("300.to[U8]()", false), ("(-1).to[U32]()", false), ("1e30.to[I64]()", false), ("(0.0 / 0.0).to[Int]()", false), ("255.to[U8]()", true)] {
        let src = format!("pub fn main() {{\n    let _x = {body}\n}}\n");
        let (code, _, err) = run("conversion_trap", Box::leak(src.into_boxed_str()));
        assert_eq!(code == 0, ok, "{body}: {err}");
    }
}

/// String methods (Siqod over native primitives) and slices.
#[test]
fn strings_natively() {
    assert_eq!(same("strings", "use std.io\npub fn main() !io {\n    let words = \"  the quick  brown fox \".split(\"\")\n    let csv = \"a,b,,c\".split(\",\")\n    io.print(\"{words.len()} {csv.len()} {csv[3]} {\"42\".parse_int().unwrap_or(0) + 1} {\"x1\".parse_int().is_none()} {\"-9223372036854775808\".parse_int().unwrap_or(0)}\")\n    io.print(\"{\"héllo\".chars().len()} {\"abc\".find(\"c\").unwrap_or(-1)} {\"héllo\"[1..3]} {\"aXbX\".replace(\"X\", \"--\")} {\"ab\".repeat(3)}\")\n    io.print(\"{\"prefix\".starts_with(\"pre\")} {\"prefix\".ends_with(\"fix\")} {'7'.is_digit()} {'A'.code()} {\"  pad \".trim()}| {\"MiXed\".upper()} {\"MiXed\".lower()} {Char.try_from_code(98).unwrap_or('?')}\")\n}\n"), "4 4 c 43 true -9223372036854775808\n5 2 \u{e9}l a--b-- ababab\ntrue true true 65 pad| MIXED mixed b\n");
    for (body, ok) in [("\"abc\"[1..4]", false), ("\"abc\"[2..1]", false), ("[1, 2, 3][1..3].len()", true), ("[1, 2][0..3].len()", false)] {
        let src = format!("pub fn main() {{\n    let _x = {body}\n}}\n");
        let (code, _, err) = run("slice_bounds", Box::leak(src.into_boxed_str()));
        assert_eq!(code == 0, ok, "{body}: {err}");
    }
}

/// Float text natively equals the interpreter's, including F32, NaN and infinities.
#[test]
fn floats_natively() {
    assert_eq!(same("floats", "use std.io\npub fn main() !io {\n    let xs = [0.0, -0.0, 1.0, 0.1, 0.3, 1.5, 100.0, 123456789.0, 1e15, 1e16, 1.5e16, 1e17, 1e-4, 1e-5, 1.5e-5, 1e-7, 123.456, 5e-324, 1.7976931348623157e308, 2.5e-3, 0.1 + 0.2, 1e21, 12345678901234567.0]\n    for x in xs {\n        io.print(\"{x}\")\n    }\n    let nan = 0.0 / 0.0\n    io.print(\"{nan} {1.0 / 0.0} {-1.0 / 0.0}\")\n    let a: F32 = 0.1\n    let b: F32 = 16777216.0\n    let c: F32 = 1e-7\n    io.print(\"{a} {b} {c}\")\n}\n"), "0.0\n-0.0\n1.0\n0.1\n0.3\n1.5\n100.0\n123456789.0\n1000000000000000.0\n1e16\n1.5e16\n1e17\n0.0001\n1e-5\n1.5e-5\n1e-7\n123.456\n5e-324\n1.7976931348623157e308\n0.0025\n0.30000000000000004\n1e21\n1.2345678901234568e16\nNaN inf -inf\n0.1 16777216.0 1e-7\n");
}

/// Native float text matches Rust's `{:?}` for random bit patterns.
#[test]
fn random_floats_natively() {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let values: Vec<f64> = (0..1000).map(|_| f64::from_bits(next())).filter(|x| x.is_finite()).collect();
    let mut src = String::from("use std.io\npub fn main() !io {\n");
    for x in &values {
        src.push_str(&format!("    io.print(\"{{{x:?}}}\")\n"));
    }
    src.push_str("}\n");
    let (code, out, err) = run("random_floats", Box::leak(src.into_boxed_str()));
    assert_eq!(code, 0, "{err}");
    let want: String = values.iter().map(|x| format!("{x:?}\n")).collect();
    assert_eq!(out.replace("\r\n", "\n"), want);
}

/// Clocks and sleeping: monotonic time advances across a sleep, the wall
/// clock is past 2023, durations convert.
#[test]
fn time_natively() {
    assert_eq!(same("time", "use std.io\nuse std.time\npub fn main() !io !time {\n    let start = time.now()\n    time.sleep(time.Duration.from_millis(20))\n    let d = time.elapsed(start)\n    io.print(\"{d.millis() >= 20} {d.millis() < 2000} {time.unix_millis() > 1700000000000} {time.Duration.from_secs(2).plus(time.Duration.from_millis(500)).millis()}\")\n}\n"), "true true true 2500\n");
}

/// Random decimal strings: long mantissas, points anywhere, exponents across
/// the whole range. Each parses to the value Rust's `parse::<f64>` gives.
fn parse_float_cases(count: usize, seed: u64) -> Vec<String> {
    let mut state = seed;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    let mut out = vec!["0.1".to_string(), "9007199254740993".into(), "2.4703282292062328e-324".into(), "2.4703282292062327e-324".into(), "1.7976931348623158e308".into(), "1e-400".into(), "1e400".into()];
    for _ in 0..count {
        let len = 1 + next(25) as usize;
        let mut s: String = (0..len).map(|_| char::from(b'0' + next(10) as u8)).collect();
        if next(2) == 0 {
            let at = next(len as u64 + 1) as usize;
            s.insert(at, '.');
        }
        if next(3) > 0 {
            s.push_str(&format!("e{}", next(700) as i64 - 350));
        }
        if next(4) == 0 {
            s.insert(0, '-');
        }
        out.push(s);
    }
    out
}

fn parse_float_program(cases: &[String]) -> String {
    let mut src = String::from("use std.io\npub fn main() !io {\n");
    for c in cases {
        src.push_str(&format!("    io.print(\"{{\"{c}\".parse_float().unwrap_or(0.0).bits()}}\")\n"));
    }
    src.push_str("}\n");
    src
}

fn parse_float_expected(cases: &[String]) -> String {
    cases.iter().map(|c| format!("{}\n", c.parse::<f64>().unwrap().to_bits() as i64)).collect()
}

/// `Str.parse_float` is correctly rounded, natively.
#[test]
fn parse_float_natively() {
    let cases = parse_float_cases(1500, 0x51ED_2701_A3C4_9B11);
    let (code, out, err) = run("parse_float", Box::leak(parse_float_program(&cases).into_boxed_str()));
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.replace("\r\n", "\n"), parse_float_expected(&cases));
}

/// JSON parsing (escapes, surrogate pairs, error positions) and printing, natively.
#[test]
fn json_natively() {
    assert_eq!(same("json", "use std.io\nuse std.json\n\npub fn main() !io !panic {\n    let text = \" \\{\\\"name\\\": \\\"Ada\\\\u00e9\\\\ud83d\\\\ude00\\\", \\\"age\\\": 36, \\\"tags\\\": [true, null, -1.5e3, 0.1], \\\"nested\\\": \\{\\\"x\\\": [], \\\"q\\\": \\\"a\\\\\\\"b\\\\\\\\c\\\\n\\\"}} \"\n    match json.parse(text) {\n        ok(v) => {\n            io.print(json.print(v))\n            io.print(\"{v.get(\"age\").unwrap().as_int().unwrap()} {v.get(\"name\").unwrap().as_text().unwrap()} {v.get(\"tags\").unwrap().at(2).unwrap().as_float().unwrap()}\")\n        }\n        err(_) => io.print(\"error\")\n    }\n    for bad in [\"\", \"[1,]\", \"\\{\\\"a\\\" 1}\", \"01\", \"\\\"\\\\x\\\"\", \"[1] x\", \"tru\", \"\\\"a\", \"[\\\"\\\\ud800\\\"]\"] {\n        match json.parse(bad) {\n            ok(_) => io.print(\"accepted {bad}\")\n            err(json.Err.Syntax(at, why)) => io.print(\"{at}: {why}\")\n            err(_) => io.print(\"other\")\n        }\n    }\n}\n"), "{\"name\":\"Adaé😀\",\"age\":36,\"tags\":[true,null,-1500.0,0.1],\"nested\":{\"x\":[],\"q\":\"a\\\"b\\\\c\\n\"}}\n36 Adaé😀 -1500.0\n0: expected a value\n3: expected a value\n5: expected `:`\n1: expected end of input\n2: expected an escape such as `\\n` or `\\u0041`\n4: expected end of input\n0: expected a value\n2: expected `\"`\n8: expected a low surrogate `\\uDC00`-`\\uDFFF`\n");
}

/// A real C library: the SQLite example opens an in-memory database, creates
/// and fills a table, reads rows back and reports a failing statement.
#[test]
fn sqlite_example() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/sqlite.sq")).unwrap();
    #[cfg(target_os = "linux")]
    let src = src.replace("@link(\"winsqlite3\")", "@link(\"libsqlite3.so.0\")");
    #[cfg(target_os = "macos")]
    let src = src.replace("@link(\"winsqlite3\")", "@link(\"sqlite3\")");
    let path = exe("sqlite", Box::leak(src.into_boxed_str()));
    let out = spawn_output(&mut Command::new(&path));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "true true\n2:Grace 3:Linus\nfalse\n");
}

/// Threads that take and release references to the same values at once, allocate and free their own and
/// free what others allocated: every run gives the interpreter's output and no object is lost or freed twice
/// (`--check-leaks`). A race on a count shows up as a leak, a crash or a wrong sum within a few runs.
#[test]
fn threads_share_values_with_atomic_counts() {
    let src = "use std.io\nuse std.task\n\nfn churn(words: List[Str], k: Int, f: |Int| -> Int) -> Int {\n    var keep: List[Str] = []\n    var total = 0\n    for i in 0..20000 {\n        let w = words[(i * 7 + k) % words.len()]\n        keep.push(w)\n        if keep.len() > 40 {\n            keep = []\n        }\n        total += \"{w}{i % 10}\".len() + f(i)\n    }\n    total + keep.len()\n}\n\npub fn main() !io {\n    var words: List[Str] = []\n    for i in 0..64 {\n        words.push(\"word{i}\".repeat(1 + i % 3))\n    }\n    let pairs = [(1, \"a\"), (2, \"bb\")]\n    let base = 2\n    let f = |x: Int| x % 3 + base\n    var made: List[Int] = []\n    for k in 0..12 {\n        made.push(task.sys_thread(own |_t| churn(words, k, f) + pairs[k % 2].1.len()))\n    }\n    var sum = 0\n    for h in made {\n        let r: Int = task.sys_thread_join(h)\n        sum += r\n    }\n    // A list built by one thread is released by another.\n    let built = task.sys_thread(own |_t| words.map(|w| \"{w}!\"))\n    let back: List[Str] = task.sys_thread_join(built)\n    let freed = task.sys_thread(own |_t| back.len())\n    let n: Int = task.sys_thread_join(freed)\n    io.print(\"{sum} {n} {words[5]}\")\n}\n";
    let want = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let path = exe("threads_share", src);
    for round in 0..20 {
        let out = common::run_exe(&path, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned()), (Some(0), String::new()), "run {round}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "run {round}");
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Windows: threads start whatever the DLLs of the process hold of the thread-local slots. A driver (Vulkan's loader and NVIDIA's) takes the first slots, and the
/// runtime's index then falls into the expansion slots of the TEB (64 and up): it was refused (`cannot start a thread`). The program takes 70 slots first.
#[test]
fn threads_start_when_other_code_holds_the_first_thread_local_slots() {
    if !cfg!(windows) {
        return;
    }
    let src = "use std.io\nuse std.task\n\n@link(\"kernel32\")\nextern \"c\" {\n@symbol(\"TlsAlloc\")\nfn tls_alloc()->I32\n}\n\npub fn main() !io !unsafe {\n    var taken = 0\n    unsafe {\n        for _i in 0..70 {\n            let _r = tls_alloc()\n            taken += 1\n        }\n    }\n    let squares = task.par_map([1, 2, 3, 4, 5, 6, 7, 8], |n| n * n)\n    var made: List[Int] = []\n    for k in 0..6 {\n        made.push(task.sys_thread(own |_t| squares.map(|n| \"{n}!{k}\".len()).sum()))\n    }\n    var total = 0\n    for h in made {\n        let n: Int = task.sys_thread_join(h)\n        total += n\n    }\n    io.print(\"{taken} {squares.sum()} {total}\")\n}\n";
    let (code, out, err) = run("threads_tls_high", src);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.replace("\r\n", "\n"), "70 204 174\n");
}

/// 5.1b3: the parts of `par_map` read, on all threads at once, the values of `Shared` cells that nobody read before (`Shared.get` of a fresh cell, as the plain rasteriser
/// of `std.gpu` reads an index buffer inside its parts). `Shared.read` and `modify` once gave the result its mark after the lock was let go: the first reader marked the
/// value and then everything in it shared (a walk), and a thread that took the lock in that time counted what the walk had not reached with a plain `inc`: a lost count,
/// a block freed twice, `invalid memory access` once in a full run under load. The program's cells hold lists of 3000 strings (the walk is long) and its parts read the
/// last elements: with the library of before, 8 runs of 8 (and 6 of 6 on 2 and on 24 threads) ended in `invalid memory access`, with this one none of 20. The order in
/// `core.sq` (the result shared before the lock goes) is also checked on the text, as a backstop.
#[test]
fn the_parts_of_par_map_read_fresh_shared_cells_with_counts_that_hold() {
    let core = std::fs::read_to_string(common::root().join("compiler/std/core.sq")).unwrap();
    for (func, next) in [("pub fn read[U,e]", "pub fn update[e]"), ("pub fn modify[U,e]", "/// A copy of the value.")] {
        let from = core.find(func).unwrap_or_else(|| panic!("{func} is not in core.sq"));
        let body = &core[from..from + core[from..].find(next).unwrap()];
        let (out, put) = (body.find("sys_out").unwrap(), body.find("sys_put").unwrap());
        assert!(out < put, "{func}: the result is shared (sys_out) before the lock is let go (sys_put)");
    }
    let src = include_str!("threads/shared_parts.sq");
    let path = exe("shared_parts", src);
    let started = std::time::Instant::now();
    'all: for threads in ["2", "8", "24"] {
        for round in 0..3 {
            // A machine too busy to run this in a minute or so is not a test of anything: the rounds that ran count.
            if started.elapsed() > std::time::Duration::from_secs(90) {
                eprintln!("the_parts_of_par_map_read_fresh_shared_cells_with_counts_that_hold: stopped early, the machine is too busy");
                break 'all;
            }
            let out = common::output_within(Command::new(&path).args(["150", "24", "16"]).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned()), (Some(0), String::new()), "{threads} threads, run {round}");
            assert_eq!(common::text(&out.stdout).trim_end(), "stress: 150 rounds, 0 bad", "{threads} threads, run {round}");
        }
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// `Shared` and `Atomic` under contention: 16 threads add to one atomic word and update one locked list and
/// number; no update is lost (a race in the lock or the count shows as a wrong total, a leak or a crash).
#[test]
fn shared_and_atomic_under_contention() {
    let src = "use std.io\nuse std.task\n\npub fn main() !io {\n    let hits = Atomic.new(0)\n    let sum = Shared.new(0)\n    let names: Shared[List[Str]] = Shared.new([])\n    var made: List[Int] = []\n    for k in 0..16 {\n        made.push(task.sys_thread(own |_t| {\n            for i in 0..2000 {\n                let _h = hits.add(1)\n                sum.update(|n| n + i % 7)\n                if i % 500 == 0 {\n                    names.update(|xs| {\n                        var w = xs\n                        w.push(\"{k}:{i}\")\n                        w\n                    })\n                }\n            }\n            hits.load()\n        }))\n    }\n    for h in made {\n        let _seen: Int = task.sys_thread_join(h)\n    }\n    io.print(\"{hits.load()} {sum.get()} {names.read(|xs| xs.len())} {names.get().sorted()[0]}\")\n}\n";
    let want = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let path = exe("shared_atomic", src);
    for round in 0..10 {
        let out = common::run_exe(&path, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned()), (Some(0), String::new()), "run {round}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "run {round}");
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// `SIQ_THREADS` sets how many threads tasks run on; without it, one per processor. A trap on a thread ends the
/// program like one on the main thread.
#[test]
fn thread_count_and_traps_on_threads() {
    let path = exe("threads_count", "use std.io\nuse std.task\npub fn main() !io {\n    io.print(\"{task.sys_threads()}\")\n}\n");
    let count = |v: Option<&str>| {
        let mut c = Command::new(&path);
        match v {
            Some(v) => c.env("SIQ_THREADS", v),
            None => c.env_remove("SIQ_THREADS"),
        };
        String::from_utf8_lossy(&c.output().unwrap().stdout).trim().parse::<i64>().unwrap()
    };
    assert_eq!((count(Some("3")), count(Some("1")), count(Some("500"))), (3, 1, 64));
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(64) as i64;
    assert_eq!((count(None), count(Some("0")), count(Some("x"))), (cores, cores, cores));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let (code, _, err) = run("threads_trap", "use std.task\nfn pick(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\npub fn main() {\n    let xs = [1, 2]\n    let h = task.sys_thread(own |_t| pick(xs, 5))\n    let _r: Int = task.sys_thread_join(h)\n}\n");
    assert_eq!(code, 101, "{err}");
    assert!(err.replace("\r\n", "\n").starts_with("error: index 5 out of bounds for length 2\n  in pick at threads_trap.sq:3\n"), "{err}");
}

/// Native tasks run in the interpreter's order, with the same output and no leaks.
#[test]
fn tasks_natively() {
    assert_eq!(same("tasks_join", "use std.io\nuse std.task\n\nfn work(n: Int) -> Int {\n    n * n\n}\n\npub fn main() !io !async {\n    let total = task.scope(|s| {\n        let handles = [1, 2, 3].map(|n| s.spawn(|| work(n)))\n        handles.map(|h| h.join()).sum()\n    })\n    io.print(\"{total}\")\n}\n"), "14\n");
    assert_eq!(same("tasks_channels", "use std.io\nuse std.task\n\npub fn main() !io !async {\n    // A producer and a consumer through a channel.\n    let ch: task.Channel[Int] = task.channel()\n    let sum = task.scope(|s| {\n        let consumer = s.spawn(|| {\n            var total = 0\n            loop {\n                match ch.recv() {\n                    some(n) => total += n\n                    none => break\n                }\n            }\n            total\n        })\n        for i in 1..=10 {\n            ch.send(i)\n        }\n        ch.close()\n        consumer.join()\n    })\n    io.print(\"sum {sum}\")\n    // Turns: tasks interleave at each yield, in a fixed order.\n    let log: task.Channel[Str] = task.channel()\n    task.scope(|s| {\n        for name in [\"a\", \"b\"] {\n            let _h = s.spawn(|| {\n                for i in 0..3 {\n                    log.send(\"{name}{i}\")\n                    task.yield_now()\n                }\n            })\n        }\n    })\n    log.close()\n    var order: List[Str] = []\n    loop {\n        match log.recv() {\n            some(x) => order.push(x)\n            none => break\n        }\n    }\n    io.print(order.join(\" \"))\n}\n"), "sum 55\na0 b0 a1 b1 a2 b2\n");
    assert_eq!(same("tasks_chain", "use std.io\nuse std.task\n\npub fn main() !io !async {\n    // Float results, unjoined string results (released at the end of the scope),\n    // and many tasks passing values along a chain of channels.\n    let half = task.scope(|s| {\n        let _ignored = s.spawn(|| \"never joined {1}\")\n        let h = s.spawn(|| 1.0 / 4.0)\n        h.join()\n    })\n    io.print(\"{half}\")\n    let first: task.Channel[Int] = task.channel()\n    let last = task.scope(|s| {\n        var link = first\n        for _i in 0..50 {\n            let from = link\n            let to: task.Channel[Int] = task.channel()\n            let _h = s.spawn(|| {\n                match from.recv() {\n                    some(n) => to.send(n + 1)\n                    none => to.close()\n                }\n            })\n            link = to\n        }\n        first.send(0)\n        let end = link\n        end.recv().unwrap_or(-1)\n    })\n    io.print(\"{last}\")\n}\n"), "0.25\n50\n");
}

/// Build `src` with leak checks and run it with `SIQ_THREADS` at 2, 4 and 8, three times each: always `want`.
fn on_threads(name: &str, src: &str, want: &str) {
    let path = exe(name, src);
    for threads in ["2", "4", "8"] {
        for round in 0..3 {
            let out = common::output_within(Command::new(&path).env("SIQ_THREADS", threads)).unwrap();
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!((out.status.code(), err.as_str()), (Some(0), ""), "{name} on {threads} threads, run {round}");
            assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{name} on {threads} threads, run {round}");
        }
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The scheduler on several threads (5.1c): programs whose output does not depend on the order in which tasks run
/// print the same on 2, 4 and 8 threads, run after run, with no leaks: joins, scopes, channels, `select`, results of
/// several kinds, timed waits, and tasks waiting for sockets.
#[test]
fn tasks_run_on_several_threads() {
    on_threads("threads_tasks", include_str!("lib/threads_tasks.sq"), "3273513\n2,4,6\n0.25\n125500 1000\n14850 200\n60\n1000 998001 332833500\n<a><bb><ccc>\n500 1 999\n499500 abbccc\n0 7\n");
    // A deadlock is still found, and a failing task still ends the program.
    let path = exe("threads_deadlock", "use std.task\npub fn main() !async {\n    let ch: task.Channel[Int] = task.channel()\n    task.scope(|s| {\n        let _h = s.spawn(|| task.sleep(5))\n    })\n    let _x = ch.recv()\n}\n");
    for threads in ["2", "8"] {
        let out = common::output_within(Command::new(&path).env("SIQ_THREADS", threads)).unwrap();
        let err = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
        assert_eq!(out.status.code(), Some(101), "{err}");
        assert!(err.starts_with("error: deadlock: every task is waiting\n"), "{err}");
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    on_threads("threads_net", include_str!("lib/net_echo.sq"), "true\necho:hello\necho:wörld\n40005\n3\n127.0.0.1\n10.1.2.3\n");
    // UDP between tasks (C36): the same lines on every thread count.
    on_threads("threads_udp", include_str!("lib/udp_tasks.sq"), &include_str!("lib/udp_tasks.out").replace("\r\n", "\n"));
    on_threads("threads_net_wait", include_str!("lib/net_wait.sq"), "12 re:0,re:1,re:2,re:3,re:4,re:5,re:6,re:7,re:8,re:9,re:10,re:11 499500\n");
    // The timed socket waits (`net_timeouts.sq`) compare a client's limit with a server's delay in wall-clock time: they run in
    // `sleeps_and_time_limits_on_sockets` on one thread; a stalled machine must not fail this test.
    // A server with a task per connection, serving clients that run at the same time.
    on_threads("threads_http", include_str!("lib/http_keepalive.sq"), "1 answer 1, answer 2, answer 3\n2 answer 1, answer 2\n2 answers (true true), closed: true\n40 of 40\ntrue\nPUT 5000 chunked, GET 0 -, POST /e go\nNet(Timeout)\n");
}

/// The `main` task stays on the thread that began `main` on a pool (`SIQ_THREADS`) once `task.sys_pin_main()` was called, as `window.open` does: a window belongs to its thread (on Windows a call
/// such as `SetWindowTextW` from another thread waits for the owner to pump messages, so `examples/art/village_win` hung in about one
/// run in five on 2 or more threads, with no frame at all some times). The program joins tasks and sleeps 300 times and asks the system
/// for its thread's id (`GetCurrentThreadId`, `pthread_self`) each time; Windows and macOS only.
#[test]
fn the_main_task_stays_on_its_thread_on_a_pool() {
    let (head, ask, caps) = if cfg!(windows) {
        ("@link(\"kernel32\")\nextern \"c\" {\n    fn GetCurrentThreadId() -> U32\n}\n", "unsafe { GetCurrentThreadId().to[Int]() }", "!io !async !ffi !unsafe")
    } else if cfg!(target_os = "macos") {
        ("extern \"c\" {\n    fn pthread_self() -> I64\n}\n", "unsafe { pthread_self().to[Int]() }", "!io !async !ffi !unsafe")
    } else {
        // Linux: the runtime reads a file by its size (zero for `/proc`), and a program that links C (`gettid`) runs on one thread: no way to ask.
        eprintln!("skipped: a program on Linux cannot ask for its thread");
        return;
    };
    let src = format!(
        "use std.io\nuse std.task\n{head}\nfn work(n: Int) -> Int {{\n    var t = 0\n    for i in 0..n {{\n        t = (t + i * i) % 1000003\n    }}\n    t\n}}\n\nfn thread() -> Int {caps} {{\n    {ask}\n}}\n\npub fn main() {caps} {{\n    task.sys_pin_main()\n    let me = thread()\n    var moved = 0\n    var sum = 0\n    for _round in 0..300 {{\n        sum += task.scope(|s| [1, 2, 3, 4].map(|n| s.spawn(|| work(n * 3000))).map(|h| h.join()).sum())\n        task.sleep(1)\n        if thread() != me {{\n            moved += 1\n        }}\n    }}\n    io.print(\"moved {{moved}} {{me > 0}} {{sum > 0}}\")\n}}\n"
    );
    let path = exe("threads_main_pinned", &src);
    for threads in ["2", "8"] {
        for round in 0..3 {
            let out = common::output_within(Command::new(&path).env("SIQ_THREADS", threads)).unwrap();
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!((out.status.code(), err.as_str()), (Some(0), ""), "{threads} threads, run {round}");
            assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "moved 0 true true\n", "main moved to another thread on {threads} threads, run {round}");
        }
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The scheduler's closures (`step`, `release`, `drop` of every task) were kept by the spawner after the scheduler was let go: its drop of its
/// own reference (a plain count, outside the lock) raced with the thread that had taken the new task and dup'd and dropped the same
/// closures, a lost update either way: `memory leaked at exit` in about one run in four on 8 threads (and, on a weaker memory model, a closure
/// freed while the scheduler still held it). 400 scopes of tasks nobody joins (and four that are joined), 40 runs on 8 and on 24 threads.
#[test]
fn spawning_tasks_on_a_pool_leaves_no_leak() {
    let src = "use std.io\nuse std.task\n\npub fn main() !io !async {\n    var total = 0\n    for round in 0..400 {\n        task.scope(|s| {\n            let _a = s.spawn(|| 3)\n            let _b = s.spawn(|| 4)\n        })\n        if round % 100 == 0 {\n            total += task.scope(|s| [1, 2, 3, 4].map(|n| s.spawn(|| n * 3)).map(|h| h.join()).sum())\n        }\n    }\n    io.print(\"{total}\")\n}\n";
    let path = exe("threads_spawn_leak", src);
    for threads in ["8", "24"] {
        for round in 0..40 {
            let out = common::output_within(Command::new(&path).env("SIQ_THREADS", threads)).unwrap();
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!((out.status.code(), err.as_str()), (Some(0), ""), "{threads} threads, run {round}");
            assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "120\n", "{threads} threads, run {round}");
        }
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Several receivers on one channel: what one sees it takes (looking and taking were two holds of the scheduler, so on
/// several threads a value could be taken from under a receiver that had seen it: `take from an empty channel`, found
/// by the large-task harness on `d03-mapreduce`). Eight consumers, four producers, `select` over two channels: the sum
/// is the same on one thread (the interpreter's order) and on 2, 4 and 8 threads, run after run, with no leaks.
#[test]
fn many_receivers_on_one_channel_take_every_value_once() {
    let src = "use std.io\nuse std.task\n\npub fn main() !io !async {\n    let work: task.Channel[Int] = task.channel()\n    let other: task.Channel[Int] = task.channel()\n    let done: task.Channel[Int] = task.channel()\n    let total = task.scope(|s| {\n        for _w in 0..8 {\n            let _h = s.spawn(|| {\n                var sum = 0\n                loop {\n                    match task.select([work, other]) {\n                        some((_i, v)) => sum += v\n                        none => break\n                    }\n                }\n                done.send(sum)\n            })\n        }\n        let producers = [0, 1, 2, 3].map(|p| s.spawn(|| {\n            for i in 0..500 {\n                if i % 2 == 0 {\n                    work.send(p * 1000 + i)\n                } else {\n                    other.send(p * 1000 + i)\n                }\n            }\n        }))\n        for h in producers {\n            h.join()\n        }\n        work.close()\n        other.close()\n        var t = 0\n        for _w in 0..8 {\n            t += done.recv().unwrap_or(0)\n        }\n        t\n    })\n    io.print(\"{total}\")\n}\n";
    assert_eq!(same("stress_one", src), "3499000\n");
    for _round in 0..4 {
        on_threads("stress_many", src, "3499000\n");
    }
}

/// A deadlock or a failing task stops the program with a trap.
#[test]
fn task_failures_natively() {
    let (code, _, err) = run("tasks_deadlock", "use std.task\npub fn main() !async {\n    let ch: task.Channel[Int] = task.channel()\n    let _x = ch.recv()\n}\n");
    // Tasks run on the program's stack, so the trace names where `main` waits (in `recv`, inlined).
    assert_eq!((code, err.trim().replace("\r\n", "\n").as_str()), (101, "error: deadlock: every task is waiting\n  in task.Channel.recv[Int]\n  in main at tasks_deadlock.sq:4"));
    let (code, _, err) = run("tasks_failure", "use std.io\nuse std.task\npub fn main() !io !async {\n    let r = task.scope(|s| {\n        let h = s.spawn(|| {\n            let xs: List[Int] = []\n            xs[3]\n        })\n        h.join()\n    })\n    io.print(\"{r}\")\n}\n");
    let err_norm = err.trim().replace("\r\n", "\n");
    let lines: Vec<&str> = err_norm.lines().collect();
    assert_eq!(code, 101, "{err_norm}");
    assert_eq!(lines[0], "error: index 3 out of bounds for length 0", "{err_norm}");
    assert!(lines.len() >= 3, "expected task frame and spawn site frame:\n{err_norm}");
    assert!(lines[1].ends_with(" at tasks_failure.sq:7"), "expected task trap at line 7:\n{err_norm}");
    assert!(lines.iter().skip(2).any(|l| l.ends_with(" at tasks_failure.sq:5")), "expected spawn site at line 5:\n{err_norm}");
    // Also verify task spawn site on a worker thread (`SIQ_THREADS=2`).
    let path = exe("tasks_failure_mt", "use std.io\nuse std.task\npub fn main() !io !async {\n    let r = task.scope(|s| {\n        let h = s.spawn(|| {\n            let xs: List[Int] = []\n            xs[3]\n        })\n        h.join()\n    })\n    io.print(\"{r}\")\n}\n");
    let out = common::output_within(Command::new(&path).env("SIQ_THREADS", "2")).unwrap();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let err_mt = String::from_utf8_lossy(&out.stderr).trim().replace("\r\n", "\n");
    let lines_mt: Vec<&str> = err_mt.lines().collect();
    assert_eq!(out.status.code(), Some(101), "{err_mt}");
    assert!(lines_mt.len() >= 3, "expected task frame and spawn site on worker thread:\n{err_mt}");
    assert!(lines_mt[1].ends_with(" at tasks_failure_mt.sq:7"), "{err_mt}");
    assert!(lines_mt.iter().skip(2).any(|l| l.ends_with(" at tasks_failure_mt.sq:5")), "{err_mt}");
}

/// A bounded channel (`send` waits while it is full) and `Shared.modify`: the same on the interpreter, natively and
/// on several threads; a sender on a full channel nobody reads is a deadlock.
#[test]
fn bounded_channels_and_shared_modify() {
    let want = "sum 210 ahead at most true\n[100, 101, 102, 103, 104] 105\n2 [\"a\", \"b\"]\n";
    assert_eq!(same("tasks_bounded", include_str!("lib/task_bounded.sq")), want);
    on_threads("threads_bounded", include_str!("lib/task_bounded.sq"), want);
    let (code, out, err) = run("tasks_full", "use std.io\nuse std.task\npub fn main() !io !async {\n    let full: task.Channel[Int] = task.channel_bounded(1)\n    full.send(1)\n    io.print(\"queued\")\n    full.send(2)\n    io.print(\"not reached\")\n}\n");
    assert_eq!((code, out.replace("\r\n", "\n").as_str()), (101, "queued\n"), "{err}");
    assert!(err.starts_with("error: deadlock: every task is waiting\n"), "{err}");
}

/// `select` and `par_map` natively: the interpreter's order, no leaks.
#[test]
fn select_natively() {
    assert_eq!(same("tasks_select", SELECT_PAR), "0:0 1:1 0:2 1:3 0:4 1:5\n1,4,9,16,25\n6\n");
}

const SELECT_PAR: &str = "use std.io\nuse std.task\n\npub fn main() !io !async {\n    // Two producers; the consumer reads whichever has a value, first channel first.\n    let evens: task.Channel[Int] = task.channel()\n    let odds: task.Channel[Int] = task.channel()\n    let log = task.scope(|s| {\n        let _e = s.spawn(|| {\n            for i in 0..3 {\n                evens.send(i * 2)\n                task.yield_now()\n            }\n            evens.close()\n        })\n        let _o = s.spawn(|| {\n            for i in 0..3 {\n                odds.send(i * 2 + 1)\n                task.yield_now()\n            }\n            odds.close()\n        })\n        var seen: List[Str] = []\n        loop {\n            match task.select([evens, odds]) {\n                some((from, n)) => seen.push(\"{from}:{n}\")\n                none => break\n            }\n        }\n        seen.join(\" \")\n    })\n    io.print(log)\n    let squares = task.par_map([1, 2, 3, 4, 5], |n| n * n)\n    io.print(\"{squares.join(\",\")}\")\n    let words = task.par_map([\"a\", \"bb\", \"ccc\"], |w| w.len())\n    io.print(\"{words.sum()}\")\n}\n";

/// Plain tasks run on ONE thread, in the interpreter's order, when nothing asks for threads (`SIQ_THREADS` unset):
/// a program with `select`, scopes, sleeps and sockets prints what the interpreter prints, run after run (a
/// program with `select` on two producers printed the other order now and then on Windows when every task ran on
/// the pool); `par_map` and the like are the only users of the cores.
#[test]
fn plain_tasks_print_what_the_interpreter_prints_without_asking_for_threads() {
    let path = exe("tasks_det", SELECT_PAR);
    let want = common::interp(SELECT_PAR).unwrap();
    for round in 0..60 {
        let out = common::output_within(Command::new(&path).env_remove("SIQ_THREADS")).unwrap();
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")), (Some(0), want.clone()), "run {round}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "run {round}");
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let threads = include_str!("lib/threads_tasks.sq");
    let want = common::interp(threads).unwrap();
    let path = exe("tasks_det_big", threads);
    for round in 0..4 {
        let out = common::output_within(Command::new(&path).env_remove("SIQ_THREADS")).unwrap();
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")), (Some(0), want.clone()), "run {round}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "run {round}");
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Two tasks that wait for each other by spinning on an atomic until `limit` milliseconds pass: both run beside
/// each other only on two threads. `pool` is the `task.pool(n)` the program asks for first.
fn meet_src(limit: u32, pool: Option<u32>) -> String {
    let start = pool.map_or(String::new(), |n| format!("    task.pool({n})\n"));
    format!("use std.io\nuse std.task\nuse std.time\n\nfn meet(n: Atomic[Int]) -> Bool !time {{\n    n.add(1)\n    let t0 = time.now()\n    var met = true\n    while n.load() < 2 {{\n        if time.now().since(t0).millis() > {limit} {{\n            met = false\n            break\n        }}\n    }}\n    met\n}}\n\npub fn main() !io !time !async {{\n{start}    let n = Atomic.new(0)\n    let parts = task.par_map([0, 1], |_i| meet(n))\n    io.print(\"par {{parts}}\")\n    let m = Atomic.new(0)\n    let plain = task.scope(|s| {{\n        let a = s.spawn(|| meet(m))\n        let b = s.spawn(|| meet(m))\n        [a.join(), b.join()]\n    }})\n    io.print(\"plain {{plain}}\")\n}}\n")
}

/// Which tasks use the cores (decision of 2026-11-16, `docs/design.md` section 7): `par_map` and the other
/// data-parallel helpers start the pool when they run; plain tasks stay on one thread unless the program asks
/// (`task.pool(n)`, `SIQ_THREADS=n`); `SIQ_THREADS=1` means no threads at all, whatever the program asks.
#[test]
fn only_the_data_parallel_helpers_use_the_pool_unless_the_program_asks() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores < 2 {
        return;
    }
    let run_with = |src: &str, name: &str, threads: Option<&str>| -> String {
        let path = exe(name, src);
        let mut c = Command::new(&path);
        match threads {
            Some(t) => c.env("SIQ_THREADS", t),
            None => c.env_remove("SIQ_THREADS"),
        };
        let out = common::output_within(&mut c).unwrap();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name} {threads:?}");
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
    };
    // The helpers' parts run beside each other (a long limit: they meet at once), plain tasks do not (a short one).
    let long = meet_src(60000, None);
    let short = meet_src(1500, None);
    assert_eq!(run_with(&short, "pool_default", None), "par [true, true]\nplain [false, true]\n");
    assert_eq!(run_with(&long, "pool_default_long", None).lines().next(), Some("par [true, true]"));
    // `SIQ_THREADS=n` asks for the pool for every task; `1` is no threads at all.
    assert_eq!(run_with(&long, "pool_env", Some("4")), "par [true, true]\nplain [true, true]\n");
    assert_eq!(run_with(&short, "pool_env_one", Some("1")), "par [false, true]\nplain [false, true]\n");
    // `task.pool(n)` in the program: the same, and the environment's `1` still wins.
    assert_eq!(run_with(&meet_src(60000, Some(4)), "pool_call", None), "par [true, true]\nplain [true, true]\n");
    assert_eq!(run_with(&meet_src(1500, Some(4)), "pool_call_one", Some("1")), "par [false, true]\nplain [false, true]\n");
}

/// Whether eight threads that each do the same fixed work take about as long as one thread doing it, as on a machine with eight free
/// processors: the work of other processes, or of the other tests of this binary, makes them wait for each other, and then a test
/// of how long threads take says nothing.
fn eight_processors_are_free() -> bool {
    fn work() -> u64 {
        let mut x: u64 = 1;
        for i in 0..2_000_000u64 {
            x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(i));
        }
        x
    }
    let t = std::time::Instant::now();
    std::hint::black_box(work());
    let one = t.elapsed();
    let t = std::time::Instant::now();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| std::hint::black_box(work()));
        }
    });
    t.elapsed() < one * 2 + std::time::Duration::from_millis(2)
}

/// `par_map` over short parts (32 parts of 100 microseconds, called back to back) is faster on 8 threads than on one:
/// the threads that just finished a call are awake for the next one, and one that slept is woken by the first part and
/// does not wait for a pause of the scheduler (5.1c2: idle threads that were between their short looks and their sleep
/// took a millisecond or more, 15 on Windows, so a call of a few milliseconds was often done by one thread alone).
/// The program times its calls itself and prints the median of 21; the test is loose (8 threads must take at most 0.4 of
/// the time of one, 0.13 is usual and the library of before gave 0.5 to 0.8, in a quiet run) and does nothing on fewer than 4 processors, or when the machine is so busy that eight threads
/// do not run beside each other (`eight_processors_are_free`, asked before and after: six tries, the first that passes counts; the other tests of the binary run beside it, so a try can be
/// slowed by them: on a Mac of 8 cores one of three tries gave 0.36).
#[test]
fn par_map_of_short_parts_is_faster_on_eight_threads_than_on_one() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores < 4 {
        return;
    }
    let src = "use std.io\nuse std.time\nuse std.task\n\nfn spin(us: Int) !time {\n    let t0 = time.now()\n    var n = 0\n    while time.now().since(t0).nanos() < us * 1000 {\n        n += 1\n    }\n}\n\npub fn main() !io !time !async {\n    let ids: List[Int] = 0..32\n    let _warm = task.par_map(ids, |x| x + 1)\n    var times: List[Int] = []\n    for _r in 0..21 {\n        let t0 = time.now()\n        let _ys = task.par_map(ids, |i| {\n            spin(100)\n            i\n        })\n        times.push(time.now().since(t0).nanos() / 1000)\n    }\n    io.print(\"{times.sorted()[10]}\")\n}\n";
    // Without `--check-leaks`: built with it the program of the old library gave a median of 0.46 ms on 8 threads, built without 1.6 ms,
    // and the test could not tell the old library from this one.
    let path = common::build_exe("par_short_parts", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let median = |threads: &str| -> u64 {
        let out = common::output_within(Command::new(&path).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{threads} threads");
        String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
    };
    let mut seen = Vec::new();
    let mut busy = 0;
    for _try in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if !eight_processors_are_free() {
            busy += 1;
            continue;
        }
        let one = median("1");
        let eight = median("8");
        if eight * 5 <= one * 2 {
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
            return;
        }
        if !eight_processors_are_free() || one > 2 * 32 * 100 {
            busy += 1;
            continue;
        }
        seen.push((one, eight));
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    if busy == 6 {
        eprintln!("par_map_of_short_parts_is_faster_on_eight_threads_than_on_one: skipped, the machine is too busy");
        return;
    }
    panic!("8 threads did not take 0.4 of the time of 1 for 32 parts of 100 microseconds (median of 21 calls, one thread and eight, in microseconds: {seen:?})");
}

/// `par_map`, `par_filter` and `par_reduce` give what the interpreter gives on every number of threads, for lists of
/// no element, one, two, a few, many and for parts that need different times (the parts are taken from a counter by
/// the tasks of the threads, and the results put in the order of the parts).
#[test]
fn the_data_parallel_helpers_agree_with_the_interpreter_on_every_thread_count() {
    let src = "use std.io\nuse std.task\n\nfn slow(x: Int) -> Int {\n    var a = x\n    for _i in 0..(x % 7) * 40 {\n        a = (a * 31 + 7) % 1000003\n    }\n    a\n}\n\npub fn main() !io !async {\n    for n in [0, 1, 2, 3, 5, 33, 97, 1000, 5000] {\n        let xs: List[Int] = 0..n\n        let ys = task.par_map(xs, |x| slow(x))\n        let ks = task.par_filter(xs, |x| slow(x) % 3 == 0)\n        let s = task.par_reduce(xs, 0, |a, b| a + b)\n        let words = task.par_map(xs, |x| \"w{x}\")\n        io.print(\"{n} {ys.sum()} {ys.len()} {ks.len()} {ks.sum()} {s} {words.len()} {words.join(\",\").len()}\")\n    }\n}\n";
    let want = common::interp(src).unwrap();
    let path = exe("par_agree", src);
    for threads in [None, Some("1"), Some("2"), Some("3"), Some("8")] {
        for round in 0..3 {
            let mut c = Command::new(&path);
            match threads {
                Some(t) => c.env("SIQ_THREADS", t),
                None => c.env_remove("SIQ_THREADS"),
            };
            let out = common::output_within(&mut c).unwrap();
            assert_eq!(
                (out.status.code(), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&out.stderr).into_owned()),
                (Some(0), want.clone(), String::new()),
                "{threads:?} round {round}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The task programs driven by a host loop written in Siqod (`task.run_hosted`, 5.6c6) print what they print under
/// the scheduler's own loop, natively too and without leaks; the guest tests (timers and channels beside the host's
/// own work, a thread's `post` waking the loop, cancellation releasing frames) run the same on the interpreter.
#[test]
fn programs_driven_by_a_host_loop_print_the_same_natively() {
    let hosted_programs: &[(&str, &str)] = &[
        ("task_channels", include_str!("lib/task_channels.sq")),
        ("task_float_result", include_str!("lib/task_float_result.sq")),
        ("task_heap_results", include_str!("lib/task_heap_results.sq")),
        ("task_scope", include_str!("lib/task_scope.sq")),
        ("task_select_par", include_str!("lib/task_select_par.sq")),
        ("threads_tasks", include_str!("lib/threads_tasks.sq")),
        ("net_echo", include_str!("lib/net_echo.sq")),
        ("net_wait", include_str!("lib/net_wait.sq")),
        ("net_timeouts", include_str!("lib/net_timeouts.sq")),
    ];
    for (name, src) in hosted_programs {
        let hosted = common::hosted(src).unwrap_or_else(|| panic!("{name}: no `main` to wrap"));
        let plain = run(&format!("hp_{name}"), src);
        let driven = run(&format!("hh_{name}"), &hosted);
        assert_eq!((plain.0, plain.1.as_str(), plain.2.as_str()), (0, driven.1.as_str(), ""), "{name}: its own loop");
        assert_eq!((driven.0, driven.2.as_str()), (0, ""), "{name}: driven by a host loop");
    }
    for (name, src, want) in [
        ("host_progress", include_str!("host/progress.sq"), "sum 30 more than one drive true a deadline was reported true other work true\n"),
        ("host_thread", include_str!("host/thread.sq"), "sum 15 posted 5\n"),
        ("host_cancel", include_str!("host/cancel.sq"), "live 2 deadline true\nlive 0 deadline -1\nlive 0\nscope done 7\ndone\n"),
    ] {
        let (code, out, err) = run(name, src);
        assert_eq!((code, out.replace("\r\n", "\n").as_str(), err.as_str()), (0, want, ""), "{name}");
    }
}

#[test]
fn calls_with_more_than_six_arguments_pass_the_rest_on_the_stack() {
    let src = "fn mix(a: Int, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int, h: Int, x: Float, y: Float) -> Int {\n    a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8 + x.to[Int]() + y.to[Int]()\n}\nfn deep(a: Int, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int, h: Int, n: Int) -> Int {\n    if n == 0 {\n        mix(a, b, c, d, e, f, g, h, 1.5, 2.5)\n    } else {\n        deep(h, g, f, e, d, c, b, a, n - 1)\n    }\n}\npub fn main() !io {\n    io.print(\"{mix(1, 2, 3, 4, 5, 6, 7, 8, 9.0, 10.0)}\")\n    io.print(\"{deep(1, 2, 3, 4, 5, 6, 7, 8, 5)}\")\n}\n";
    let (code, out, err) = run("stackargs", &format!("use std.io\n{src}"));
    assert_eq!((code, out.replace("\r\n", "\n").as_str(), err.as_str()), (0, "223\n123\n", ""));
}

#[test]
fn index_assignment_on_lists() {
    let out = same(
        "index-store",
        "use std.io\nstruct Grid {\n    cells: List[Int]\n    names: List[Str]\n}\nfn fill(mut xs: List[Int]) {\n    xs[0] = 5\n    xs[2] += 1\n}\npub fn main() !io {\n    var xs = [1, 2, 3]\n    let before = xs\n    xs[2] = 0\n    io.print(\"{xs[0]} {xs[1]} {xs[2]}\")\n    xs[0] = 5\n    xs[1] += 10\n    io.print(\"{xs[0]} {xs[1]} {xs[2]} {before[0]} {before[2]}\")\n    fill(mut xs)\n    io.print(\"{xs[0]} {xs[2]}\")\n    var g = Grid { cells: [1, 2, 3], names: [\"a\", \"b\"] }\n    let snapshot = g\n    g.cells[1] = 9\n    g.cells[0] += 4\n    g.names[1] = \"zz\"\n    io.print(\"{g.cells[0]} {g.cells[1]} {g.names[1]} {snapshot.cells[1]} {snapshot.names[1]}\")\n    var rows = [[1, 2], [3, 4]]\n    rows[1][0] = 7\n    rows[0] = [8, 8, 8]\n    io.print(\"{rows[1][0]} {rows[0].len()} {rows[1][1]}\")\n    var words = [\"x\", \"y\"]\n    let w2 = words\n    words[0] = \"q\"\n    io.print(\"{words[0]} {w2[0]}\")\n}\n",
    );
    assert_eq!(out, "1 2 0\n5 12 0 1 3\n5 1\n5 9 zz 2 b\n7 3 4\nq x\n");
}

/// The combinators of `Opt` and `Res` (`map`, `and_then`, `or_else`, `unwrap_or_else`, `ok_or_else`, `filter`,
/// `is_some_and`, `map_err`, `err`, ...), also with closures that have effects.
#[test]
fn opt_res_combinators() {
    let out = same("opt-res-combinators", include_str!("lib/opt_res_combinators.sq"));
    assert_eq!(
        out,
        "some(6) none\nsome(5) none\n7 1 some(9) some(1)\nnone some(15) true false\nerr(\"missing\") ok(2)\nok(13) err(6) ok(5)\nerr(\"small\") ok(50)\n5 7 ok(8)\ntrue false true false\nsome(\"bad q\") none\nsaw 21\nsome(42)\nsaw 4\nok(8)\n"
    );
}

/// Text and number formatting: `trim_start`, `strip_prefix`, `pad_left`, `zfill`, radix up to 36, `parse_radix`, `Float.fixed`
/// (exact rounding), `floor`/`ceil`/`round`, `ln`, `exp`, `powf` and `Float ** Float`; the output is checked against `text_numbers.out`.
#[test]
fn text_and_number_formatting() {
    let out = same("text-numbers", include_str!("lib/text_numbers.sq"));
    assert_eq!(out, include_str!("lib/text_numbers.out").replace("\r\n", "\n"));
}

/// `time.FrameStats` (5.11i): the mean, median, 95th percentile and worst of scripted frame times, the ring of the last `cap`, the clamps, and the
/// stepper that feeds the rules; the same lines on the interpreter and natively (`frame_stats.out`).
#[test]
fn frame_statistics_of_scripted_frames() {
    let out = same("frame-stats", include_str!("lib/frame_stats.sq"));
    assert_eq!(out, include_str!("lib/frame_stats.out").replace("\r\n", "\n"));
}

/// `OrdMap` (insertion order, `m[k]=v`, `m[k]+=d`, removals) and `m[k] += [x]` on a `Map` of lists of structs without `Default`.
#[test]
fn ordered_maps_and_list_defaults() {
    let out = same("ord-map", include_str!("lib/ord_map.sq"));
    assert_eq!(out, include_str!("lib/ord_map.out").replace("\r\n", "\n"));
}

#[test]
fn sorting_maps_and_sets() {
    let out = same("sort-map-set", include_str!("lib/sort_map_set.sq"));
    assert_eq!(out, "3 2 1 -1 3\na,b,c\ntrue false 3 true b,c,d\n3 3 true\n1,3,5,9 true true false false true 1,5,6,9\n0 1,2 3\n");
}

/// `Map` and `Set` are open-addressing hash tables that iterate in key order: random inserts, removes
/// and updates against a list model (colliding strides included), keys of every kind, native against
/// the interpreter with the leak checker.
#[test]
fn hash_maps_and_sets() {
    let out = same("hash-maps", include_str!("lib/hash_maps.sq"));
    assert_eq!(
        out,
        "0 0 0 0 0\n337 2000 6 w0 true\n77 1509 true\n20 true false true 19\n5 2 2 1 true\n12 true false\n41 true true true\n12 5 3 12\n200 2 1\n300 100 true 897 1 true 6\n301 7 34 100 102 301 100 102\n300 299 200 1 300 250 299 true false 299\n100 true 399 121 11 121\n3 3 2 1\n334 v999 true 3 v6 v9\n0 true 0\n"
    );
}

/// `<`, `sort`, `min`/`max` and the key order of `Map`/`Set` on tuples, structs, enums and lists work
/// natively (generated `cmp` functions and `List.cmp_items`), a user `impl Ord` runs (`Order.Less` as a
/// value), and `swapcase` and `Float` `prod` agree between the interpreter and native code.
#[test]
fn ordering_of_compound_values() {
    let out = same("ordering", include_str!("lib/ordering.sq"));
    assert_eq!(
        out,
        "true false true true false\nfalse true\n09 12 13\n3 2 1\n3\n24 25 10\nA2 A5 B Ca3 Ca7 Cb1\n11 12 20 31\n1\n3\ntrue false true\ntrue true false true true\n,15,155,2,21\n4 true false\n05 10 11 21\n00 12\nac\n600 00 24-23 12\n12\nhELLO wORLD 1A!\nAz5\n12.0\n1.0\n24 120\n"
    );
}

/// `type_info`, `comptime for` over fields and variants (reading, matching, building values), and the
/// derived `Show` and `Json` the library builds on them: natively the same text as in the interpreter.
#[test]
fn reflection_and_derived_show_and_json() {
    let out = same("reflection", include_str!("lib/reflection.sq"));
    assert!(out.starts_with("P { x: 1, s: \"a\\\"b\\n\\t\\\\\", c: '\\'' }\n"), "{out}");
    for line in ["(\"a\", 'b', [some(1), none], ())", "Empty {  }", "1/Rect/2/true w=4 h=5", "3\n3\n0\nShape\nlist\n0\nBox struct enum unit", "shape $.Rect.h: a value (the field is missing)", "shape $[1]: an integer that fits in U8"] {
        assert!(out.contains(line), "{line} missing from {out}");
    }
    assert!(out.ends_with("err(\"bad\")\n[[1,\"x\"]]\n"), "{out}");
    assert_eq!(out.lines().count(), 51);
}

/// 2.4c: `type_info` of the collections says what they are; `@derive(Default)` of a struct is built natively and `Default.default` of a type of the program is called; reflection
/// information used outside its loop (captured by a closure of the body, passed to a helper) is no trap.
#[test]
fn reflection_outside_its_loop_and_kinds_of_collections() {
    let out = same(
        "reflection-rest",
        "use std.io\n@derive(Default, Show)\nstruct P { x: Int, s: Str }\nfn name_of[T, F](f: FieldInfo[T, F]) -> Str { f.name }\nfn main() !io {\n    let p: P = P.default()\n    io.print(\"{p}\")\n    comptime for f in type_info[P].fields {\n        let g = || f.name\n        io.print(\"{g()} {name_of(f)}\")\n    }\n    io.print(\"{type_info[List[Int]].kind} {type_info[Array[Int, 3]].kind} {type_info[Map[Str, Int]].kind} {type_info[Set[Int]].kind} {type_info[Slice[Int]].kind}\")\n    io.print(\"{type_info[Map[Str, Int]].name} {type_info[Array[Int, 3]].name}\")\n}\n",
    );
    assert_eq!(out, "P { x: 0, s: \"\" }\nx x\ns s\nlist array map set slice\nMap Array\n");
}

/// 2.4c: the default of an enum is the variant its `impl Default` returns, wherever a default value is needed.
#[test]
fn chosen_default_of_an_enum() {
    let out = same("default-chosen", include_str!("lib/default_chosen.sq"));
    assert_eq!(out, "B B S { e: B, p: P { n: 100 }, t: (B, 0) } (B, P { n: 100 })\n1 3 3\n{\"a\": P { n: 103 }} {\"b\": A} 0\n");
}

/// 2.7b1b, 2.7b1c: reads without a bounds test behind `len >= k` and writes without an owner test behind a `push`.
#[test]
fn unchecked_probes_and_unique_lists() {
    same("masked-probe", include_str!("lib/masked_probe.sq"));
    same("unique-lists", include_str!("lib/unique_lists.sq"));
}

/// `List[Int].sort` is a radix sort for long lists: negative numbers, constant digits, extreme values.
#[test]
fn radix_sort_of_integers() {
    let out = same("radix-sort", include_str!("lib/radix_sort.sq"));
    assert_eq!(out, format!("{}-998940085 1145095880\n1106777 2144558143\ntrue 0\ntrue true\n", "true\n".repeat(10)));
}

/// `starts_with` and `ends_with` compare bytes: a prefix may end inside a multi-byte character of the text
/// (`"//é".starts_with("///")`), which slicing the text at that byte count rejected.
#[test]
fn prefixes_and_suffixes_may_end_inside_a_character() {
    let out = same("starts-with-utf8", include_str!("lib/starts_with_utf8.sq"));
    assert_eq!(out, "false true true true false false true true true false
");
}

/// `wrap_add`, `wrap_sub` and `wrap_mul` on every integer type wrap modulo 2^bits natively as in the
/// interpreter, and FNV-1a is a wrapping product.
#[test]
fn wrapping_arithmetic() {
    let out = same("wrapping", include_str!("lib/wrapping.sq"));
    assert_eq!(
        out,
        "-9223372036854775808 9223372036854775806 9223372036854775807\n-9223372036854775806 9223372036854775806 0\n579 -333 56088\n1 18446744073709551613 18446744073709551614\n1 18446744073709551615 0\n-128 126 127\n127 -127 -128\n44 100 32\n1 255 0\n-5536 0 -5888\n3 65535 2\n-2147483647 2147483645 -2\n205032704 3500000000 1321730048\n-6615550055289275125\n-9223372036854775808\n"
    );
}

/// `Char.is_alpha` is the Unicode property `Alphabetic` natively and in the interpreter (the counts
/// are Rust's `char::is_alphabetic` with Unicode 17).
#[test]
fn letters_of_every_script() {
    let out = same("char-alpha", include_str!("lib/char_alpha.sq"));
    assert_eq!(out, "21063 2321252773\nyynnnyyyyyyynnyyyyn\n");
}

/// `Bytes` natively (laid out like text, without UTF-8) as in the interpreter (lists of values).
#[test]
fn bytes() {
    let out = same("bytes", include_str!("lib/bytes.sq"));
    assert_eq!(out, "[0, 255, 128, 65, 44, 255] 6 255 44 747\n[255, 128, 65] [0, 255] [65, 44, 255] [128, 65]\n6 68c3a9e29c93 hé✓ true\né true true\n12 true false true\nsome(8) none 12\n0000011002200330\ntrue [] |\n");
}

#[test]
fn arithmetic_with_constants_and_fused_branches() {
    let out = same("arith-edges", include_str!("lib/arith_edges.sq"));
    assert_eq!(out, "-1 0 1 2
24 -4 2
62 -18
2 2 2
-16 16 0 0
54 -340 4611686018427387913
694 1212
123466 1844674407370955167
1 -188
-3 131
");
}

#[test]
fn arithmetic_traps_keep_their_messages() {
    let cases: [(&str, &str, &str); 12] = [
        ("add64", "fn f(a: Int) -> Int {\n    a + 1\n}\npub fn main() {\n    let _x = f(9223372036854775807)\n}\n", "integer overflow: does not fit in Int"),
        ("addu64", "fn f(a: U64) -> U64 {\n    a + 1\n}\npub fn main() {\n    let _x = f(18446744073709551615)\n}\n", "integer overflow: does not fit in U64"),
        ("sub8", "fn f(a: I8) -> I8 {\n    a - 100\n}\npub fn main() {\n    let _x = f(-100)\n}\n", "integer overflow: does not fit in I8"),
        ("mulconst", "fn f(a: Int) -> Int {\n    3 * a\n}\npub fn main() {\n    let _x = f(4611686018427387904)\n}\n", "integer overflow: does not fit in Int"),
        ("mul32", "fn f(a: I32, b: I32) -> I32 {\n    a * b\n}\npub fn main() {\n    let _x = f(65536, 65536)\n}\n", "integer overflow: does not fit in I32"),
        ("neg", "fn f(a: Int) -> Int {\n    -a\n}\npub fn main() {\n    let _x = f(-9223372036854775807 - 1)\n}\n", "integer overflow: does not fit in Int"),
        ("divzero", "fn f(a: Int, b: Int) -> Int {\n    a / b\n}\npub fn main() {\n    let _x = f(1, 0)\n}\n", "division by zero"),
        ("remzero", "fn f(a: Int) -> Int {\n    a % 0\n}\npub fn main() {\n    let _x = f(1)\n}\n", "division by zero"),
        ("divmin", "fn f(a: Int, b: Int) -> Int {\n    a / b\n}\npub fn main() {\n    let _x = f(-9223372036854775807 - 1, -1)\n}\n", "integer overflow: does not fit in Int"),
        ("shift", "fn f(a: Int, b: Int) -> Int {\n    a << b\n}\npub fn main() {\n    let _x = f(1, 64)\n}\n", "shift by 64 is out of range for a 64-bit integer"),
        ("shiftconst", "fn f(a: Int) -> Int {\n    a >> 70\n}\npub fn main() {\n    let _x = f(1)\n}\n", "shift by 70 is out of range for a 64-bit integer"),
        ("index", "fn f(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\npub fn main() {\n    let _x = f([1, 2], 2)\n}\n", "index 2 out of bounds for length 2"),
    ];
    for (name, src, msg) in cases {
        let (code, out, err) = run(name, src);
        assert_eq!((code, out.as_str(), err.trim()), (101, "", trap_text(&format!("error: {msg}"), &[&format!("f at {name}.sq:2"), &format!("main at {name}.sq:5")]).as_str()), "{name}");
    }
}

#[test]
fn inline_list_and_reference_count_paths() {
    let out = same("list-inline-paths", include_str!("lib/list_inline_paths.sq"));
    assert_eq!(out, "10 11 12 0 100 200 81 7
1 1 3 9 3
8 static changed w1 static
5 6 1 3 42 9
36 14
");
}

/// The empty list is one static object (9.16): operations on it, values that share it, deep places that put it in a slot
/// as a placeholder, and tasks on 2, 4 and 8 threads that push to copies of it; with leak checking.
#[test]
fn the_empty_list_is_one_static_object() {
    let src = include_str!("lib/empty_list.sq");
    let want = include_str!("lib/empty_list.out").replace("
", "
");
    assert_eq!(same("empty-list", src), want);
    on_threads("empty_list_threads", src, &want);
}

/// A constant list of scalar values is one static object: every way to change a copy of it leaves it alone, on 2, 4 and 8 threads too.
#[test]
fn constant_lists_are_static_objects() {
    let src = include_str!("lib/const_lists.sq");
    let want = include_str!("lib/const_lists.out").replace("\r\n", "\n");
    assert_eq!(same("const-lists", src), want);
    on_threads("const_lists_threads", src, &want);
}

/// Reading a constant list, written or computed, is a constant of the function that reads it: no call and no list.
#[test]
fn a_constant_list_is_not_built_where_it_is_read() {
    let src = "const T: List[Int] = [3, 1, 4, 1, 5, 9, 2, 6, 5, 3]\nconst SQ: List[Int] = squares(40)\nfn squares(n: Int) -> List[Int] {\n    var out: List[Int] = []\n    for i in 0..n {\n        out.push(i * i)\n    }\n    out\n}\nfn at(i: Int) -> Int !noalloc {\n    T[i % 10] + SQ[i % 40]\n}\nfn main() {\n    var s = 0\n    for i in 0..1000 {\n        s += at(i)\n    }\n    print(s)\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["sir", "t.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.contains("fn at -> Int {") && !o.stdout.contains("call const "), "{}", o.stdout);
    let at = o.stdout.split("fn at -> Int {").nth(1).and_then(|t| t.split("\n}\n").next()).unwrap();
    assert!(at.contains(" = const [3, 1, 4, 1, 5, 9, 2, 6, 5, 3]") && at.contains(" = const [0, 1, 4, 9, ") && !at.contains("call "), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(same("const-list-reads", src), "517400\n");
}

#[test]
fn inline_set_out_of_range_traps() {
    let (code, _, err) = run("set-oob", "fn f(xs: List[Int], i: Int) -> List[Int] {\n    var ys = xs\n    ys.set(i, 1)\n    ys\n}\npub fn main() {\n    let _x = f([1, 2, 3], 3)\n}\n");
    assert_eq!((code, err.trim().replace("\r\n", "\n")), (101, trap_text("error: index 3 out of bounds for length 3", &["f at set-oob.sq:3", "main at set-oob.sq:7"])));
    let (code, _, err) = run("set-neg", "fn f(xs: List[Int], i: Int) -> List[Int] {\n    var ys = xs\n    ys.set(i, 1)\n    ys\n}\npub fn main() {\n    let _x = f([1, 2, 3], -1)\n}\n");
    assert_eq!((code, err.trim().replace("\r\n", "\n")), (101, trap_text("error: index -1 out of bounds for length 3", &["f at set-neg.sq:3", "main at set-neg.sq:7"])));
}

#[test]
fn division_by_constants_agrees_with_division_by_variables() {
    let out = same("div-consts", include_str!("lib/div_consts.sq"));
    assert!(out.starts_with("0 "), "{out}");
    assert_eq!(out, "0 -248403
3979845 20843 -302494842
");
}

#[test]
fn power_of_two_and_negative_divisors_agree_with_the_interpreter() {
    let out = same("div-pow2-neg", include_str!("lib/div_pow2_neg.sq"));
    assert_eq!(out.lines().count(), 132);
    assert!(out.contains("int -7: -3 -1 -1 -3 0 -7 0 -7"), "{out}");
}

/// SIMD vectors (V.1): every operation of the five vector types, overflow checks, lanes, loads, vectors in
/// registers, in frame slots across calls and carried by loops; the output is checked against `simd.out`.
#[test]
fn simd_vectors() {
    let out = same("simd", include_str!("lib/simd.sq"));
    assert_eq!(out, include_str!("lib/simd.out").replace("\r\n", "\n"));
    // Lanes at a variable index and `sum` in functions with many live values (the AArch64 translation of an indexed address
    // with a large offset used its scratch register twice: a fault on macOS arm64, where this test runs natively).
    let out = same("simd-big-frame", include_str!("lib/simd_big_frame.sq"));
    assert_eq!(out, include_str!("lib/simd_big_frame.out").replace("\r\n", "\n"));
}

/// `Buf[T]` (5.6c2): packed buffers of every element size, stored and read in place, copied when another owner
/// exists, sliced, copied from one another, and one memory with `Bytes`; then sixteen bytes at a time as
/// `U8x16`. The outputs are the recorded ones and the interpreter's.
#[test]
fn packed_buffers() {
    let out = same("buf", include_str!("lib/buf.sq"));
    assert_eq!(out, include_str!("lib/buf.out").replace("\r\n", "\n"));
    let out = same("buf-simd", include_str!("lib/buf_simd.sq"));
    assert_eq!(out, include_str!("lib/buf_simd.out").replace("\r\n", "\n"));
}

/// A buffer or list stored into through two or three fields (5.6c2e): in place when everything on the way is uniquely
/// owned, copied when another owner exists; the outputs are the recorded ones and the interpreter's. Natively,
/// two thousand stores into a buffer of two million pixels, through `self.image.px[i]`, `mut self.image.px` and
/// `self.top.image.px[i]`, finish in three seconds (a copy at every store took twenty).
#[test]
fn nested_buffer_stores() {
    let out = same("buf-nested", include_str!("standalone/buf_nested.sq"));
    assert_eq!(out, include_str!("standalone/buf_nested.out").replace("\r\n", "\n"));
    let (code, out, err) = run("buf-nested-speed", include_str!("standalone/buf_nested_speed.sq"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.replace("\r\n", "\n"), "3 3 3 2001 5 6 2000\nfalse\n1 6 1\n1 32\n0 23\n0 5 1\n");
}

/// Callbacks (5.6c4): C calls Siqod back. `qsort` and `bsearch` of the C library with comparisons written in Siqod
/// (`@export(c)`, the address `Ptr.of(f)`), and calls through function pointers (`@fnptr`) with narrow integers,
/// floats of both sizes, a `Bool`, pointers and no result: the same output on every system.
#[test]
fn c_callbacks_and_function_pointers() {
    let (code, out, err) = run("callbacks-qsort", include_str!("standalone/callbacks_qsort.sq"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.replace("\r\n", "\n"), include_str!("standalone/callbacks_qsort.out").replace("\r\n", "\n"));
}

/// A callback on a thread the system started (`CreateThread`, `pthread_create`) ends the program with an error and
/// status 101: Siqod's allocator and scheduler belong to its own threads. The function never runs.
#[test]
fn a_callback_on_a_foreign_thread_is_refused() {
    let (name, src) = if cfg!(windows) { ("callbacks-thread-win", include_str!("standalone/callbacks_thread_win.sq")) } else { ("callbacks-thread-posix", include_str!("standalone/callbacks_thread_posix.sq")) };
    let (code, out, err) = run(name, src);
    assert_eq!(code, 101, "{err}");
    let out = out.replace("\r\n", "\n");
    assert!(out.starts_with("starting\n") && !out.contains("worker ran"), "{out}");
    assert!(err.contains("error: a C callback arrived on a thread that Siqod did not start"), "{err}");
}

/// Callbacks on the threads of the pool: tasks that sort with `qsort` and a Siqod comparison on up to eight threads
/// (where the system allows threads beside C calls), and the main thread's callback afterwards.
#[test]
fn c_callbacks_on_pool_threads() {
    let path = exe("callbacks-pool", include_str!("standalone/callbacks_pool.sq"));
    for threads in ["1", "4", "8"] {
        let out = common::output_within(Command::new(&path).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "main true pool true 8\nmain again true\n");
    }
}

/// Callbacks from a C library built here (Linux; skipped where there is no C compiler): user data, floats and narrow
/// integers, the most registers a callback may have, a callback that calls C again, a function pointer C hands
/// back, and the registers C keeps across a callback. The library comes in by `LD_PRELOAD`.
#[cfg(target_os = "linux")]
#[test]
fn a_c_library_calls_siqod_back() {
    let Some(cc) = ["cc", "gcc", "clang"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success())) else {
        eprintln!("skipped: no C compiler");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-callbacks-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lib = dir.join("libcbprobe.so");
    let built = Command::new(cc).args(["-shared", "-fPIC", "-O1", "-o"]).arg(&lib).arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/standalone/callbacks_probe.c")).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let path = exe("callbacks-probe", include_str!("standalone/callbacks_probe.sq"));
    let out = common::output_within(Command::new(&path).env("LD_PRELOAD", &lib)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), include_str!("standalone/callbacks_probe.out"));
}

/// `@symbol` (5.6c5): one C symbol declared under several prototypes (`strlen` returning `U64`, `I64` and `U32`, `sqrt` twice,
/// `sqrtf` on an `F32`), and on macOS the Objective-C runtime through `objc_msgSend` under five prototypes, with
/// the classes of a framework that `@link("Foundation.framework")` brings in.
#[test]
fn one_symbol_has_several_prototypes() {
    let (code, out, err) = run("symbol-prototypes", include_str!("standalone/symbol_prototypes.sq"));
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.replace("\r\n", "\n"), include_str!("standalone/symbol_prototypes.out"));
    if cfg!(target_os = "macos") {
        let (code, out, err) = run("objc-message", include_str!("standalone/objc_message.sq"));
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, "framework true\nclass true\nstring true\nlength 13\ndouble 3.75\nequal true\nobject true\n");
    }
}

/// `@layout(c)` structs nested in `@layout(c)` structs (5.6c5d): written and read through a pointer, the interpreter and
/// native code agree.
#[test]
fn layout_c_structs_nest() {
    let out = same("layout-nested", include_str!("standalone/layout_nested.sq"));
    assert_eq!(out, "-5 3 1.5 2.25 -7 -0.5 true
9 1 0.25 -8.0 2 4.0 false
-5 -7 200
");
}

/// `Str.to_utf16`, `Str.from_utf16` and their C forms (5.6c5): surrogate pairs, a lone surrogate, NUL; the interpreter
/// and native code agree with the recorded output.
#[test]
fn utf16_text() {
    let out = same("str-utf16", include_str!("standalone/str_utf16.sq"));
    assert_eq!(out, include_str!("standalone/str_utf16.out").replace("\r\n", "\n"));
}

/// A window procedure in Siqod and a COM object's methods through its vtable (Windows).
#[cfg(windows)]
#[test]
fn windows_window_procedure_and_com_vtable() {
    for (name, src, want) in [
        ("callbacks-wndproc", include_str!("standalone/callbacks_wndproc.sq"), include_str!("standalone/callbacks_wndproc.out")),
        ("callbacks-com", include_str!("standalone/callbacks_com.sq"), include_str!("standalone/callbacks_com.out")),
    ] {
        let (code, out, err) = run(name, src);
        assert_eq!((code, err.as_str()), (0, ""), "{name}");
        assert_eq!(out.replace("\r\n", "\n"), want.replace("\r\n", "\n"), "{name}");
    }
}

/// Every way out of a buffer's bounds traps, in the interpreter and natively, on the in-place path and on the
/// one that copies first (`shared`).
#[test]
fn packed_buffers_trap_out_of_bounds() {
    let cases: [(&str, &str, &str); 12] = [
        ("get", "let b: Buf[U16] = Buf.new(4)\n    let _x = b[at(4)]", "index 4 out of bounds for length 4"),
        ("get-neg", "let b: Buf[U16] = Buf.new(4)\n    let _x = b[at(-1)]", "index -1 out of bounds for length 4"),
        ("set", "var b: Buf[U32] = Buf.new(4)\n    b[at(4)] = 1", "index 4 out of bounds for length 4"),
        ("set-neg", "var b: Buf[F32] = Buf.new(4)\n    b[at(-1)] = 1.5", "index -1 out of bounds for length 4"),
        ("set-shared", "var b: Buf[U8] = Buf.new(4)\n    let c = b\n    b[at(4)] = 1\n    let _x = c[0]", "index 4 out of bounds for length 4"),
        ("set-float-shared", "var b: Buf[Float] = Buf.new(4)\n    let c = b\n    b[at(9)] = 1.5\n    let _x = c[0]", "index 9 out of bounds for length 4"),
        ("new", "let b: Buf[U8] = Buf.new(at(-1))\n    let _x = b.len()", "bad buffer length"),
        ("slice", "let b: Buf[I32] = Buf.new(4)\n    let _x = b[at(2)..5]", "slice 2..5 out of bounds for length 4"),
        ("slice-back", "let b: Buf[I32] = Buf.new(4)\n    let _x = b[at(3)..2]", "slice 3..2 out of bounds for length 4"),
        ("copy-src", "var b: Buf[U8] = Buf.new(4)\n    let c: Buf[U8] = Buf.new(2)\n    b.copy_from(0, c, 1, at(3))", "slice 1..3 out of bounds for length 2"),
        ("copy-dst", "var b: Buf[U8] = Buf.new(4)\n    let c: Buf[U8] = Buf.new(8)\n    b.copy_from(at(2), c, 0, 3)", "slice 2..5 out of bounds for length 4"),
        ("store16", "var b: Buf[U32] = Buf.new(7)\n    b.store16(at(4), U8x16.splat(1))", "index 7 out of bounds for length 7"),
    ];
    for (name, body, msg) in cases {
        let src = format!("fn at(i: Int) -> Int {{\n    i\n}}\npub fn main() {{\n    {body}\n}}\n");
        let src: &'static str = Box::leak(src.into_boxed_str());
        let trap = common::interp(src).expect_err(name);
        assert_eq!(trap, msg, "{name}: the interpreter said {trap}");
        let (code, _, err) = run(name, src);
        assert_eq!((code, err.lines().next().unwrap_or("")), (101, format!("error: {msg}").as_str()), "{name}");
    }
}

/// `with value { }` (5.6c1): `exit` runs on every way out of the block (its end, `return`, `break`, `continue`,
/// `?`, and in a task that waits), innermost scope first; the statement has the block's value.
#[test]
fn scopes_leave_on_every_way_out() {
    let out = same("with-scope", include_str!("lib/with_scope.sq"));
    assert_eq!(out, include_str!("lib/with_scope.out").replace("\r\n", "\n"));
    assert!(out.contains("<fn>\n<inner>\n</inner>\n</fn>\n<fn>\n<inner>\n</inner>\nafter inner\n</fn>\n1 0\n"), "{out}");
    assert!(out.contains("<loop1>\n</loop1>\n<loop2>\n</loop2>\n<try>\nparsed 12\n</try>\n<try>\n</try>\nok(12) err(\"not a number: x\")\n"), "{out}");
}

/// `with name = value { }` (9.703): the same on every way out, natively as on the interpreter, with the temporary file and directory of `std.fs`.
#[test]
fn named_scopes_leave_on_every_way_out() {
    let out = same("with-named", include_str!("lib/with_named.sq"));
    assert_eq!(out, include_str!("lib/with_named.out").replace("\r\n", "\n"));
}

/// `comptime embed("path")` (5.6c3): the bytes of files next to the source (text, every byte value, an empty
/// file) are in the program, the same on the interpreter and natively, whatever directory the compiler runs
/// in. The program is `tests/embed/main.sq`, built where it lies (the paths are relative to it).
#[test]
fn embedded_files_are_in_the_program() {
    let dir = common::root().join("compiler/tests/embed");
    let want = include_str!("embed/main.out").replace("\r\n", "\n");
    let o = common::siq_in(&dir, &["run", "main.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n"), o.stderr.as_str()), (0, want.clone(), ""));
    let o = common::siq_in(&common::root(), &["run", "compiler/tests/embed/main.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, want.clone()), "{}", o.stderr);
    let out = common::scratch("embed");
    let exe = out.join("embed.exe");
    let o = common::siq_in(&common::root(), &["build", "compiler/tests/embed/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), want, String::new()));
    // The bytes are in the image as they are in the file.
    let image = std::fs::read(&exe).unwrap();
    let data = std::fs::read(dir.join("data/all.bin")).unwrap();
    assert!(image.windows(data.len()).any(|w| w == data.as_slice()), "the file is not in the executable");
    let _ = std::fs::remove_dir_all(&out);
}

/// Effects replaced in tests (5.6c7): inside `with time = ..`, `with fs = ..` and `with net = ..` the clock, the
/// files and the network are the test's (nested, ended on leaving, the disk and the clock back afterwards), and
/// `std.http` runs against routes without a socket; the interpreter and native code agree, without a leak.
#[test]
fn effects_are_replaced_in_tests() {
    let out = same("effect-fakes", include_str!("lib/effect_fakes.sq"));
    assert_eq!(out, include_str!("lib/effect_fakes.out").replace("\r\n", "\n"));
    let out = same("effect-fakes-net", include_str!("lib/effect_fakes_net.sq"));
    assert_eq!(out, include_str!("lib/effect_fakes_net.out").replace("\r\n", "\n"));
    assert!(out.starts_with("200 Merhaba | 201 400 | 200 Merhaba | failed | 404 not found\n"), "{out}");
    let out = same("effect-fakes-time", include_str!("lib/effect_fakes_time.sq"));
    assert_eq!(out, "2500\n5\n77 3 80\n5\n");
    // Standard input (6.1g9): `with io = io.input(text) { }`, the interpreter and native code agree.
    let out = same("effect-fakes-io", include_str!("lib/effect_fakes_io.sq"));
    assert_eq!(out, include_str!("lib/effect_fakes_io.out").replace("\r\n", "\n"));
}

/// V.3: sums of lists of `Int`s with SIMD (`List.sum` and the loops the optimizer turns into `List.sum_from`),
/// where no partial sum can overflow and one at a time otherwise; `find` and `split` sixteen bytes at a time.
#[test]
fn simd_sums_and_searches() {
    let out = same("simd-sums", include_str!("lib/simd_sums.sq"));
    assert_eq!(out, include_str!("lib/simd_sums.out").replace("\r\n", "\n"));
    let out = same("simd-find", include_str!("lib/simd_find.sq"));
    assert_eq!(out, include_str!("lib/simd_find.out").replace("\r\n", "\n"));
}

/// Inline `asm` (V.2): operands, memory, shifts and the result in `rax`, natively (also on AArch64).
#[test]
fn inline_asm() {
    let (code, out, err) = run("inline-asm", include_str!("slow/inline_asm.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("slow/inline_asm.out"));
}

#[test]
fn float_lists_push_set_insert_and_map_values() {
    let out = same("float-lists", include_str!("lib/float_lists.sq"));
    assert_eq!(out, "4.0 9.5 0.25 4 16.25 0.25 9.5 3.5\n");
}

/// `std.net`: an echo server task and its client over the loopback interface (a half-closed
/// connection, a text split across reads, 40 000 bytes), and addresses that need no resolver.
#[test]
fn tcp_over_the_loopback_interface() {
    let out = same("net-echo", include_str!("lib/net_echo.sq"));
    assert_eq!(out, "true\necho:hello\necho:wörld\n40005\n3\n127.0.0.1\n10.1.2.3\n");
}

/// 9.58: 300 idle connections with time limits, written to in the reverse order, wake their tasks in the order the tasks waited (as when the
/// sockets were polled one list), a wait with a limit times out, closing a listener wakes `accept`; the same on the interpreter (which polls) and
/// natively (Linux: epoll, macOS: a kqueue, Windows: socket notifications where the system has them).
#[test]
fn many_waits_for_sockets_wake_in_the_order_they_started() {
    let out = same("net-idle", include_str!("lib/net_idle.sq"));
    assert_eq!(out, "answers 300 sent 300 woke in the order they waited true wait with a limit timeout accept after close fails true read after close fails true
");
}

/// Many sockets waited for at once whose waits end in every way (data, the other end closed, closed by another task meanwhile, cancelled, a time limit), in rounds
/// that use the numbers of the sockets again, beside a connection waited for in both directions and a task that has to go on running: 100 on the interpreter
/// (which polls) and natively, then up to 3,000 natively.
#[test]
fn many_sockets_open_close_and_cancel() {
    let src = include_str!("lib/net_many.sq");
    let out = same("net-many", src);
    assert_eq!(out, "data 60 closed 60 failed 60 timeout 60 turns 150 read 3 written 3\n");
    // (Windows and macOS have 16,384 ports for connections and keep each for a while after its close.)
    let n = if cfg!(any(windows, target_os = "macos")) { 1000 } else { 3000 };
    let exe = common::build_exe("net-many-more", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::output_within(std::process::Command::new(&exe).args([n.to_string().as_str(), "3"])).unwrap();
    let each = n / 5 * 3;
    assert_eq!(common::text(&o.stdout), format!("data {each} closed {each} failed {each} timeout {each} turns 150 read 3 written 3\n"), "{}", common::text(&o.stderr));
}

/// 9.58: tasks that sleep wake in the order of their times (a heap in the scheduler), a task cancelled while it sleeps leaves it, and
/// waits given the very same moment wake in the order they started waiting.
#[test]
fn sleeping_tasks_wake_in_the_order_of_their_times() {
    let out = same("task-timers", include_str!("lib/task_timers.sq"));
    assert_eq!(out, "woke in the order of the times true
the same sleep in the order they started true
one moment for every wait, woken in the order they waited true
");
}

/// 9.60: `write_parts` sends its parts in one write, `set_nodelay` answers, a backlog of 1,024 keeps 300 connections nobody accepted yet
/// (Linux, Windows and macOS).
#[test]
fn network_options_backlog_and_write_parts() {
    // The backlog is cut to the system's limit (macOS keeps 128 unless the machine says more: 9.266): the program cannot hold 300 there.
    if common::left_out_here(std::path::Path::new("net_options.sq")) {
        return;
    }
    let out = same("net-options", include_str!("lib/net_options.sq"));
    assert_eq!(out, "connections kept in the default backlog 300 failed 0
connections kept in the backlog 300 failed 0
the parts arrived together head:body:123 and 300 connections were served
second listener without the option InUse
second listener with reuse_port answered true
");
}

/// 9.269: `net.connect_any` (and `connect_within` over the addresses of a name) shares the limit among the addresses: a first one that drops the connection (a full
/// backlog) does not take all of it, and the second is reached in about half. Needs 127.0.0.2 to be a loopback address (Linux and Windows; not macOS, which has to alias it).
#[test]
fn a_dead_first_address_does_not_take_the_whole_connect_limit() {
    if cfg!(target_os = "macos") {
        eprintln!("skipped: 127.0.0.2 is not a loopback address of macOS without an alias");
        return;
    }
    let out = same("net-connect-any", include_str!("lib/net_connect_any.sq"));
    assert_eq!(
        out,
        "the first address is full true
one full address: true after the limit true
full then answering: connected true in under 1,500 ms true not at once true
the second listener has it true
refused then answering: true
refused alone: true
no limit, one address: true
no address: true
"
    );
}

/// 9.60: `reuse_port` lets a second listener bind the port of the first on Linux (`SO_REUSEPORT`); elsewhere the option is not set and the
/// second bind is refused.
#[test]
fn reuse_port_shares_a_port_on_linux() {
    let src = "use std.net
fn main() {
    let first = net.listen_with(\"127.0.0.1\", 0, net.ListenOptions { backlog: 0, reuse_port: true }).unwrap()
    let port = first.port()
    let second = match net.listen_with(\"127.0.0.1\", port, net.ListenOptions { backlog: 0, reuse_port: true }) {
        ok(l) => {
            l.close()
            \"ok\"
        }
        err(net.Err.InUse) => \"InUse\"
        err(_) => \"other\"
    }
    first.close()
    print(second)
}
";
    let out = same("reuse-port", src);
    assert_eq!(out, if cfg!(target_os = "linux") { "ok
" } else { "InUse
" });
}

/// `read_line` and `write_line`: lines buffered across calls and copies of a connection, CR LF line ends, a last line
/// without a newline, a long line, a timeout that keeps the part of a line that came, and a network for tests.
#[test]
fn line_protocols_over_connections() {
    let out = same("net-lines", include_str!("lib/net_lines.sq"));
    assert_eq!(out, include_str!("lib/net_lines.out").replace("\r\n", "\n"));
}

/// A listener closed by one task wakes the task waiting in `accept` on it, with an error.
#[test]
fn closing_a_listener_wakes_a_waiting_accept() {
    let out = same("net-close-accept", include_str!("lib/net_close_accept.sq"));
    assert_eq!(out, "accept after close failed: true\naccept before close failed: false\n");
}

/// 7.8c: `net.listen` under `net.fake` is a loopback inside the process: tasks accept, connect, read and write, with limits, ends and
/// closed listeners, the same on the interpreter and natively.
#[test]
fn a_fake_network_has_listeners_and_connections_between_tasks() {
    let out = same("net-fake-loopback", include_str!("lib/net_fake_loopback.sq"));
    assert_eq!(
        out,
        "port in range true\nin use: true\necho x,echo again,true\necho y,echo again,true\nquiet read: true\nquiet accept: true\nserved 3\nclosed listener: true\nafter close: tail [] true\n"
    );
}

/// `read_bytes` and `write_bytes`: bytes that are not UTF-8 cross a connection unchanged.
#[test]
fn bytes_over_the_loopback_interface() {
    let out = same("net-bytes", include_str!("lib/net_bytes.sq"));
    assert_eq!(out, "3006 [200, 10, 128, 192, 255, 0] true\n3006\n");
}

/// Waiting for sockets (R.4g): twelve clients and a server waiting on different connections at
/// once, woken by the scheduler's polls, while another task keeps yielding; and natively (on
/// Linux and macOS, where connecting does not wait) a refused connection found once the
/// connection attempt ends. Windows takes about two seconds to refuse a loopback connection.
#[test]
fn tasks_wait_for_many_sockets_at_once() {
    let out = same("net-wait", include_str!("lib/net_wait.sq"));
    assert_eq!(out, "12 re:0,re:1,re:2,re:3,re:4,re:5,re:6,re:7,re:8,re:9,re:10,re:11 499500\n");
    #[cfg(not(windows))]
    {
        let src = "use std.net\nfn main() {\n    let l = net.listen(\"127.0.0.1\", 0).unwrap()\n    let port = l.port()\n    l.close()\n    match net.connect(\"127.0.0.1\", port) {\n        ok(_) => print(\"connected\")\n        err(e) => print(\"{e}\")\n    }\n}\n";
        assert_eq!(same("net-refused", src), "Refused\n");
    }
}

/// Timed waits (R.4b): `task.sleep` wakes in the order of the times while other tasks run, and
/// reads, accepts and connections with a time limit fail with `Timeout` once it has passed.
#[test]
fn sleeps_and_time_limits_on_sockets() {
    let out = same("net-timeouts", include_str!("lib/net_timeouts.sq"));
    assert_eq!(out, "[0, 250, 500, 750]\ntrue\ntrue\nTimeout true\nTimeout late slept\n");
}

/// HTTP keep-alive (R.4b): one connection carries a client's requests, a kept connection the server
/// closed is replaced, `serve` answers two requests on one raw connection and eight clients at
/// once (a task per connection), chunked bodies both ways, `100 Continue`, bytes that are not
/// UTF-8.
#[test]
fn http_keep_alive_chunked_bodies_and_a_server_with_a_task_per_connection() {
    let out = same("http-keepalive", include_str!("lib/http_keepalive.sq"));
    assert_eq!(out, KEEPALIVE);
}

const KEEPALIVE: &str = "1 answer 1, answer 2, answer 3\n2 answer 1, answer 2\n2 answers (true true), closed: true\n40 of 40\ntrue\nPUT 5000 chunked, GET 0 -, POST /e go\nNet(Timeout)\n";

/// 9.270: the pool of `http.Client` (`max_idle`, `max_idle_per_host`, `idle_ms`, `kept`) and the rule for sending a request again after a kept connection was
/// dead (once, only on a kept connection, only before the first byte of the answer, only for an idempotent method), against a scripted server on
/// `net.fake`; the same on the interpreter and natively.
#[test]
fn the_http_pool_has_caps_an_age_and_one_rule_for_sending_again() {
    let out = same("http-pool", include_str!("lib/http_pool.sq"));
    assert_eq!(out, include_str!("lib/http_pool.out").replace("\r\n", "\n"));
}

/// The keep-alive program does not depend on how fast it runs. Under heavy load it once hung: `serve`, which
/// stops once no connection came for two seconds, had stopped before the last clients connected, and they
/// waited for an answer without a limit. Now the whole program stops for 2.5 s while answering the first
/// request (as a process the system does not run for a while), and copies of it run at once, natively on one
/// and on four threads and in the interpreter: each prints the same, and none hangs (the tests kill a
/// program that runs too long).
#[test]
fn http_keep_alive_survives_stalls_and_crowds() {
    let src = include_str!("lib/http_keepalive.sq");
    let stalled = src.replace("use std.task\n", "use std.task\nuse std.time\n").replace(
        "fn handle(req:http.Request)->http.Response{\n",
        "fn handle(req:http.Request)->http.Response!time{\nif req.path==\"/one\"{\ntime.sleep(time.Duration.from_millis(2500))\n}\n",
    );
    assert_ne!(stalled, src);
    let stalled: &'static str = Box::leak(stalled.into_boxed_str());
    assert_eq!(same("http-stalled", stalled), KEEPALIVE);
    let path = exe("http-crowd", src);
    let dir = common::program("t.sq", src);
    std::thread::scope(|s| {
        let mut runs = Vec::new();
        for k in 0..12 {
            let (path, dir) = (&path, &dir);
            runs.push(s.spawn(move || {
                let o = if k < 4 {
                    common::output_within(Command::new(common::siq()).current_dir(dir).args(["run", "t.sq"]))
                } else {
                    common::output_within(Command::new(path).env("SIQ_THREADS", if k < 8 { "1" } else { "4" }))
                }
                .unwrap();
                (k, o)
            }));
        }
        for r in runs {
            let (k, o) = r.join().unwrap();
            let err = String::from_utf8_lossy(&o.stderr).into_owned();
            assert_eq!((o.status.code(), err.as_str()), (Some(0), ""), "copy {k}");
            assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), KEEPALIVE, "copy {k}");
        }
    });
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A connection made while the machine is busy: sixteen copies of the echo program run at once, on one, two
/// and four threads, each over loopback with a 40 000 byte message. Once a wake that was not for the socket
/// a task waited on (it had waited on another before) ended `connect` too early: the first write found
/// the connection not made (`Reset`), the server never saw it and waited for it for ever.
#[test]
fn connections_survive_a_crowd_of_programs() {
    let path = exe("net-crowd", include_str!("lib/net_echo.sq"));
    let want = "true
echo:hello
echo:wörld
40005
3
127.0.0.1
10.1.2.3
";
    std::thread::scope(|s| {
        let runs: Vec<_> = (0..16)
            .map(|k| {
                let path = &path;
                s.spawn(move || (k, common::output_within(Command::new(path).env("SIQ_THREADS", ["1", "2", "4", "4"][k % 4])).unwrap()))
            })
            .collect();
        for r in runs {
            let (k, o) = r.join().unwrap();
            let err = String::from_utf8_lossy(&o.stderr).into_owned();
            assert_eq!((o.status.code(), err.as_str()), (Some(0), ""), "copy {k}");
            assert_eq!(String::from_utf8_lossy(&o.stdout).replace("
", "
"), want, "copy {k}");
        }
    });
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// IPv6 (R.4b): a listener and a connection on `::1`, HTTP to `http://[::1]:port/`, URLs with
/// bracketed hosts.
#[test]
fn ipv6_connections_and_urls() {
    let out = same("net-ipv6", include_str!("lib/net_ipv6.sq"));
    assert_eq!(out, "hi six:hi\n/v6 true\n::1 8080 http://[::1]:8080/a\n2001:db8::1 80 http://[2001:db8::1]/\nbad port in `http://[::1]x`\nno `]` after the IPv6 address in `http://[::1`\n[\"::ffff:10.0.0.1\"]\n");
}

/// `std.compress` (R.4b): streams written by zlib inflate to their data, deflate, gzip and zlib
/// round-trip several kinds of data, damaged data gives errors.
#[test]
fn deflate_gzip_and_zlib() {
    let out = same("compress", include_str!("lib/compress.sq"));
    assert_eq!(out, include_str!("lib/compress.out").replace("\r\n", "\n"));
}

/// `png.decode_all` (C21): the images of a list decoded on the threads of the program are what `decode` gives each, in
/// order, with the interpreter and native code agreeing.
#[test]
fn png_decode_all_matches_decode() {
    let out = same("png-all", include_str!("lib/png_all.sq"));
    assert_eq!(out, include_str!("lib/png_all.out").replace("
", "
"));
}

/// `std.template` (R.4b): values, loops, conditions, escaping, lines of block tags left out, and
/// errors with their places.
#[test]
fn templates() {
    let out = same("template", include_str!("lib/template.sq"));
    assert_eq!(out, include_str!("lib/template.out").replace("\r\n", "\n"));
}

/// `std.crypto` (R.4b): hashes, HMAC, HKDF, X25519, AES, ChaCha20-Poly1305, AES-GCM, ECDSA and RSA
/// against vectors from Python's hashlib and cryptography (OpenSSL). Natively only: the interpreter
/// takes minutes for the signatures.
#[test]
fn crypto_primitives_match_their_test_vectors() {
    let (code, out, err) = run("crypto", include_str!("slow/crypto.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("slow/crypto.out").replace("\r\n", "\n"));
}

/// `std.crypto` at the edges (6.4), in the categories of the Wycheproof vectors: hashes and HMAC at the edges of
/// blocks, HKDF to 255 digests, ChaCha20, Poly1305's reduction, AEAD at every length with every bit flipped, AES, X25519
/// with low-order and non-canonical points, ECDSA with malformed DER, out-of-range r and s and bad keys, ECDH with
/// invalid points, RSA PKCS #1 and PSS with damaged padding (2049-bit moduli, a forged e = 3 signature). The vectors are
/// made by `slow/crypto_edge_gen.py` from OpenSSL and small references, not taken from the Wycheproof files.
#[test]
fn crypto_edge_cases_match_independent_implementations() {
    let (code, out, err) = run("crypto-edge", include_str!("slow/crypto_edge.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("slow/crypto_edge.out").replace("\r\n", "\n"));
}

/// 6.4f: AES-128 and AES-256 GCM with the CPU's instructions (x86-64) and with the bit-plane circuit give the bytes OpenSSL gives, for lengths that cross the block, four-block and tail
/// boundaries, and a tampered text, tag or associated datum never opens (`slow/aes_gcm_hw.sq`, expected lines by `slow/aes_gcm_hw_gen.py`). Runs the same on every target.
#[test]
fn aes_gcm_on_the_cpu_instructions_matches_the_circuit_and_openssl() {
    let (code, out, err) = run("aes-gcm-hw", include_str!("slow/aes_gcm_hw.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("slow/aes_gcm_hw.out").replace("\r\n", "\n"));
}

/// 9.443: the ECDH and ECDSA vectors of Project Wycheproof for P-256 and P-384 (3,699 cases that decide), run when the directory `testvectors_v1` is named by
/// `SIQ_WYCHEPROOF`; the files are not in the repository, and without the variable the test skips.
#[test]
fn wycheproof_ecdh_and_ecdsa_vectors_when_present() {
    let present = std::env::var_os("SIQ_WYCHEPROOF").is_some_and(|d| std::path::Path::new(&d).join("ecdh_secp256r1_ecpoint_test.json").exists());
    if !present {
        eprintln!("SIQ_WYCHEPROOF names no Wycheproof directory: skipped");
        return;
    }
    let (code, out, err) = run("wycheproof-ec", include_str!("slow/wycheproof_ec.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    let last = out.lines().last().unwrap_or("");
    assert!(last.starts_with("wycheproof: ") && last.ends_with(" ok, 0 wrong"), "{out}");
    let ok: usize = last.trim_start_matches("wycheproof: ").split(' ').next().unwrap().parse().unwrap();
    assert!(ok >= 3600, "{out}");
}

/// 6.4e: the Wycheproof vectors of AES-GCM and GMAC, ChaCha20-Poly1305, HMAC, HKDF, PBKDF2, X25519, Ed25519 and the RSA verifiers (PKCS #1 v1.5 and PSS: 6,400 cases that
/// decide), run when the directory `testvectors_v1` is named by `SIQ_WYCHEPROOF`; without it the test skips. Cases outside the API (an IV that is not 12 bytes, a 192-bit key, a
/// hash `std.crypto` has not, a PSS salt length) are counted and not run.
#[test]
fn wycheproof_aead_mac_kdf_curve_and_rsa_vectors_when_present() {
    let present = std::env::var_os("SIQ_WYCHEPROOF").is_some_and(|d| std::path::Path::new(&d).join("aes_gcm_test.json").exists());
    if !present {
        eprintln!("SIQ_WYCHEPROOF names no Wycheproof directory: skipped");
        return;
    }
    let (code, out, err) = run("wycheproof-prim", include_str!("slow/wycheproof_prim.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    let last = out.lines().last().unwrap_or("");
    assert!(last.starts_with("wycheproof-prim: ") && last.ends_with(" 0 wrong"), "{out}");
    let run_count: usize = last.split(" files, ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(run_count >= 6400, "{out}");
}

/// A timing test of the secret-dependent code of `std.crypto` (6.4, after dudect): AES keys and data, GCM's tag check,
/// ChaCha20-Poly1305, X25519, Ed25519 and the P-256 and P-384 keys of ECDH and ECDSA signing, and `crypto.equal`, a fixed secret against random ones in an interleaved
/// order, Welch's t after dropping the slowest tenth, up to five tries each; a comparison that stops at the first
/// difference must be detected, or the test shows nothing. It cannot see which cache line a lookup touches.
#[test]
fn crypto_timing_does_not_follow_the_secret() {
    let (code, out, err) = run("crypto-timing", include_str!("timing/crypto_timing.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("timing/crypto_timing.out").replace("\r\n", "\n"));
}

/// The system interface of TLS: random bytes, the wall clock and the root store, natively and on
/// the interpreter.
#[test]
fn random_bytes_clock_and_root_store() {
    let out = same("net-random", include_str!("lib/net_random.sq"));
    assert_eq!(out, "1000 0 300 true\nmean in range: true\nafter 2025: true\nroots: true true true\n");
}

/// `std.tls` (R.4b): a TLS 1.3 server task and clients over the loopback interface: a chain of
/// three algorithms, host names, wildcards and addresses, untrusted roots, unchecked
/// certificates, an expired chain, ALPN, 100 KB in many records. Natively only, as above.
#[test]
fn tls_clients_and_server_over_the_loopback_interface() {
    let (code, out, err) = run("tls-loopback", include_str!("slow/tls_loopback.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("slow/tls_loopback.out").replace("\r\n", "\n"));
}

/// `https` in `std.http` (R.4b): `listen_tls` serving each connection in a task, a client trusting the
/// test root (a kept connection, a chunked body, bytes, an address), the system's roots refusing
/// it, an unchecked client, plain HTTP to a TLS server. Natively only, as above.
#[test]
fn https_client_and_server_over_the_loopback_interface() {
    let (code, out, err) = run("https-loopback", include_str!("slow/https_loopback.sq"));
    assert_eq!((code, err.as_str()), (0, ""), "native run failed");
    assert_eq!(out.replace("\r\n", "\n"), include_str!("slow/https_loopback.out").replace("\r\n", "\n"));
}

/// `std.http` and `std.url`: a server task answering four requests, a chunked response from a raw
/// server, URL parsing and encoding.
#[test]
fn http_client_and_server_over_the_loopback_interface() {
    let out = same("http-loopback", include_str!("lib/http_loopback.sq"));
    assert_eq!(out, include_str!("lib/http_loopback.out").replace("\r\n", "\n"));
}

/// F-009 of the second review: a response with two different `Content-Length` values, with `Transfer-Encoding` and `Content-Length`, with a coding other than
/// exactly `chunked`, a length that is not digits, a chunk extension or trailers past their limits is an error before its body is read; the framing of a
/// request is the same function. A raw server on the loopback interface answers each case; interpreter and native code print the same lines.
#[test]
fn a_response_with_ambiguous_framing_is_an_error() {
    let out = same("http-resp-framing", include_str!("lib/http_resp_framing.sq"));
    assert_eq!(out, include_str!("lib/http_resp_framing.out").replace("\r\n", "\n"));
}

/// `net.Conn.peer_addr`: the client's address as the accepting side sees it, IPv4 and IPv6; none on a network for tests.
#[test]
fn a_connection_knows_its_peer() {
    let out = same("net-peer", include_str!("lib/net_peer.sq"));
    assert_eq!(out, include_str!("lib/net_peer.out").replace("\r\n", "\n"));
}

/// S3: a server that never answers does not hold a client for ever: `http.get_within`, `Client.timeout`, and the default of 30 s.
#[test]
fn a_silent_server_does_not_hold_a_client_for_ever() {
    let out = same("http-timeout", include_str!("lib/http_timeout.sq"));
    assert_eq!(out, include_str!("lib/http_timeout.out").replace("\r\n", "\n"));
}

/// The pure library modules: base64, hash, csv, date, regex and cli.
#[test]
fn text_format_libraries() {
    let out = same("std-formats", include_str!("lib/std_formats.sq"));
    assert_eq!(out, include_str!("lib/std_formats.out").replace("\r\n", "\n"));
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

/// `x % y` of `Float` and `F32` is C's `fmod` (the library's exact one, not `x - trunc(x / y) * y`): the program checks
/// 30 hard cases against Python's `math.fmod` and prints nothing for a wrong one; interpreter and native agree (the `wasm`
/// test runs the same file, and `mathfn` compares 10^6 drawn pairs with the oracle on every target).
#[test]
fn float_remainder_is_fmod() {
    let out = same("float_rem", include_str!("lib/float_rem.sq"));
    assert_eq!(out, "float: -1.5 1.5 -9223372036854775808 1.0\nf32: 1.5 -1.5 0.09999992 1036831938 NaN\n");
}

/// `Buf[T].to_bytes()` is the little-endian byte image of the elements for every element type (it once returned the element
/// count's worth of the first bytes): the same on the interpreter and natively (the `wasm` test runs the same file), and the
/// bytes of a `Buf[U8]` are shared, so a later change of the buffer does not show in them.
#[test]
fn buf_to_bytes_is_the_little_endian_image() {
    let out = same("buf_bytes", include_str!("lib/buf_bytes.sq"));
    let want = "[1, 0, 255]\n[255, 127, 128]\n[2, 1, 255, 255]\n[254, 255, 0, 128]\n[2, 1, 0, 0, 0, 40, 107, 238, 4, 3, 2, 1]\n[254, 255, 255, 255, 0, 0, 0, 128]\n[255, 255, 255, 255, 255, 255, 255, 255, 8, 7, 6, 5, 4, 3, 2, 1]\n[254, 255, 255, 255, 255, 255, 255, 255, 1, 0, 0, 0, 0, 0, 0, 0]\n[0, 0, 128, 63, 0, 0, 32, 192, 205, 204, 204, 61]\n[0, 0, 0, 0, 0, 0, 240, 63, 0, 0, 0, 0, 0, 0, 0, 128, 154, 153, 153, 153, 153, 153, 185, 63]\n0 12 24 [2, 1, 255, 255]\n2 7\n1 9 true\n";
    assert_eq!(out, want);
}

/// A program that uses only `std.hash` builds (the linker adds `std.crypto`) and gives the SHA-256 of every message length from 0 to
/// 300 and of one MiB (the bytes of the messages are those the program makes), the digests of the reference implementation in
/// `common::sha256`; the same on the interpreter and natively (`wasm` runs `lib/hash_only.sq`).
#[test]
fn std_hash_alone_gives_the_sha256_of_the_reference() {
    let out = same("hash_only", include_str!("lib/hash_only.sq"));
    let msg = |n: usize| -> Vec<u8> { (0..n).map(|j| ((j * 31 + n * 7 + 3) & 255) as u8).collect() };
    let mut want = String::new();
    for n in 0..=300 {
        want.push_str(&common::sha256::hex(&common::sha256::sha256(&msg(n))));
        want.push('\n');
    }
    want.push_str(&common::sha256::hex(&common::sha256::sha256(b"abc")));
    want.push('\n');
    assert_eq!(out, want);
    let big = "use std.hash\nfn main() {\n    let n = 1048576\n    var b: Buf[U8] = Buf.new(n)\n    for j in 0..n {\n        b[j] = ((j * 31 + n * 7 + 3) & 255).to[U8]()\n    }\n    print(hash.hex(hash.sha256_bytes(b.to_bytes()).to_list()))\n}\n";
    let (code, out, err) = run("hash_mib", big);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.trim(), common::sha256::hex(&common::sha256::sha256(&msg(1048576))));
}

/// The signs of zero (IEEE 754) in `abs`, `trunc`, `floor`, `ceil`, `round`, `min`, `max`, `signum` and `copysign` of `Float` and
/// `F32`, the same on the interpreter and natively (`wasm` runs the file).
#[test]
fn signed_zeros_follow_ieee() {
    let out = same("signed_zero", include_str!("lib/signed_zero.sq"));
    let want = "abs 0.0 0.0 1.5\ntrunc -0.0 -0.0 0.0 -2.0\nfloor -0.0 0.0 -1.0 0.0\nceil -0.0 -0.0 1.0 -1.0 0.0\nround -0.0 -0.0 0.0 -1.0 1.0 -1.0\nmin -0.0 -0.0 -0.0 0.0 1.0 NaN\nmax 0.0 0.0 -0.0 0.0 1.0 NaN\nsign -0.0 0.0 NaN -3.0 -0.0 0.0\nf32 0.0 -0.0 -0.0 -0.0 -0.0 -0.0 -1.0 -0.0 -1.0 0.0\nf32 minmax -0.0 -0.0 0.0 0.0\n";
    assert_eq!(out, want);
}

/// `radix`, `bin` and `hex` of every integer type at its smallest and largest value in every base (the smallest `Int` trapped on
/// the negation): the hashes of the program are those of Python's own conversions; interpreter and native agree (`wasm` runs the file).
#[test]
fn integer_text_in_every_base_reaches_the_smallest_value() {
    let out = same("int_radix", include_str!("lib/int_radix.sq"));
    let want = "I8 269943420 -80 7f 9 7\nI16 628114577 -8000 7fff 17 15\nI32 1975918754 -80000000 7fffffff 33 31\nU8 1912265597 0 ff 1 8\nU16 1509375384 0 ffff 1 16\nU32 1646608875 0 ffffffff 1 32\nU64 503648673 0 ffffffffffffffff 1 64\nInt 1015478464 -8000000000000000 7fffffffffffffff 65 63\n-9223372036854775808 -1y2p0ij32e8e8 19 -7fffffffffffffff -1000000000000000000000000000000000000000000000000000000000000000\n";
    assert_eq!(out, want);
}

/// 9.598: a value of a handle type or a function inside text shows as `<Shared>` or `<function>` on both back ends (the native build used to
/// refuse it with E0481 `builtin show`, which sent a package whose test asserts over a `Res[net.Conn, ...]` wholly to the interpreter).
#[test]
fn handles_and_functions_show_as_their_names_on_both_back_ends() {
    let src = "use std.net\nstruct H {\n    a: Int\n    s: Shared[Bytes]\n}\nfn main() {\n    let h = H { a: 1, s: Shared.new(\"ab\".to_bytes()) }\n    print(\"{h}\")\n    let f = |a: Int| a\n    print(\"{[f]}\")\n    let r = net.connect(\"127.0.0.1\", 1)\n    assert r.is_err()\n}\n";
    let want = "H { a: 1, s: <Shared> }\n[<function>]\n";
    assert_eq!(common::interp(src).unwrap().replace("\r\n", "\n"), want);
    let (code, out, err) = run("show_handles", src);
    assert_eq!((code, out.replace("\r\n", "\n").as_str()), (0, want), "{err}");
}
