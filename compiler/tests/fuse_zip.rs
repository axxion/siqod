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
