//! The fixed-tree sums `sum_tree` and `dot` (item 9.214 of docs/tasks.md). The order is part of the definition: four accumulators take the elements by place
//! modulo 4, the up to three elements that are left are added to the first in order, the result is `(a0 + a1) + (a2 + a3)`. This file computes the same
//! numbers in Rust (IEEE doubles, no fused operation) and compares them with what `lib/dot_tree.sq` prints on the interpreter and as native
//! executables with and without the vector loops, at every length from 0 to 70 and at 10^6.

mod common;

const SRC: &str = include_str!("lib/dot_tree.sq");

fn mix(s: i64) -> i64 {
    s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)
}

fn data(n: usize, seed: i64) -> Vec<f64> {
    let mut s = seed;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        s = mix(s);
        let m = ((s >> 33) & 2147483647) % 1000;
        let e = (((s >> 8) & 1023) % 41) - 20;
        let v = (0.5 + m as f64 / 1000.0) * f64::from_bits(((1023 + e) as u64) << 52);
        out.push(if ((s >> 40) & 1) == 0 { v } else { -v });
    }
    out
}

fn tree(n: usize, term: impl Fn(usize) -> f64) -> f64 {
    let n4 = n - n % 4;
    let (mut a0, mut a1, mut a2, mut a3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut i = 0;
    while i < n4 {
        a0 += term(i);
        a1 += term(i + 1);
        a2 += term(i + 2);
        a3 += term(i + 3);
        i += 4;
    }
    while i < n {
        a0 += term(i);
        i += 1;
    }
    (a0 + a1) + (a2 + a3)
}

fn golden() -> String {
    let mut out = String::new();
    for n in (0..71).chain([1000000]) {
        let xs = data(n, 1);
        let ys = data(n, 2);
        let s = tree(n, |i| xs[i]);
        let d = tree(n, |i| xs[i] * ys[i]);
        out.push_str(&format!("{n} {} {}\n", s.to_bits() as i64, d.to_bits() as i64));
    }
    out
}

#[test]
fn the_fixed_tree_has_the_same_bits_in_every_build() {
    let want = golden();
    let vec = common::build_exe("dot_tree", SRC, &[]).unwrap_or_else(|e| panic!("does not build:\n{e}"));
    let novec = common::build_exe("dot_tree_novec", SRC, &["--opt=all,novec"]).expect("builds");
    for (what, exe) in [("native", &vec), ("native without the vector loops", &novec)] {
        let o = common::run_exe(exe, &[]);
        assert_eq!(common::text(&o.stdout), want, "{what} differs from the order of the definition");
    }
    let dir = vec.parent().unwrap().to_path_buf();
    let i = common::siq_in(&dir, &["run", "dot_tree.sq"]);
    assert_eq!(i.status, 0, "{}", i.stderr);
    assert_eq!(i.stdout, want, "the interpreter differs from the order of the definition");
}

#[test]
fn the_tree_is_not_the_sequential_sum_and_a_trap_on_different_lengths() {
    // the cancellation list of 9.210: left to right 1.0, four lanes merged as (a0 + a1) + (a2 + a3) 0.0
    let src = "fn main() {\n    let xs = [1e16, 1.0, -1e16, 1.0, 1e-16, 1e16, -1e16, 1.0]\n    print(\"{xs.sum().bits()} {xs.sum_tree().bits()}\")\n    let ys = [1.0, 2.0]\n    print(ys.dot([1.0]).bits())\n}\n";
    let (out, err) = common::interp_full(src, &[]).expect("runs");
    assert_eq!(out, format!("{} {}\n", 1.0f64.to_bits() as i64, 0.0f64.to_bits() as i64));
    assert!(err.unwrap_or_default().contains("dot: the lists have different lengths (2 and 1)"));
}

/// WebAssembly (no vector types, the scalar form of the library) when node is on the path: the same bits.
#[test]
fn the_fixed_tree_has_the_same_bits_on_webassembly() {
    let works = std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    if !works {
        eprintln!("node is not on the path: the WebAssembly leg is skipped");
        return;
    }
    let wasm = common::build_exe("dot_tree_wasm", SRC, &["--target", "wasm"]).unwrap_or_else(|e| panic!("does not build for wasm:\n{e}"));
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
    let o = std::process::Command::new("node").arg("--no-warnings").arg(script).arg(&wasm).output().expect("node runs");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(common::text(&o.stdout), golden(), "WebAssembly differs from the order of the definition");
}

#[test]
fn vecx_tree_reduction_is_bit_equal_and_catches_mutant() {
    let want = golden();
    let vecx = common::build_exe("dot_tree_vecx", SRC, &["--opt=all,vecx", "--verify", "--verify-regs"])
        .unwrap_or_else(|e| panic!("dot_tree vecx does not build:\n{e}"));
    let o = common::run_exe(&vecx, &[]);
    assert_eq!(common::text(&o.stdout), want, "vecx 2x F64x2 tree differs from the definition");
    let dir = vecx.parent().unwrap().to_path_buf();
    let sir = common::siq_in(&dir, &["sir", "dot_tree_vecx.sq", "--opt=all,vec,vecx"]);
    assert_eq!(sir.status, 0, "{}", sir.stderr);
    assert!(sir.stdout.contains("F64x2.load_unchecked.2") && sir.stdout.contains("F64x2.add"), "vecx must vectorize sum_tree/dot with 2x F64x2");
    // Mutant: swaps a1 and a2 in the 2x F64x2 exit so merge order is (a0+a2)+(a1+a3).
    let mdir = common::program("dot_tree_mut.sq", SRC);
    let mexe = mdir.join("dot_tree_mut.exe");
    let mexe_s = mexe.to_string_lossy().to_string();
    let args = ["build", "dot_tree_mut.sq", "-o", mexe_s.as_str(), "--opt=all,vecx,vecmut_tree"];
    let refused = common::siq_in(&mdir, &args);
    assert_ne!(refused.status, 0, "vecmut_tree must be refused without SIQ_ALLOW_VEC_MUTANT");
    let built = common::siq_in_env(&mdir, &args, "SIQ_ALLOW_VEC_MUTANT", std::ffi::OsStr::new("1"));
    assert_eq!(built.status, 0, "{}{}", built.stdout, built.stderr);
    let mo = common::run_exe(&mexe, &[]);
    assert_ne!(common::text(&mo.stdout), want, "dot_tree golden did not catch vecmut_tree");
}


/// The VECX tree loop replaces the scalar tree loop with two `F64x2` accumulators. It must not drop an
/// instruction of the body that can trap: an integer operation that can overflow, or a checked list read
/// that is not one of the four accumulator reads. Both programs trap on the interpreter and in every
/// native build; before the check in `vecloop.tree_vector_loop`, the `--opt=all,vecx` build skipped the
/// trapping instruction for the vectorized iterations and printed a result.
#[test]
fn vecx_tree_loop_does_not_skip_a_trap_in_the_body() {
    let overflow = r#"
fn tree(xs: List[Float], n: Int) -> Float {
    let n4 = n - n % 4
    var i = 0
    var a0 = 0.0
    var a1 = 0.0
    var a2 = 0.0
    var a3 = 0.0
    while i < n4 {
        let junk = i * 3000000000000000000
        a0 += xs[i]
        a1 += xs[i + 1]
        a2 += xs[i + 2]
        a3 += xs[i + 3]
        i += 4
    }
    while i < n {
        a0 += xs[i]
        i += 1
    }
    (a0 + a1) + (a2 + a3)
}
fn main() {
    var xs: List[Float] = []
    for i in 0..16 { xs.push((i + 1).to[Float]()) }
    print("{tree(xs, 12).bits()}")
}
"#;
    let checked_read = r#"
fn tree(xs: List[Float], n: Int) -> Float {
    let n4 = n - n % 4
    let j = n + 100
    var i = 0
    var a0 = 0.0
    var a1 = 0.0
    var a2 = 0.0
    var a3 = 0.0
    while i < n4 {
        let junk = xs[j]
        a0 += xs[i]
        a1 += xs[i + 1]
        a2 += xs[i + 2]
        a3 += xs[i + 3]
        i += 4
    }
    while i < n {
        a0 += xs[i]
        i += 1
    }
    (a0 + a1) + (a2 + a3)
}
fn main() {
    var xs: List[Float] = []
    for i in 0..16 { xs.push((i + 1).to[Float]()) }
    print("{tree(xs, 12).bits()}")
}
"#;
    for (name, src, want) in [("tree_overflow", overflow, "integer overflow: does not fit in Int"), ("tree_checked_read", checked_read, "index 112 out of bounds for length 16")] {
        let (out, trap) = common::interp_full(src, &[]).expect("the interpreter runs the program");
        assert_eq!(out, "", "{name}: the interpreter printed before the trap");
        assert_eq!(trap.as_deref(), Some(want), "{name}: the interpreter trap message");
        let exe = common::build_exe(name, src, &["--opt=all,vecx"]).unwrap_or_else(|e| panic!("{name} does not build:\n{e}"));
        let o = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        let stderr = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(101), "{name}: native status\n{stderr}");
        assert!(common::trap_message(&stderr).contains(want), "{name}: native trap message `{}`", common::trap_message(&stderr));
        assert_eq!(String::from_utf8_lossy(&o.stdout), "", "{name}: native printed before the trap");
    }
}
