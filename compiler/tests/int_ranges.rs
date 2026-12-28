//! What the code generator knows about integers (`selfhost/src/ranges.sq`): a test that cannot fail is not written, a division whose
//! operands are known takes its short form, and AArch64 has its own forms for a remainder by a power of two (`csneg`), a product in a
//! sum (`madd`) and the rounding functions (`frintm` and its like). `lib/int_ranges.sq` goes through the ends of the types;
//! `int_ranges.out` was made by the interpreter before the change. The programs of `TRAPS` end with a trap that must stay, with
//! its message and its line. The last tests read the images: the forms are really there.

mod common;

use std::process::Command;

const SRC: &str = include_str!("lib/int_ranges.sq");
const WANT: &str = include_str!("lib/int_ranges.out");

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// Bodies that trap, each after a call that does not.
const TRAPS: [(&str, &str); 19] = [
    ("negative_index", "fn f(xs: List[Int], i: Int) -> Int {\n    if i < xs.len() { xs[i] } else { 0 }\n}\nfn main() {\n    print(f([1, 2, 3], 1))\n    print(f([1, 2, 3], 0 - 1))\n}\n"),
    ("index_at_the_length", "fn f(xs: List[Int], i: Int) -> Int {\n    if i >= 0 and i <= xs.len() { xs[i] } else { 0 }\n}\nfn main() {\n    print(f([1, 2, 3], 2))\n    print(f([1, 2, 3], 3))\n}\n"),
    ("length_of_another_list", "fn f(xs: List[Int], ys: List[Int]) -> Int {\n    var s = 0\n    for i in 0..xs.len() { s += ys[i] }\n    s\n}\nfn main() {\n    print(f([1, 2], [3, 4]))\n    print(f([1, 2, 3], [4, 5]))\n}\n"),
    ("length_before_a_pop", "fn f(n: Int) -> Int {\n    var xs: List[Int] = []\n    for i in 0..n { xs.push(i) }\n    let k = xs.len()\n    var s = 0\n    for i in 0..k {\n        s += xs[i]\n        if i == 5 { let _x = xs.pop() }\n    }\n    s\n}\nfn main() {\n    print(f(3))\n    print(f(9))\n}\n"),
    ("last_of_an_empty_list", "fn f(xs: List[Int]) -> Int {\n    xs[xs.len() - 1]\n}\nfn main() {\n    print(f([1, 2]))\n    print(f([]))\n}\n"),
    ("from_the_end_with_a_negative_offset", "fn f(xs: List[Int], k: Int) -> Int {\n    if k <= xs.len() { xs[xs.len() - k] } else { 0 }\n}\nfn main() {\n    print(f([1, 2], 1))\n    print(f([1, 2], 0 - 1))\n}\n"),
    ("remainder_of_a_negative_number", "fn f(xs: List[Int], h: Int) -> Int {\n    xs[h % xs.len()]\n}\nfn main() {\n    print(f([1, 2, 3], 8))\n    print(f([1, 2, 3], 0 - 8))\n}\n"),
    ("remainder_by_no_length", "fn f(xs: List[Int], h: Int) -> Int {\n    xs[h % xs.len()]\n}\nfn main() {\n    print(f([1, 2, 3], 8))\n    print(f([], 8))\n}\n"),
    ("division_by_zero", "fn f(x: Int, y: Int) -> Int {\n    if y >= 0 { x / y } else { 0 }\n}\nfn main() {\n    print(f(7, 2))\n    print(f(7, 0))\n}\n"),
    ("remainder_by_zero", "fn f(x: Int, y: Int) -> Int {\n    if y != 1 { x % y } else { 0 }\n}\nfn main() {\n    print(f(7, 2))\n    print(f(7, 0))\n}\n"),
    ("least_by_minus_one", "fn f(x: Int, y: Int) -> Int {\n    if y != 0 { x / y } else { 0 }\n}\nfn main() {\n    print(f(0 - 9223372036854775807, 0 - 1))\n    print(f(0 - 9223372036854775807 - 1, 0 - 1))\n}\n"),
    ("least_i8_by_minus_one", "fn f(x: I8, y: I8) -> I8 {\n    if y != 0 { x / y } else { 0 }\n}\nfn main() {\n    print(f(-127, -1))\n    print(f(-128, -1))\n}\n"),
    ("the_sum_of_a_product", "fn f(a: Int, b: Int, c: Int) -> Int {\n    if a > 3000000000 or a < 0 or b > 3000000000 or b < 0 { return 0 }\n    a * b + c\n}\nfn main() {\n    print(f(3, 4, 5))\n    print(f(3000000000, 3000000000, 9000000000000000000))\n}\n"),
    ("the_product_itself", "fn f(a: Int, b: Int) -> Int {\n    if a < 0 or b < 0 { return 0 }\n    a * b - 1\n}\nfn main() {\n    print(f(3, 4))\n    print(f(3037000500, 3037000500))\n}\n"),
    ("a_counter_past_the_end", "fn f(from: Int) -> Int {\n    var i = from\n    var n = 0\n    while i > 0 {\n        i += 1\n        n += 1\n    }\n    n\n}\nfn main() {\n    print(f(0))\n    print(f(9223372036854775800))\n}\n"),
    ("a_sum_over_a_loop", "fn f(n: Int, step: Int) -> Int {\n    var s = 0\n    for _i in 0..n { s += step }\n    s\n}\nfn main() {\n    print(f(3, 5))\n    print(f(10, 1000000000000000000))\n}\n"),
    ("i32_sum", "fn f(a: I32, b: I32) -> I32 {\n    if a < 0 or b < 0 { return 0 }\n    a + b\n}\nfn main() {\n    print(f(3, 4))\n    print(f(2147483647, 1))\n}\n"),
    ("u8_difference", "fn f(a: U8, b: U8) -> U8 {\n    if a > 100 { return 0 }\n    a - b\n}\nfn main() {\n    print(f(5, 4))\n    print(f(5, 6))\n}\n"),
    ("u64_sum", "fn f(a: U64, b: U64) -> U64 {\n    if a < 5 { return 0 }\n    a + b\n}\nfn main() {\n    print(f(5, 4))\n    print(f(18446744073709551615, 1))\n}\n"),
];

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for flags in [&["--no-opt"][..], &["--opt=all"][..]] {
        let got = common::interp_named("t.sq", &lf(SRC), &[], flags).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(lf(&got), lf(WANT), "{flags:?}");
    }
}

/// What `siq run` does with the trap `src`: (standard output, standard error).
fn interpreted(name: &str, src: &str) -> (String, String) {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 101, "{name} does not trap: {}{}", o.stdout, o.stderr);
    assert_eq!(lf(&o.stdout).lines().count(), 1, "{name}: the first call must not trap");
    (lf(&o.stdout), lf(&o.stderr))
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn native_code_prints_the_same_and_traps_at_the_same_place() {
    for flags in [&["--verify", "--verify-regs"][..], &["--no-opt"][..]] {
        let exe = common::build_exe("t", &lf(SRC), flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
    }
    common::parallel(&TRAPS, |(name, src)| {
        let exe = common::build_exe("t", src, &["--verify"]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_ne!(out.status.code(), Some(0), "{name}");
        assert_eq!((lf(&String::from_utf8_lossy(&out.stdout)), lf(&String::from_utf8_lossy(&out.stderr))), interpreted(name, src), "{name}");
    });
}

/// The programs built for the other 64-bit processors, under qemu-user (skipped where it is missing).
#[test]
fn arm64_and_riscv64_do_the_same_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let run = |name: &str, src: &str| {
            let dir = common::program("t.sq", src);
            let exe = dir.join("run");
            let o = common::siq_in(&dir, &["build", "t.sq", "--target", target, "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{name}: {}", o.stderr);
            let ran = common::output_within(Command::new(qemu).arg(&exe).env("SIQ_THREADS", "1")).unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            (lf(&common::text(&ran.stdout)), lf(&common::text(&ran.stderr)))
        };
        assert_eq!(run("int_ranges", &lf(SRC)), (lf(WANT), String::new()), "{target}");
        for (name, src) in TRAPS {
            assert_eq!(run(name, src), interpreted(name, src), "{name} on {target}");
        }
    }
}

/// How many of the instructions of `target` that `counts` picks four more copies of the function `f` bring (`f` has `@` where its number goes and
/// takes `args`; other words of the image may move by one). The bodies differ by a constant (`#`), so that they are not made one.
fn brought(target: &str, f: &str, args: &str, counts: impl Fn(&[u8]) -> usize) -> i64 {
    let image = |k: usize| {
        let mut s = String::new();
        for i in 0..k {
            s += &f.replace('@', &i.to_string()).replace('#', &(i + 70001).to_string());
        }
        s += "fn main() {\n    let xs = [5, 6, 7, 8]\n    let n = args().len()\n    let x = n.to[Float]() + 0.5\n";
        for i in 0..k {
            s += &format!("    print(f{i}({args}))\n");
        }
        s += "    print(xs.len())\n    print(x)\n}\n";
        match common::build_target_with("t.sq", &s, target, &[]) {
            Some(Ok(b)) => b,
            other => panic!("the program does not build: {other:?}\n{s}"),
        }
    };
    counts(&image(5)) as i64 - counts(&image(1)) as i64
}

/// The AArch64 instructions `w` with `w & mask == bits`.
fn words(mask: u32, bits: u32) -> impl Fn(&[u8]) -> usize {
    move |b| b.chunks_exact(4).filter(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) & mask == bits).count()
}

const SDIV: (u32, u32) = (0xffe0_fc00, 0x9ac0_0c00);
const CSNEG: (u32, u32) = (0xffe0_0c00, 0xda80_0400);
const SMULH: (u32, u32) = (0xffe0_8000, 0x9b40_0000);

#[test]
fn a_remainder_by_a_power_of_two_is_four_instructions_or_one() {
    let any = "fn f@(n: Int) -> Int {\n    n % 2147483648 + n.min(#)\n}\n";
    assert_eq!(brought("linux-arm64", any, "n - 9", words(CSNEG.0, CSNEG.1)), 4);
    let positive = "fn f@(n: Int) -> Int {\n    var x = 1\n    for _i in 0..n { x = (x * 1103515245 + #) % 2147483648 }\n    x\n}\n";
    // `and x, x, #0x7fffffff` alone, no overflow test of the product, and the product and the sum in one.
    assert!(brought("linux-arm64", positive, "n", words(0xffff_fc00, 0x9240_7800)) >= 4);
    assert_eq!(brought("linux-arm64", positive, "n", words(CSNEG.0, CSNEG.1)), 0);
    assert_eq!(brought("linux-arm64", positive, "n", words(SMULH.0, SMULH.1)), 0);
    assert!(brought("linux-arm64", positive, "n", |b| b.chunks_exact(4).filter(|w| {
        let w = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        w & 0xffe0_8000 == 0x9b00_0000 && (w >> 10) & 31 != 31
    }).count()) >= 4, "madd");
    // x86-64: `sar r, 63` made the bias of a negative dividend.
    let sar63 = |b: &[u8]| b.windows(4).filter(|w| (w[0] == 0x48 || w[0] == 0x49) && w[1] == 0xc1 && w[2] >= 0xf8 && w[3] == 63).count();
    assert!(brought("linux", any, "n - 9", sar63) >= 4);
    assert_eq!(brought("linux", positive, "n", sar63), 0);
}

#[test]
fn a_divisor_in_a_known_range_is_not_tested() {
    let f = "fn f@(n: Int) -> Int {\n    var s = #\n    for i in 0..n { s = s ^ (i + 5) / (i % 17 + 1) }\n    s\n}\n";
    assert!(brought("linux-arm64", f, "n", words(SDIV.0, SDIV.1)) >= 4);
    // `cbz x, ..` to the trap, and the test of -1 (`cmn x, #1`).
    assert_eq!(brought("linux-arm64", f, "n", words(0xffff_fc1f, 0xb100_041f)), 0);
    let tested = "fn f@(n: Int, m: Int) -> Int {\n    n / m + n.min(#)\n}\n";
    assert!(brought("linux-arm64", tested, "n, n - 3", words(0xffff_fc1f, 0xb100_041f)) >= 3);
}

#[test]
fn an_index_that_was_compared_with_the_length_is_not_tested_again() {
    // `b.hs` leads to the trap of an index.
    let hs = words(0xff00_001f, 0x5400_0002);
    let inside = "fn f@(xs: List[Int], n: Int) -> Int {\n    if n < 0 or n >= xs.len() { return # }\n    xs[n] * 3\n}\n";
    assert!(brought("linux-arm64", inside, "xs, n", &hs) <= 0);
    let open = "fn f@(xs: List[Int], n: Int) -> Int {\n    if n >= xs.len() { return # }\n    xs[n] * 3\n}\n";
    assert!(brought("linux-arm64", open, "xs, n", &hs) >= 3);
}

#[test]
fn rounding_is_one_instruction_on_arm64() {
    for (name, bits) in [("floor", 0x1e65_4000), ("ceil", 0x1e64_c000), ("trunc", 0x1e65_c000), ("round", 0x1e66_4000)] {
        let f = format!("fn f@(x: Float) -> Float {{\n    (x * #.0).{name}() + 1.0\n}}\n");
        assert_eq!(brought("linux-arm64", &f, "x", words(0xffff_fc00, bits)), 4, "{name}");
    }
}

#[test]
fn a_vector_operation_reads_its_operands_where_they_are_on_arm64() {
    let f = "fn f@(xs: List[Int], n: Int) -> Float {
    let a = [n.to[Float](), 2.5, 3.5, 4.5]
    var b = a
    for _r in 0..n + 3 {
        for i in 0..a.len() { b[i] = b[i] + #.0 * a[i] }
    }
    b[n - n / 4 * 4] + xs[0].to[Float]()
}
";
    // `fmul.2d` and `fadd.2d`; a result that is in neither operand's register used to be moved there first (`mov.16b`, ten a function).
    let vector = |b: &[u8]| words(0xffe0_fc00, 0x4e60_d400)(b) + words(0xffe0_fc00, 0x6e60_dc00)(b);
    assert!(brought("linux-arm64", f, "xs, n", vector) >= 8);
    let moved = |b: &[u8]| b.chunks_exact(4).filter(|w| {
        let w = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        w & 0xffe0_fc00 == 0x4ea0_1c00 && (w >> 5) & 31 == (w >> 16) & 31
    }).count();
    assert!(brought("linux-arm64", f, "xs, n", moved) <= 0);
}
