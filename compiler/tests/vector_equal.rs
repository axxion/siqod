//! The equality corpus of the vector paths (item 9.210 of docs/tasks.md): a vector way to compute what a scalar loop computes must
//! give the same bits, in the same order of operations, with the same trap. The program is `lib/vec_equal.sq`; its sections run on
//! the interpreter (the oracle) and as a native executable, and the two outputs must be the same text.
//!
//! What it holds: (1) matrix shapes from `1x1x1` to `129x257x513`, three kinds of data (mixed signs and magnitudes, signed zeros,
//! infinities, NaNs and subnormals, small integers) and every kernel against the scalar loop, compared on `bits()`; (2) the
//! witnesses: fused against unfused, the cancellation list summed in every lane layout, NaN operands in a scalar and in a lane;
//! (3) the position of a trap (an index out of range at every offset from the end of a list, in each of the three lists) of the
//! scalar loop, of the vector loop behind its guard and of the vector loop without one; (4) the alias matrix of a loop that
//! reads a list and writes it a few places on, in both directions; (5) random elementwise bodies, scalar against two lanes with a
//! scalar tail. A deliberately reassociated kernel (`reassoc`: the `k` range summed in two halves) must be caught.
//!
//! What it cannot hold: the list a trapping loop leaves behind (a trap ends the program, there is no way to look at it), so a
//! trap is compared by its text and its status; the vector loops run on the interpreter and on native x86-64 and arm64 only
//! (WebAssembly has no vector types today: E0218), so the leg of that target is the scalar loop alone.

mod common;

use std::path::PathBuf;

const SRC: &str = include_str!("lib/vec_equal.sq");

/// The kernels the corpus must find equal to the scalar loop wherever they apply (`n/a` where the shape is not theirs).
const EQUAL: [&str; 3] = ["exp_tile", "vecj", "guard_vecj"];

struct Prog {
    dir: PathBuf,
    exe: PathBuf,
}

fn build(name: &str, src: &str) -> Prog {
    let exe = common::build_exe(name, src, &[]).unwrap_or_else(|e| panic!("{name} does not build:\n{e}"));
    Prog { dir: exe.parent().unwrap().to_path_buf(), exe }
}

fn native(p: &Prog, args: &[&str]) -> common::Out {
    let o = common::run_exe(&p.exe, args);
    common::Out { status: o.status.code().unwrap_or(-1), stdout: common::text(&o.stdout), stderr: common::text(&o.stderr) }
}

fn interp(p: &Prog, name: &str, args: &[&str]) -> common::Out {
    let file = format!("{name}.sq");
    let mut all = vec!["run", file.as_str(), "--"];
    all.extend_from_slice(args);
    common::siq_in(&p.dir, &all)
}

/// Both runs of one section: they must print the same and end the same way.
fn both(p: &Prog, name: &str, args: &[&str]) -> common::Out {
    let n = native(p, args);
    let i = interp(p, name, args);
    assert_eq!(i.status, n.status, "{args:?}: the interpreter and the native build ended differently:\n{}{}\n--\n{}{}", i.stdout, i.stderr, n.stdout, n.stderr);
    assert_eq!(i.stdout, n.stdout, "{args:?}: the interpreter and the native build printed different text");
    if n.status != 0 {
        assert_eq!(common::trap_message(&i.stderr), common::trap_message(&n.stderr), "{args:?}: the trap texts differ");
    }
    n
}

fn lines(o: &common::Out) -> Vec<Vec<String>> {
    o.stdout.lines().map(|l| l.split(' ').map(str::to_string).collect()).collect()
}

#[test]
fn every_kernel_is_bit_equal_to_the_scalar_loop_and_a_reassociated_one_is_caught() {
    let p = build("vec_equal", SRC);
    let mut caught = 0;
    let mut checked = 0;
    let mut lib = 0;
    // (shape, run on the interpreter too)
    for (shape, slow) in [("1x1x1", true), ("3x5x7", true), ("8x16x12", true), ("4x3x4", true), ("17x33x65", true), ("64x64x64", false), ("129x257x513", false)] {
        let o = if slow { both(&p, "vec_equal", &["mm", shape]) } else { native(&p, &["mm", shape]) };
        assert_eq!(o.status, 0, "{shape}: {}", o.stderr);
        let k: usize = shape.split('x').nth(1).unwrap().parse().unwrap();
        for l in lines(&o) {
            let (kind, kernel, res) = (&l[1], &l[2], &l[3]);
            if EQUAL.contains(&kernel.as_str()) {
                assert!(res == "equal" || res == "n/a", "{shape} {kind} {kernel}: {res}");
                checked += (res == "equal") as usize;
            }
            // the library functions (9.211) apply to every shape: no `n/a`
            if kernel.starts_with("lib") {
                assert_eq!(res, "equal", "{shape} {kind} {kernel}");
                lib += 1;
            }
            // `matmul` is `matmul_acc` into zeros, and row i of it is `matmul` of row i of `a`
            if kernel == "matmul" {
                assert_eq!(l[3..], ["equal", "rows", "equal"], "{shape} {kind}: {}", l.join(" "));
                lib += 1;
            }
            if kernel == "reassoc" && kind == "mixed" && k >= 3 {
                assert_eq!(res, "DIFF", "{shape}: the kernel that sums k in two halves was not caught");
                caught += 1;
            }
        }
    }
    assert!(checked >= 20 && caught >= 5 && lib >= 7 * 3 * 6, "the corpus ran too little: {checked} equal results, {caught} caught, {lib} of the library");
}

#[test]
fn witnesses_of_fused_and_regrouped_float_work() {
    let p = build("vec_equal_values", SRC);
    let o = both(&p, "vec_equal_values", &["values"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let text = &o.stdout;
    // the product rounds before the sum: 0, not the -2^-54 (bits -4859383997932765184) that a fused operation gives
    assert!(text.contains("witness scalar 0 lane0 0 lane1 0 fused-would-be -4859383997932765184"), "{text}");
    // the same eight numbers in every lane layout: the merge order belongs to the specification of a tree
    assert!(text.contains("sum left-to-right 1.0\n"), "{text}");
    assert!(text.contains("sum two-lanes 4.0\n"), "{text}");
    assert!(text.contains("sum four-lanes-in-order 2.0\n"), "{text}");
    assert!(text.contains("sum four-lanes-pairwise 0.0\n"), "{text}");
    // the NaN a machine makes is one quiet NaN in a scalar operation and in a lane, on both runtimes (and so is every NaN made from
    // bits): no payload or sign reaches the program, so no target can differ in one
    assert!(text.contains("default-nan mul 9221120237041090560 lane 9221120237041090560 sub 9221120237041090560 lane 9221120237041090560 made 9221120237041090560\n"), "{text}");
    // NaN operands: a lane gives the bits the scalar operation gives, whichever operand is the NaN (the interpreter and the
    // native build print the same text, which `both` checked; the payload they agree on is what the lines carry)
    let nans: Vec<_> = text.lines().filter(|l| l.starts_with("nan ")).collect();
    assert_eq!(nans.len(), 16);
    assert!(nans.iter().all(|l| l.ends_with("lanes equal")), "{text}");
}

#[test]
fn a_trap_in_the_guarded_vector_loop_is_the_scalar_loops_trap() {
    let p = build("vec_equal_trap", SRC);
    // m = 8, k = 3, n = 10: a is 24 long, b 30, c 80; the deficit puts the first index out of range 1 to 9 places before the end
    // (every offset inside a pair, a tile of 4 and a row of 10) or at the start (the whole list)
    let mut traps = 0;
    for which in ["a", "b", "c"] {
        let len = match which {
            "a" => 24,
            "b" => 30,
            _ => 80,
        };
        for deficit in ["1", "2", "3", "4", "5", "9", &len.to_string()] {
            let want = native(&p, &["trap", "ref", which, deficit]);
            assert_eq!(want.status, 101, "{which} {deficit}: the scalar loop must trap\n{}", want.stdout);
            for kernel in ["guard_vecj", "naive_vecj", "lib", "lib_kb3", "lib_scalar"] {
                let got = native(&p, &["trap", kernel, which, deficit]);
                assert_eq!(got.status, 101, "{kernel} {which} {deficit}: {}", got.stdout);
                assert_eq!(common::trap_message(&got.stderr), common::trap_message(&want.stderr), "{kernel} {which} {deficit}");
            }
            traps += 1;
        }
    }
    // the interpreter is the oracle for the text: a few of them
    for (which, deficit) in [("c", "1"), ("c", "3"), ("b", "2"), ("a", "5")] {
        let want = native(&p, &["trap", "ref", which, deficit]);
        for kernel in ["ref", "guard_vecj", "naive_vecj", "lib", "lib_kb3"] {
            let i = interp(&p, "vec_equal_trap", &["trap", kernel, which, deficit]);
            assert_eq!(i.status, 101, "{kernel} {which} {deficit}");
            assert_eq!(common::trap_message(&i.stderr), common::trap_message(&want.stderr), "{kernel} {which} {deficit}: the interpreter's trap");
        }
    }
    assert_eq!(traps, 21);
}

#[test]
fn a_loop_that_reads_a_list_and_writes_it_a_few_places_on_is_kept_scalar_where_a_vector_would_reorder_it() {
    let p = build("vec_equal_shift", SRC);
    for s in -3..=3 {
        let arg = s.to_string();
        let want = both(&p, "vec_equal_shift", &["shift", "ref", &arg]);
        let guard = both(&p, "vec_equal_shift", &["shift", "guard", &arg]);
        assert_eq!(guard.stdout, want.stdout, "shift {s}: the guarded vector loop must give the scalar loop's list");
        // the vector loop without the test reads a stale lane when a write lands inside the next vector
        let naive = both(&p, "vec_equal_shift", &["shift", "naive_vec", &arg]);
        if s == 1 {
            assert_ne!(naive.stdout, want.stdout, "shift 1 must reorder the loop: the test is blind");
        } else {
            assert_eq!(naive.stdout, want.stdout, "shift {s}");
        }
    }
}

// --------------------------------------------------------------------------------------------------- random bodies
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }
}

enum E {
    Leaf(usize),
    Const(&'static str),
    Bin(char, Box<E>, Box<E>),
}

const CONSTS: [&str; 7] = ["0.5", "(-1.0)", "3.0", "0.001", "1e300", "(-0.0)", "7.0"];

fn tree(rng: &mut Rng, depth: u32) -> E {
    if depth == 0 || rng.below(5) == 0 {
        return if rng.below(4) == 0 { E::Const(CONSTS[rng.below(7) as usize]) } else { E::Leaf(rng.below(3) as usize) };
    }
    let op = ['+', '-', '*', '/'][rng.below(4) as usize];
    E::Bin(op, Box::new(tree(rng, depth - 1)), Box::new(tree(rng, depth - 1)))
}

fn render(e: &E, vector: bool) -> String {
    match e {
        E::Leaf(i) => ["x", "y", "z"][*i].to_string(),
        E::Const(c) => if vector { format!("F64x2.splat({c})") } else { c.to_string() },
        E::Bin(op, l, r) => format!("({} {op} {})", render(l, vector), render(r, vector)),
    }
}

/// The text of `gen_all` for `count` random bodies.
fn generated(seed: u64, count: usize) -> String {
    let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(1));
    let mut out = String::new();
    let mut calls = String::new();
    for g in 0..count {
        let e = tree(&mut rng, 4);
        let (s, v) = (render(&e, false), render(&e, true));
        out += &format!(
            "fn g{g}_scalar(xs: List[Float], ys: List[Float], zs: List[Float]) -> List[Float] {{\n    var out = zeros_like(xs.len())\n    for i in 0..xs.len() {{\n        let x = xs[i]\n        let y = ys[i]\n        let z = zs[i]\n        out[i] = {s}\n    }}\n    out\n}}\n\n"
        );
        out += &format!(
            "fn g{g}_vec(xs: List[Float], ys: List[Float], zs: List[Float]) -> List[Float] {{\n    var out = zeros_like(xs.len())\n    var i = 0\n    while i + 2 <= xs.len() {{\n        let x = F64x2.load(xs, i)\n        let y = F64x2.load(ys, i)\n        let z = F64x2.load(zs, i)\n        let r = {v}\n        r.store(mut out, i)\n        i += 2\n    }}\n    while i < xs.len() {{\n        let x = xs[i]\n        let y = ys[i]\n        let z = zs[i]\n        out[i] = {s}\n        i += 1\n    }}\n    out\n}}\n\n"
        );
        calls += &format!("            let s{g} = g{g}_scalar(xs, ys, zs)\n            print(\"g{g} {{len}} {{kind}} {{if same(s{g}, g{g}_vec(xs, ys, zs)) {{ \"equal\" }} else {{ \"DIFF\" }}}} {{hash(s{g})}}\")\n");
    }
    out += &format!("fn gen_all() {{\n    for kind in 0..3 {{\n        for len in [1, 2, 3, 7, 8, 33] {{\n            let xs = gen(kind, len, 1 + len)\n            let ys = gen(kind, len, 100 + len)\n            let zs = gen(kind, len, 200 + len)\n{calls}        }}\n    }}\n}}\n");
    out
}

#[test]
fn random_elementwise_bodies_give_the_same_bits_in_two_lanes_and_one() {
    let old = "fn gen_all() {\n    print(\"no generated bodies\")\n}\n";
    assert!(SRC.contains(old), "the placeholder of the generated bodies is gone");
    let mut equal = 0;
    for seed in [1u64, 2] {
        let src = SRC.replace(old, &generated(seed, 10));
        let name = format!("vec_equal_gen{seed}");
        let p = build(&name, &src);
        let o = both(&p, &name, &["gen", "0"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for l in lines(&o) {
            assert_eq!(l[3], "equal", "seed {seed}: {}", l.join(" "));
            equal += 1;
        }
    }
    assert_eq!(equal, 2 * 10 * 3 * 6);
}

/// The shapes are drawn at random too: a nest of three loops whose bounds the compiler cannot see (they come from the arguments).
#[test]
fn random_shapes_with_opaque_bounds_are_bit_equal() {
    let p = build("vec_equal_rand", SRC);
    let mut rng = Rng(12345);
    for _ in 0..12 {
        let shape = format!("{}x{}x{}", 1 + rng.below(23), 1 + rng.below(23), 1 + rng.below(23));
        let o = native(&p, &["mm", &shape]);
        assert_eq!(o.status, 0, "{shape}: {}", o.stderr);
        for l in lines(&o) {
            if EQUAL.contains(&l[2].as_str()) {
                assert!(l[3] == "equal" || l[3] == "n/a", "{shape}: {}", l.join(" "));
            }
            if l[2].starts_with("lib") {
                assert_eq!(l[3], "equal", "{shape}: {}", l.join(" "));
            }
        }
    }
}
