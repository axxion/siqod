//! `xs.zip(ys).map(f).sum()` and its relatives are one loop (`opt.fuse`, the stage `zip`): no list of pairs and no list of products is made, the shorter list ends
//! the loop, and the lines are those of the three calls (`tests/lib/fuse_zip.out` was recorded by the compiler before the stage existed).

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("lib/fuse_zip.sq");
const WANT: &str = include_str!("lib/fuse_zip.out");

#[test]
fn the_fused_zip_chains_print_what_the_calls_printed_on_the_interpreter() {
    let got = common::interp_named("fuse_zip.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_fused_zip_chains_print_what_the_calls_printed_natively() {
    for flags in [vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("fuse_zip", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The fused loop holds no list between the stages: no list of pairs, no list of products.
#[test]
fn a_zip_map_sum_makes_no_list() {
    let src = "fn dot(r: List[Float], x: List[Float]) -> Float {\n    r.zip(x).map(|p| p.0 * p.1).sum()\n}\n\nfn main() {\n    print(dot([1.0, 2.0], [3.0, 4.0]))\n}\n";
    let dir = common::program("zipdot.sq", src);
    let on = common::siq_in(&dir, &["sir", "zipdot.sq", "--opt=all"]);
    assert_eq!(on.status, 0, "{}", on.stderr);
    let dump = format!("\n{}", on.stdout);
    let body = dump.split("\nfn ").find(|f| f.starts_with("dot$fuse") || f.starts_with("main$fuse")).expect("a fused function in the dump");
    assert!(!body.contains("List.push") && !body.contains("builtin list") && !body.contains("with_capacity") && !body.contains("List.zip") && !body.contains("tuple "), "{body}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The census: a loop that takes the pairs of `zip` or `enumerate` apart makes no list of them, whatever the parts are and whichever of them the loop reads. The parts of a pair of numbers are read
/// one by one (`List.fldu.K`, by `elemfld`) before `pair_fuse` looks, those of a pair with a text as one element. A loop that reads only the number of a pair with a struct
/// (`pq.1`) reads the word behind that struct.
#[test]
fn a_loop_over_pairs_makes_no_list_of_them() {
    let of = |t: &str| match t {
        "Int" => "[1, 2, 3]",
        "Float" => "[1.5, 2.5]",
        "Bool" => "[true, false, true]",
        "Char" => "['a', 'b']",
        "Str" => "[\"x\", \"y\", \"z\"]",
        _ => "[P { a: 1, b: 2.5 }, P { a: 3, b: 4.5 }]",
    };
    let types = ["Int", "Float", "Bool", "Char", "Str", "P"];
    let mut src = String::from("struct P {\n    a: Int\n    b: Float\n}\n\n");
    let mut main = String::new();
    let mut n = 0;
    let show = |v: &str, t: &str| if t == "P" { format!("{{{v}.a}}/{{{v}.b}}") } else { format!("{{{v}}}") };
    for a in types {
        for b in types {
            for (pat, text) in [("(p, q)", format!("{}{}", show("p", a), show("q", b))), ("(p, _q)", show("p", a)), ("(_p, q)", show("q", b)), ("pq", show("pq.0", a)), ("pq", show("pq.1", b))] {
                src += &format!("fn f{n}(xs: List[{a}], ys: List[{b}]) -> Str {{\n    var s = \"\"\n    for {pat} in xs.zip(ys) {{\n        s += \"{text}\"\n    }}\n    s\n}}\n\n");
                main += &format!("    print(f{n}({}, {}))\n", of(a), of(b));
                n += 1;
            }
        }
        for (pat, text) in [("(i, p)", format!("{{i}}{}", show("p", a))), ("(i, _p)", "{i}".to_string()), ("(_i, p)", show("p", a)), ("ip", show("ip.1", a))] {
            src += &format!("fn f{n}(xs: List[{a}]) -> Str {{\n    var s = \"\"\n    for {pat} in xs.enumerate() {{\n        s += \"{text}\"\n    }}\n    s\n}}\n\n");
            main += &format!("    print(f{n}({}))\n", of(a));
            n += 1;
        }
    }
    let src = format!("{src}fn main() {{\n{main}}}\n");
    let dir = common::program("census.sq", &src);
    let calls = |flag: &str| {
        let o = common::siq_in(&dir, &["sir", "census.sq", flag]);
        assert_eq!(o.status, 0, "{flag}: {}{}", o.stdout, o.stderr);
        o.stdout.matches("call List.zip[").count() + o.stdout.matches("call List.enumerate[").count()
    };
    for flag in ["--opt=all", "--opt=all,flat", "--opt=all,flat,flattup"] {
        assert_eq!(calls(flag), 0, "{flag}");
    }
    assert_eq!(calls("--opt=all,nofuse"), n);
    let _ = std::fs::remove_dir_all(&dir);
    let want = common::interp_named("census.sq", &src, &[], &["--no-opt"]).unwrap();
    assert_eq!(want.lines().count(), n);
    assert_eq!(common::interp_named("census.sq", &src, &[], &[]).unwrap(), want);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks"], vec!["--check-leaks", "--flat-lists"]] {
        let exe = common::build_exe("census", &src, &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
