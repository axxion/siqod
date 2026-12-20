//! The two-wide float loops (item 9.213 of docs/tasks.md). On the native x86-64 and AArch64 targets `opt.vector_loops` makes an
//! elementwise loop over `List[Float]` two elements at a time (`mulpd`, `addpd`, never a fused operation) behind a test before the loop,
//! and the scalar loop does the rest. What this file holds: (1) the program `lib/vec_loops.sq` runs on the interpreter (which never
//! vectorises: the definition), as a native executable and as one built with `--opt=all,novec`, for every kernel, length from 0 to 257 and
//! three kinds of data (mixed signs and magnitudes, signed zeros / infinities / NaNs / subnormals, small integers): the three outputs are
//! the same text, which is the same bits; (2) the loops that must be taken are taken and the ones that must not (a reduction, a
//! dependence on the element before) are not; (3) a loop with a list too short traps with the scalar loop's text and status; (4) random
//! bodies; (5) two deliberately wrong builds (`vecmut_tail`: the element after the vector part is skipped; `vecmut_len`: the test of the
//! length of the stored list is left out) are caught by the same corpus.
//!
//! Not covered here: AArch64 and the Linux legs (run by hand, see the item), WebAssembly (no vector types, the pass is off there).

mod common;

use std::path::PathBuf;

const SRC: &str = include_str!("lib/vec_loops.sq");

struct Prog {
    dir: PathBuf,
    vec: PathBuf,
    novec: PathBuf,
}

fn build(name: &str, src: &str) -> Prog {
    let vec = common::build_exe(name, src, &[]).unwrap_or_else(|e| panic!("{name} does not build:\n{e}"));
    let dir = vec.parent().unwrap().to_path_buf();
    let novec_name = format!("{name}_novec");
    let novec = common::build_exe(&novec_name, src, &["--opt=all,novec"]).unwrap_or_else(|e| panic!("{name} novec does not build:\n{e}"));
    Prog { dir, vec, novec }
}

/// A build with a deliberate fault in the vector loops (`vecmut_*`): refused unless the environment says the test knows.
fn build_mutant(name: &str, flag: &str) -> PathBuf {
    let dir = common::program(&format!("{name}.sq"), SRC);
    let file = format!("{name}.sq");
    let exe = dir.join(format!("{name}.exe"));
    let exe_s = exe.to_string_lossy().to_string();
    let args = ["build", file.as_str(), "-o", exe_s.as_str(), flag];
    let refused = common::siq_in(&dir, &args);
    assert_ne!(refused.status, 0, "a build with `{flag}` must be refused without SIQ_ALLOW_VEC_MUTANT");
    let o = common::siq_in_env(&dir, &args, "SIQ_ALLOW_VEC_MUTANT", std::ffi::OsStr::new("1"));
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    exe
}

fn run(exe: &std::path::Path, args: &[&str]) -> common::Out {
    let o = common::run_exe(exe, args);
    common::Out { status: o.status.code().unwrap_or(-1), stdout: common::text(&o.stdout), stderr: common::text(&o.stderr) }
}

fn interp(p: &Prog, name: &str, args: &[&str]) -> common::Out {
    let file = format!("{name}.sq");
    let mut all = vec!["run", file.as_str(), "--"];
    all.extend_from_slice(args);
    common::siq_in(&p.dir, &all)
}

fn sir_of(p: &Prog, name: &str) -> String {
    let file = format!("{name}.sq");
    let o = common::siq_in(&p.dir, &["sir", file.as_str(), "--opt=all,vec"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    o.stdout
}

/// The functions of a dump (name -> text).
fn functions(sir: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for line in sir.lines() {
        if let Some(rest) = line.strip_prefix("fn ") {
            let name = rest.split(' ').next().unwrap().to_string();
            out.push((name, String::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        }
    }
    out
}

#[test]
fn the_vector_build_the_scalar_build_and_the_interpreter_print_the_same_bits() {
    let p = build("vec_loops", SRC);
    for seed in ["1", "7"] {
        let want = interp(&p, "vec_loops", &["all", seed]);
        assert_eq!(want.status, 0, "{}", want.stderr);
        let lines = want.stdout.lines().count();
        assert_eq!(lines, 19 * 14 * 3, "the interpreter ran too little");
        let nv = run(&p.novec, &["all", seed]);
        assert_eq!(nv.stdout, want.stdout, "seed {seed}: the scalar native build differs from the interpreter");
        let v = run(&p.vec, &["all", seed]);
        assert_eq!(v.status, 0, "{}", v.stderr);
        if v.stdout != want.stdout {
            let first = v.stdout.lines().zip(want.stdout.lines()).find(|(a, b)| a != b);
            panic!("seed {seed}: the vector build differs from the interpreter: {first:?}");
        }
    }
}

/// The register checker (`--verify-regs`, which re-checks the allocation of every function at run time) on the vector loops and the scalar loops behind them.
#[test]
fn the_vector_loops_pass_the_register_checker() {
    let exe = common::build_exe("vec_loops_regs", SRC, &["--verify-regs"]).unwrap_or_else(|e| panic!("{e}"));
    let o = run(&exe, &["all", "1"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let dir = exe.parent().unwrap().to_path_buf();
    let want = common::siq_in(&dir, &["run", "vec_loops_regs.sq", "--", "all", "1"]);
    assert_eq!(o.stdout, want.stdout);
}

#[test]
fn the_loops_of_the_shape_are_taken_and_the_others_are_not() {
    let p = build("vec_loops_sir", SRC);
    let fs = functions(&sir_of(&p, "vec_loops_sir"));
    let taken = |name: &str| fs.iter().find(|f| f.0 == name).map(|f| f.1.contains("F64x2.store_unchecked")).unwrap_or_else(|| panic!("no function {name}"));
    for k in ["saxpy", "scale", "add3", "divide", "subtract", "shift1", "shift3", "two_stores", "copy", "fill", "mixed", "offset", "matrix_row", "alias", "forward", "from_two", "zip_scale"] {
        assert!(taken(k), "the loop of `{k}` was not made two lanes wide");
    }
    // a reduction (a float carried round the loop) and a dependence on the element before are of another shape
    for k in ["reduce", "prefix"] {
        assert!(!taken(k), "the loop of `{k}` must stay scalar");
    }
    // the vector loops hold no multiply-add and no test of the index: only the unchecked forms
    let all = sir_of(&p, "vec_loops_sir");
    assert!(!all.contains("fma") && !all.contains("F64x2.load("), "unexpected fused or checked vector access");
    // a second run of the passes changes nothing
    let file = "vec_loops_sir.sq";
    let again = common::siq_in(&p.dir, &["sir", file, "--opt=all,vec", "--opt-again"]);
    assert_eq!(again.status, 0, "{}", again.stderr);
    assert_eq!(again.stdout, all, "a second run of the passes changed the code");
}

#[test]
fn a_loop_with_a_list_too_short_traps_as_the_scalar_loop_does() {
    let p = build("vec_loops_trap", SRC);
    let mut traps = 0;
    for kernel in ["saxpy_y", "saxpy_x", "add3_z", "two_stores_z", "zip_y", "fill_long"] {
        for len in ["1", "2", "3", "8", "9", "33"] {
            for def in ["1", "2", "3", "4"] {
                if def.parse::<usize>().unwrap() > len.parse::<usize>().unwrap() {
                    continue;
                }
                let want = interp(&p, "vec_loops_trap", &["trap", kernel, len, def]);
                let nv = run(&p.novec, &["trap", kernel, len, def]);
                let v = run(&p.vec, &["trap", kernel, len, def]);
                assert_eq!(want.status, 101, "{kernel} {len} {def}: the interpreter must trap\n{}", want.stdout);
                assert_eq!((v.status, nv.status), (101, 101), "{kernel} {len} {def}: native statuses");
                assert_eq!(common::trap_message(&v.stderr), common::trap_message(&want.stderr), "{kernel} {len} {def}: trap text");
                assert_eq!(common::trap_message(&nv.stderr), common::trap_message(&want.stderr), "{kernel} {len} {def}: scalar trap text");
                traps += 1;
            }
        }
    }
    assert!(traps >= 60, "{traps}");
}

#[test]
fn a_wrong_tail_and_a_missing_length_test_are_caught() {
    let p = build("vec_loops_mut", SRC);
    let want = interp(&p, "vec_loops_mut", &["all", "1"]);
    // the element after the vector part skipped: every odd length of an elementwise kernel is wrong
    let tail = build_mutant("vec_loops_tail", "--opt=all,vecmut_tail");
    let o = run(&tail, &["all", "1"]);
    assert_ne!(o.stdout, want.stdout, "the corpus did not catch a wrong tail");
    // no test of the stored list's length: a short list is written past its end, and the trap that follows (if any) is another one
    let len = build_mutant("vec_loops_len", "--opt=all,vecmut_len");
    let right = interp(&p, "vec_loops_mut", &["trap", "zip_y", "9", "2"]);
    assert_eq!(right.status, 101);
    let o = run(&len, &["trap", "zip_y", "9", "2"]);
    assert!(o.status != 101 || common::trap_message(&o.stderr) != common::trap_message(&right.stderr), "the corpus did not catch the missing length test: {}", o.stderr);
}

#[test]
fn random_elementwise_bodies_are_bit_equal() {
    // a small grammar: bodies over three lists of floats with `+ - * /`, constants (including 1e300 and -0.0) and the three index forms
    let mut seed: u64 = 0x2545F4914F6CDD1D;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let consts = ["0.5", "2.0", "-0.0", "1e300", "3.0", "0.1", "-7.25", "1e-310"];
    let reads = ["xs[i]", "ys[i]", "zs[i]", "xs[i + 1]", "zs[i + 2]", "xs[i + 3]"];
    let ops = ["+", "-", "*", "/"];
    fn expr(next: &mut impl FnMut() -> u64, depth: u32, consts: &[&str], reads: &[&str], ops: &[&str]) -> String {
        if depth == 0 || next() % 4 == 0 {
            if next() % 3 == 0 {
                consts[(next() % consts.len() as u64) as usize].to_string()
            } else {
                reads[(next() % reads.len() as u64) as usize].to_string()
            }
        } else {
            let a = expr(next, depth - 1, consts, reads, ops);
            let b = expr(next, depth - 1, consts, reads, ops);
            format!("({a} {} {b})", ops[(next() % ops.len() as u64) as usize])
        }
    }
    let mut src = String::new();
    let base = SRC.split("fn saxpy(").next().unwrap();
    src.push_str(base);
    let bodies = 24;
    for b in 0..bodies {
        let e1 = expr(&mut next, 3, &consts, &reads, &ops);
        let e2 = expr(&mut next, 2, &consts, &reads, &ops);
        // ys is stored over; the second list written is zs (so reads of zs[i + 2] see the element before the store of a later iteration)
        src.push_str(&format!("fn body{b}(xs: List[Float], mut ys: List[Float], mut zs: List[Float], n: Int) {{\n    for i in 0..n {{\n        ys[i] = {e1}\n        zs[i] = {e2}\n    }}\n}}\n"));
    }
    src.push_str("fn main() {\n    for kind in 0..3 {\n        for len in [0, 1, 2, 3, 5, 8, 13, 100] {\n");
    for b in 0..bodies {
        src.push_str(&format!(
            "            {{\n                let xs = gen(kind, len + 4, 11)\n                var ys = gen(kind, len + 4, 12)\n                var zs = gen(kind, len + 4, 13)\n                body{b}(xs, mut ys, mut zs, len)\n                print(\"body{b} {{kind}} {{len}} {{hash(ys)}} {{hash(zs)}}\")\n            }}\n"
        ));
    }
    src.push_str("        }\n    }\n}\n");
    let vec = common::build_exe("vec_loops_gen", &src, &[]).unwrap_or_else(|e| panic!("generated program does not build:\n{e}\n{src}"));
    let dir = vec.parent().unwrap().to_path_buf();
    let novec = common::build_exe("vec_loops_gen_novec", &src, &["--opt=all,novec"]).expect("builds");
    let want = common::siq_in(&dir, &["run", "vec_loops_gen.sq"]);
    assert_eq!(want.status, 0, "{}{}", want.stdout, want.stderr);
    assert_eq!(want.stdout.lines().count(), 3 * 8 * bodies);
    assert_eq!(run(&novec, &[]).stdout, want.stdout, "scalar native differs from the interpreter");
    assert_eq!(run(&vec, &[]).stdout, want.stdout, "vector native differs from the interpreter");
}

#[test]
fn vecx_unroll_unique_neg_and_40_special_values_are_bit_equal() {
    // 1. Existing 19-kernel corpus under `--opt=all,vec,vecx` with SIR + register verification.
    let vecx = common::build_exe("vec_loops_vecx", SRC, &["--opt=all,vecx", "--verify", "--verify-regs"])
        .unwrap_or_else(|e| panic!("vecx build failed:\n{e}"));
    let dir = vecx.parent().unwrap().to_path_buf();
    for seed in ["1", "7"] {
        let want = common::siq_in(&dir, &["run", "vec_loops_vecx.sq", "--", "all", seed]);
        assert_eq!(want.status, 0, "{}", want.stderr);
        let got = run(&vecx, &["all", seed]);
        assert_eq!(got.status, 0, "{}", got.stderr);
        assert_eq!(got.stdout, want.stdout, "seed {seed}: vecx differs from interpreter");
    }
    // Check SIR emits hoisted List.unique and offset store_unique, and converges on --opt-again.
    let sir1 = common::siq_in(&dir, &["sir", "vec_loops_vecx.sq", "--opt=all,vec,vecx"]);
    assert_eq!(sir1.status, 0, "{}", sir1.stderr);
    assert!(sir1.stdout.contains("List.unique"), "vecx must hoist List.unique");
    assert!(sir1.stdout.contains("F64x2.store_unique.0") && sir1.stdout.contains("F64x2.store_unique.2"), "vecx must emit unrolled store_unique.0 and .2");
    let sir2 = common::siq_in(&dir, &["sir", "vec_loops_vecx.sq", "--opt=all,vec,vecx", "--opt-again"]);
    assert_eq!(sir2.status, 0, "{}", sir2.stderr);
    assert_eq!(sir2.stdout, sir1.stdout, "second run of vecx passes changed SIR");

    // 2. 40 special IEEE-754 values (NaNs, +/-0, subnormals, +/-inf, powers of 2, extremes) across lengths 0..70 and 10^6.
    let special_src = r#"fn special40() -> List[Float] {
    [
        0.0, Float.from_bits(-9223372036854775807 - 1),
        1.0, -1.0, 2.0, -2.0, 0.5, -0.5,
        0.25, -0.25, 4.0, -4.0, 8.0, -8.0,
        16.0, -16.0, 1024.0, -1024.0,
        Float.from_bits(1), Float.from_bits((-9223372036854775807 - 1) | 1),
        Float.from_bits(4503599627370495), Float.from_bits((-9223372036854775807 - 1) | 4503599627370495),
        Float.from_bits(4503599627370496), Float.from_bits((-9223372036854775807 - 1) | 4503599627370496),
        Float.from_bits(9218868437227405311), Float.from_bits(-2251799813685249),
        Float.from_bits(9218868437227405312), Float.from_bits(-2251799813685248),
        Float.from_bits(9221120237041090560), Float.from_bits(-1),
        Float.from_bits(9221120237041090561), Float.from_bits(9221120237041090600),
        1e-308, -1e-308, 1e308, -1e308,
        1e-100, -1e-100, 1e100, -1e100
    ]
}
fn fill_special(n: Int, shift: Int) -> List[Float] {
    let sp = special40()
    var out: List[Float] = []
    for i in 0..n {
        out.push(sp[(i + shift) % 40])
    }
    out
}
fn hash_bits(xs: List[Float]) -> Int {
    var h = 1469598103934665603
    for x in xs {
        h = (h ^ x.bits()).wrap_mul(1099511628211)
    }
    h
}
fn k_saxpy(xs: List[Float], mut ys: List[Float], a: Float) {
    for i in 0..ys.len() {
        ys[i] = a * xs[i] + ys[i]
    }
}
fn k_neg(xs: List[Float], mut ys: List[Float]) {
    for i in 0..ys.len() {
        ys[i] = -xs[i]
    }
}
fn k_sub_div(xs: List[Float], mut ys: List[Float]) {
    for i in 0..ys.len() {
        ys[i] = (ys[i] - xs[i]) / 2.0
    }
}
fn main() {
    for n in 0..71 {
        let xs = fill_special(n, 0)
        var y1 = fill_special(n, 7)
        let y1_alias = y1
        k_saxpy(xs, mut y1, 0.5)
        var y2 = fill_special(n, 13)
        k_neg(xs, mut y2)
        var y3 = fill_special(n, 19)
        k_sub_div(xs, mut y3)
        print("{n} {hash_bits(y1)} {hash_bits(y1_alias)} {hash_bits(y2)} {hash_bits(y3)} {xs.sum_tree().bits()} {xs.dot(y1_alias).bits()}")
    }
    // 10^6 length test for saxpy + neg + sum_tree + dot
    let big_n = 1000000
    let bx = fill_special(big_n, 0)
    var by = fill_special(big_n, 11)
    k_saxpy(bx, mut by, 0.25)
    k_neg(bx, mut by)
    print("big {hash_bits(by)} {bx.sum_tree().bits()} {bx.dot(by).bits()}")
}
"#;
    let sp_vecx = common::build_exe("vecx_special40", special_src, &["--opt=all,vecx", "--verify", "--verify-regs"])
        .unwrap_or_else(|e| panic!("special40 vecx build failed:\n{e}"));
    let sp_novec = common::build_exe("vecx_special40_novec", special_src, &["--opt=all,novec"])
        .unwrap_or_else(|e| panic!("special40 novec build failed:\n{e}"));
    let o_vecx = run(&sp_vecx, &[]);
    let o_novec = run(&sp_novec, &[]);
    assert_eq!(o_vecx.status, 0, "{}", o_vecx.stderr);
    assert_eq!(o_novec.status, 0, "{}", o_novec.stderr);
    assert_eq!(o_vecx.stdout, o_novec.stdout, "40 special values: vecx differs from scalar novec");
    assert_eq!(o_vecx.stdout.lines().count(), 72);
}

#[test]
fn vecx_mutants_are_caught() {
    let p = build("vec_loops_vecx_mut", SRC);
    let want = interp(&p, "vec_loops_vecx_mut", &["all", "1"]);
    // Unroll tail mutant: skips the 2-wide tail after the unrolled loop.
    let unroll = build_mutant("vec_loops_unroll_mut", "--opt=all,vecx,vecmut_unroll");
    let o = run(&unroll, &["all", "1"]);
    assert_ne!(o.stdout, want.stdout, "the corpus did not catch vecmut_unroll");
    // Existing tail and len mutants still caught under vecx.
    let tail = build_mutant("vec_loops_vecx_tail", "--opt=all,vecx,vecmut_tail");
    let ot = run(&tail, &["all", "1"]);
    assert_ne!(ot.stdout, want.stdout, "the corpus did not catch vecmut_tail under vecx");
    let len = build_mutant("vec_loops_vecx_len", "--opt=all,vecx,vecmut_len");
    let right = interp(&p, "vec_loops_vecx_mut", &["trap", "zip_y", "9", "2"]);
    assert_eq!(right.status, 101);
    let ol = run(&len, &["trap", "zip_y", "9", "2"]);
    assert!(ol.status != 101 || common::trap_message(&ol.stderr) != common::trap_message(&right.stderr), "the corpus did not catch vecmut_len under vecx: {}", ol.stderr);
}
