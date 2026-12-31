//! The SIMD vector types as a whole: a method that the checker lists must exist on every backend, and one that no
//! backend has must be a diagnostic (an unknown method of a vector type used to pass `siq check` and do nothing in
//! native code). `lib/simd_table.sq` runs every method against a scalar reference; this file requires that each
//! method of the library's vector types is named there, runs the program on the interpreter and in native code,
//! and checks the diagnostics for a method that is not there.

mod common;

use std::collections::BTreeSet;

const VECTORS: [&str; 5] = ["U8x16", "I32x4", "I64x2", "F32x4", "F64x2"];

/// The `pub fn` names of every `impl TYPE { ... }` block of the vector types in the library sources.
fn declared_methods() -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for file in ["core.sq", "simd.sq"] {
        let text = std::fs::read_to_string(common::root().join("compiler/std").join(file)).unwrap().replace("\r\n", "\n");
        let mut current: Option<String> = None;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("impl ") {
                let name = rest.trim_end_matches('{').trim();
                current = VECTORS.iter().find(|v| **v == name).map(|v| v.to_string());
            } else if line.starts_with('}') {
                current = None;
            } else if let (Some(t), Some(rest)) = (&current, line.strip_prefix("pub fn ")) {
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                out.insert((t.clone(), name));
            }
        }
    }
    out
}

fn table_source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/lib/simd_table.sq")).unwrap().replace("\r\n", "\n")
}

#[test]
fn every_method_of_a_vector_type_is_in_the_table_program() {
    let src = table_source();
    let methods = declared_methods();
    assert!(methods.len() > 60, "found {} methods", methods.len());
    let mut missing = vec![];
    for (t, name) in &methods {
        // Used as a call of the type (`F32x4.load(`) or of a value (`a.min(`), in a function of that type's section.
        let call = format!(".{name}(");
        let section = src.split("// ------------------------------------------------------------------ ").find(|s| s.starts_with(t.as_str())).unwrap_or("");
        if !section.contains(&call) {
            missing.push(format!("{t}.{name}"));
        }
    }
    assert!(missing.is_empty(), "methods of vector types that tests/lib/simd_table.sq does not call: {missing:?}");
}

#[test]
fn the_table_program_matches_its_reference_on_the_interpreter() {
    let out = common::interp(&table_source()).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out, std::fs::read_to_string(common::root().join("compiler/tests/lib/simd_table.out")).unwrap().replace("\r\n", "\n"));
    assert!(!out.contains("BAD"), "{out}");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_table_program_matches_its_reference_in_native_code() {
    let path = common::build_exe("simd-table", &table_source(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert_eq!(out, std::fs::read_to_string(common::root().join("compiler/tests/lib/simd_table.out")).unwrap().replace("\r\n", "\n"));
}

/// A method no backend implements is an error at the call, with the stable code `E0425` and the span of the name.
#[test]
fn an_unknown_method_of_a_vector_or_buffer_type_is_a_diagnostic() {
    let cases: Vec<(String, String)> = vec![
        ("F32x4".into(), "let v = F32x4.splat(1.0)\n    v.nosuch(1)".into()),
        ("I32x4".into(), "let v = I32x4.splat(1)\n    v.nosuch(1)".into()),
        ("I64x2".into(), "let v = I64x2.splat(1)\n    v.nosuch(1)".into()),
        ("F64x2".into(), "let v = F64x2.splat(1.0)\n    v.nosuch(1)".into()),
        ("U8x16".into(), "let v = U8x16.splat(1)\n    v.nosuch(1)".into()),
        ("Buf[U8]".into(), "let v: Buf[U8] = Buf.new(4)\n    v.nosuch(1)".into()),
        ("Bytes".into(), "let v = \"abc\".to_bytes()\n    v.nosuch(1)".into()),
        ("Array[Int, 3]".into(), "let v: Array[Int, 3] = [1, 2, 3]\n    v.nosuch(1)".into()),
    ];
    for (ty, body) in cases {
        let src = format!("fn main() {{\n    {body}\n}}\n");
        let found = common::check_json(&src);
        assert_eq!(found.len(), 1, "{ty}: {found:?}");
        let d = &found[0];
        assert_eq!(d.get("code").and_then(|c| c.as_str()), Some("E0425"), "{ty}");
        let at = d.get("at").unwrap();
        let line = at.get("line").and_then(|x| x.as_i64()).unwrap();
        let col = at.get("col").and_then(|x| x.as_i64()).unwrap();
        let len = at.get("len").and_then(|x| x.as_i64()).unwrap();
        assert_eq!((line, col, len), (src.lines().count() as i64 - 1, 7, 6), "{ty}: the span is the method name");
        assert!(d.get("msg").and_then(|m| m.as_str()).unwrap().contains("has no method `nosuch`"), "{ty}");
    }
    // The case of the report: a store that does not exist.
    let src = "fn main() {\n    var a: List[F32] = [0.0, 0.0, 0.0, 0.0]\n    let v = F32x4.of(1.0, 2.0, 3.0, 4.0)\n    v.nosuch(a, 0)\n    print(a)\n}\n";
    assert_eq!(common::codes(src), vec!["E0425"]);
}

/// A load or store of a vector out of range traps like indexing does: the same message on the interpreter and in native
/// code, for a list and for a buffer, at the first lane that is out and at a negative index.
#[test]
fn vector_loads_and_stores_are_bounds_checked() {
    let cases: [(&str, &str); 8] = [
        ("let xs: List[F32] = [1.0, 2.0, 3.0]
    print(F32x4.load(xs, 0))", "index 3 out of bounds for length 3"),
        ("var xs: List[F32] = [1.0, 2.0, 3.0, 4.0]
    F32x4.splat(1.0).store(mut xs, 1)", "index 4 out of bounds for length 4"),
        ("var xs: List[I32] = [1, 2, 3, 4]
    I32x4.splat(1).store(mut xs, -1)", "index -1 out of bounds for length 4"),
        ("let xs: List[I32] = [1, 2, 3, 4]
    print(I32x4.load(xs, 4))", "index 4 out of bounds for length 4"),
        ("var xs: List[Float] = [1.0, 2.0]
    F64x2.splat(1.0).store(mut xs, 1)", "index 2 out of bounds for length 2"),
        ("let b: Buf[F32] = Buf.new(6)
    print(F32x4.load_buf(b, 3))", "index 6 out of bounds for length 6"),
        ("var b: Buf[I32] = Buf.new(6)
    I32x4.splat(1).store_buf(mut b, 5)", "index 8 out of bounds for length 6"),
        ("var b: Buf[Int] = Buf.new(3)
    I64x2.splat(1).store_buf(mut b, 2)", "index 3 out of bounds for length 3"),
    ];
    for (k, (body, want)) in cases.iter().enumerate() {
        let src = format!("fn main() {{
    {body}
}}
");
        assert_eq!(common::interp(&src), Err(want.to_string()), "interpreter: {body}");
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        {
            let path = common::build_exe(&format!("simd-oob{k}"), &src, &[]).unwrap_or_else(|e| panic!("{e}"));
            let o = common::run_exe(&path, &[]);
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
            assert_eq!(o.status.code(), Some(101), "native: {body}");
            assert_eq!(common::trap_message(&String::from_utf8_lossy(&o.stderr)), *want, "native: {body}");
        }
        let _ = k;
    }
}

/// `mut` SIMD vector parameters and >8 float/SIMD parameters are rejected at check time with `E0456`
/// instead of passing `siq check` and failing native builds with `E0481`.
#[test]
fn mut_and_over_eight_simd_params_are_rejected_with_e0456() {
    let cases = [
        ("mut simd param", "fn swap_v(mut a: F32x4, mut b: F32x4) {\n    let t = a\n    a = b\n    b = t\n}\nfn main() {\n    var x = F32x4.splat(1.0)\n    var y = F32x4.splat(2.0)\n    swap_v(mut x, mut y)\n    print(x[0])\n}\n"),
        ("generic mut simd param", "fn swap[T](mut a: T, mut b: T) {\n    let t = a\n    a = b\n    b = t\n}\nfn main() {\n    var x = F32x4.splat(1.0)\n    var y = F32x4.splat(2.0)\n    swap(mut x, mut y)\n    print(x[0])\n}\n"),
        ("mut self of a vector", "trait Twice {\n    fn twice(mut self)\n}\nimpl Twice for F32x4 {\n    fn twice(mut self) {\n        self = self + self\n    }\n}\nfn main() {\n    var x = F32x4.splat(1.0)\n    x.twice()\n    print(x[0])\n}\n"),
        ("9 simd params", "fn nine(a0: F32x4, a1: F32x4, a2: F32x4, a3: F32x4, a4: F32x4, a5: F32x4, a6: F32x4, a7: F32x4, a8: F32x4) -> F32x4 {\n    a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8\n}\nfn main() {\n    let v = F32x4.splat(1.0)\n    print(nine(v, v, v, v, v, v, v, v, v)[0])\n}\n"),
        ("8 floats then 1 simd param", "fn mix(f0: Float, f1: Float, f2: Float, f3: Float, f4: Float, f5: Float, f6: Float, f7: Float, v: F32x4) -> Float {\n    f0 + f1 + f2 + f3 + f4 + f5 + f6 + f7 + v[0].to[Float]()\n}\nfn main() {\n    print(mix(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, F32x4.splat(1.0)))\n}\n"),
    ];
    for (what, src) in cases {
        let got = common::codes(src);
        assert!(got.contains(&"E0456".to_string()), "{what}: E0456 expected, got {got:?}");
    }
    // 8 SIMD vector parameters must still pass `check` and build natively even with `--no-opt`.
    let ok8 = "fn eight(a0: F32x4, a1: F32x4, a2: F32x4, a3: F32x4, a4: F32x4, a5: F32x4, a6: F32x4, a7: F32x4) -> F32x4 {\n    a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7\n}\nfn main() {\n    let v = F32x4.splat(1.0)\n    print(eight(v, v, v, v, v, v, v, v)[0])\n}\n";
    assert_eq!(common::codes(ok8), Vec::<String>::new(), "8 simd params must check clean");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let path = common::build_exe("simd-eight", ok8, &["--no-opt"]).unwrap_or_else(|e| panic!("{e}"));
        let o = common::run_exe(&path, &[]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        assert!(o.status.success());
        assert_eq!(common::text(&o.stdout), "8.0\n");
    }
}

/// The rules on a type that the body of a generic function cannot be judged by: they are judged for each set of types it is
/// called with (`polyrec.check_instances`), so `siq check` refuses what a build could not make.
#[test]
fn a_generic_function_is_judged_with_the_types_it_is_given() {
    let vector = "fn main() {\n    let v = F32x4.splat(1.0)\n    print(f(v))\n}\n";
    let refused = [
        ("a ninth vector parameter", "fn nine[T](a0: T, a1: T, a2: T, a3: T, a4: T, a5: T, a6: T, a7: T, a8: T) -> T { a8 }\nfn f[T](a: T) -> T { nine(a, a, a, a, a, a, a, a, a) }\n"),
        ("a `mut` parameter", "fn swap[T](mut a: T, mut b: T) {\n    let t = a\n    a = b\n    b = t\n}\nfn f[T](p: T) -> T {\n    var a = p\n    var b = p\n    swap(mut a, mut b)\n    b\n}\n"),
        ("a list", "fn f[T](x: T) -> Int {\n    let xs = [x]\n    xs.len()\n}\n"),
        ("a tuple, two calls down", "fn g[U](x: U) -> Int {\n    let t = (x, 1)\n    t.1\n}\nfn f[T](x: T) -> Int { g(x) }\n"),
        ("an optional", "fn f[T](x: T) -> Int {\n    let o = some(x)\n    1\n}\n"),
        ("a closure that captures it", "fn f[T](x: T) -> Int {\n    let c = || {\n        let y = x\n        1\n    }\n    c()\n}\n"),
        ("a method", "struct B { n: Int }\nimpl B {\n    fn keep[T](self, x: T) -> Int {\n        let xs = [x]\n        xs.len()\n    }\n}\nfn f[T](x: T) -> Int { B { n: 1 }.keep(x) }\n"),
    ];
    for (what, body) in refused {
        let got = common::codes(&format!("{body}{vector}"));
        assert!(got.iter().any(|c| c == "E0456"), "{what}: E0456 expected, got {got:?}");
    }
    let buf = "fn f[T](x: T) -> Int {\n    let b: Buf[T] = Buf.new(3)\n    b.len()\n}\nfn main() { print(f(\"s\")) }\n";
    assert!(common::codes(buf).iter().any(|c| c == "E0470"), "a `Buf` of text");
    let atomic = "fn g[T](x: T) -> Int {\n    let a = Atomic.new(x)\n    1\n}\nfn f[T](x: T) -> Int { g(x) }\nfn main() { print(f(\"s\")) }\n";
    assert!(common::codes(atomic).iter().any(|c| c == "E0464"), "an `Atomic` of text");
    let words = "fn w[T](x: T) -> Int {\n    let b: Buf[T] = Buf.new(3)\n    b.len()\n}\n";
    // (a recursion answers the same wherever it is entered)
    let cycle = format!("{words}fn a[T](x: T, n: Int) -> Int {{\n    if n > 0 {{ b(x, n - 1) }} else {{ w(x) }}\n}}\nfn b[T](x: T, n: Int) -> Int {{ a(x, n) }}\nfn main() {{\n    print(a(1, 1))\n    print(b(\"s\", 1))\n}}\n");
    assert!(common::codes(&cycle).iter().any(|c| c == "E0470"), "a `Buf` of text through a recursion");
    let constant = format!("{words}const N: Int = w(\"s\")\nfn main() {{ print(N) }}\n");
    assert!(common::codes(&constant).iter().any(|c| c == "E0470"), "a `Buf` of text in a constant");
    let grows = "fn rec[const N: Int](b: Bool) -> Int {\n    if b { rec[N + 1](false) } else { N }\n}\nfn main() { print(rec[0](false)) }\n";
    assert!(common::codes(grows).iter().any(|c| c == "E0522"), "an integer parameter that grows for ever");
    let steps = "fn three[const N: Int]() -> Int { N }\nfn two[const N: Int]() -> Int { three[N + 1]() }\nfn main() { print(two[2]()) }\n";
    assert_eq!(common::codes(steps), Vec::<String>::new(), "a finite chain of integer arguments");
    let ok = "fn id[T](x: T) -> T { x }\n\
              fn eight[T](a0: T, a1: T, a2: T, a3: T, a4: T, a5: T, a6: T, a7: T) -> T { a7 }\n\
              fn go[T](a: T, b: T) -> T { eight(a, b, a, b, a, b, a, id(b)) }\n\
              fn words[T](x: T) -> Int {\n    let b: Buf[T] = Buf.new(3)\n    b.len()\n}\n\
              fn main() {\n    print(go(F32x4.splat(3.0), id(F32x4.splat(7.0))))\n    print(\"{words(1.0)} {words(2)}\")\n}\n";
    assert_eq!(common::codes(ok), Vec::<String>::new(), "vectors through generic parameters and results must check clean");
    assert_eq!(common::interp(ok).unwrap(), "[7.0, 7.0, 7.0, 7.0]\n3 3\n");
}

/// An instance that no call by name shows (a bound of a trait, `dyn`, `Eq` inside `contains`, a trait default method) is judged
/// as any other: the lowering makes it, so the lowering judges it, in `siq check` and in a build.
#[test]
fn an_instance_reached_through_a_trait_is_judged() {
    let head = "trait Make {\n    fn go(self) -> Int\n}\nstruct W[T] {\n    x: T\n}\n\
                impl[T] Make for W[T] {\n    fn go(self) -> Int {\n        var b: Buf[T] = Buf.new(2)\n        b.put(0, self.x)\n        b.len()\n    }\n}\n\
                fn run[M: Make](m: M) -> Int { m.go() }\n";
    let atomic = "trait Make {\n    fn go(self) -> Int\n}\nstruct W[T] {\n    x: T\n}\n\
                  impl[T] Make for W[T] {\n    fn go(self) -> Int {\n        let a = Atomic.new(self.x)\n        let _b = a.load()\n        1\n    }\n}\n\
                  fn run[M: Make](m: M) -> Int { m.go() }\n";
    let eq = "struct V[T] {\n    x: T\n}\nimpl[T] Eq for V[T] {\n    fn eq(self, o: V[T]) -> Bool {\n        var b: Buf[T] = Buf.new(2)\n        b.put(0, o.x)\n        true\n    }\n}\n\
              fn main() { print([V { x: \"a\" }].contains(V { x: \"b\" })) }\n";
    let vector = "trait Keep {\n    fn keep(self) -> Int {\n        let xs = [self]\n        xs.len()\n    }\n}\nimpl Keep for F32x4 {}\nfn main() { print(F32x4.splat(1.0).keep()) }\n";
    let cases = [
        ("a bound", format!("{head}fn main() {{ print(run(W {{ x: \"abc\" }})) }}\n"), "E0470"),
        ("dyn", format!("{head}fn main() {{\n    let d = W {{ x: \"abc\" }}.to[dyn Make]()\n    print(d.go())\n}}\n"), "E0470"),
        ("Eq through contains", eq.to_string(), "E0470"),
        ("an Atomic through a bound", format!("{atomic}fn main() {{ print(run(W {{ x: \"abc\" }})) }}\n"), "E0464"),
        ("an Atomic through dyn", format!("{atomic}fn main() {{\n    let d = W {{ x: \"abc\" }}.to[dyn Make]()\n    print(d.go())\n}}\n"), "E0464"),
        ("a trait default method on a vector", vector.to_string(), "E0456"),
    ];
    for (what, src, code) in cases {
        let got = common::codes(&src);
        assert!(got.iter().any(|c| c == code), "{what}: {code} expected, got {got:?}");
    }
    // A build refuses it too: it read freed memory when only the check of named calls judged `Atomic`.
    for (what, main) in [
        ("atomic-bound", "fn main() { print(run(W { x: \"abc\" })) }\n"),
        ("atomic-dyn", "fn main() {\n    let d = W { x: \"abc\" }.to[dyn Make]()\n    print(d.go())\n}\n"),
    ] {
        let built = common::build_exe(what, &format!("{atomic}{main}"), &[]);
        assert!(built.as_ref().is_err_and(|e| e.contains("E0464")), "{what}: {built:?}");
    }
    let ok = format!("{head}fn main() {{ print(run(W {{ x: 1.5 }})) }}\n");
    assert_eq!(common::codes(&ok), Vec::<String>::new(), "a `Buf` of numbers through a bound");
}
