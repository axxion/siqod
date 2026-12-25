//! Associated functions of a trait (`P.make()`), above all the ones an `impl` leaves to the trait's default body. The lowering took the type
//! they are called on from their result: a function giving an `Int` ran as if `Self` were `Int`, so `siq check` said ok and `run` and `build`
//! stopped (`T.make` is not available, E0481), or, with an `impl` for `Int` too, the program printed the answer of `Int`. The interpreter,
//! native code with and without the optimizer, and wasm print the lines of `trait_statics/statics.out`, written by hand.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("trait_statics/statics.sq");
const WANT: &str = include_str!("trait_statics/statics.out");

#[test]
fn the_type_named_is_self_on_the_interpreter() {
    let got = common::interp_named("statics.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_type_named_is_self_in_native_code() {
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("statics", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), common::text(&out.stderr).as_str()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&common::text(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[test]
fn the_type_named_is_self_on_wasm() {
    let node = std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    if !node {
        eprintln!("skipped: no node");
        return;
    }
    let bytes = common::build_target("statics.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("statics-wasm");
    let path = dir.join("statics.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = std::process::Command::new("node").arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&common::text(&out.stdout)), lf(WANT), "wasm: {}", common::text(&out.stderr));
}

/// A method is no value, and neither is a function the compiler makes: `check` says it, instead of `run` and `build`.
#[test]
fn a_method_as_a_value_is_refused_by_check() {
    let p = "struct P{\na:Int\n}\nimpl P{\nfn add(self,b:Int)->Int{\nself.a+b\n}\n}\n";
    for (line, says) in [("let f=P{a:1}.add\nprint(f(3))", "`add` is a method of `P`: it is called, it is no value"), ("let f=Float.from_bits\nprint(f(3))", "`Float.from_bits` is built into the compiler, so it is no function value")] {
        let found = common::findings(&format!("{p}fn main(){{\n{line}\n}}\n"));
        assert!(found.iter().any(|(c, m)| c == "E0425" && m.contains(says)), "{line}: {found:?}");
    }
    // A built-in type named with its arguments has the functions it has, and no other (it was accepted, and `run` stopped at `value:List`).
    assert_eq!(common::codes("fn main(){\nprint(List[Int].bogus(3))\n}\n"), ["E0425"]);
    // Called with type arguments it is a call.
    assert_eq!(common::codes("fn main(){\nlet x=3\nprint(x.to[Float]())\n}\n"), Vec::<String>::new());
}
