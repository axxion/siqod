//! What the declaration of a C function may say. `Opt[Ptr[T]]` is a pointer that may be null: a result of null is `none`, and `none` as an argument is null
//! (`maybe_ptr/maybe_ptr.sq`: `getenv`, `strchr`, `strtod`, a renamed symbol with a contract, a foreign function as a value). It was accepted by `check`
//! and read the pointer as an object, so the program crashed. Every other type C has no form for (`Str`, `List`, `Opt[Int]`, a tuple, a plain struct) is E0476.

mod common;

/// The lines are the same with and without the optimizer, and no object is leaked.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_null_pointer_is_none_both_ways() {
    let src = include_str!("maybe_ptr/maybe_ptr.sq").replace("\r\n", "\n");
    let want = include_str!("maybe_ptr/maybe_ptr.out").replace("\r\n", "\n");
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("maybe-ptr", &src, &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!((out.status.code(), common::text(&out.stderr).as_str()), (Some(0), ""), "{flags:?}");
        assert_eq!(common::text(&out.stdout).replace("\r\n", "\n"), want, "{flags:?}");
    }
}

/// A function reached by its address (`@fnptr`) takes and gives them the same way.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_function_pointer_takes_and_gives_them() {
    let src = r#"extern"c"{
@fnptr
fn call(f:Ptr[U8],x:Opt[Ptr[U8]])->Opt[Ptr[U8]]
}
@export(c)
fn same(p:Ptr[U8])->Ptr[U8]{
p
}
fn main(){
unsafe{
let f:Ptr[U8]=Ptr.from_addr(Ptr.of(same).addr())
let s="here".to_c()
print(call(f,none).is_none())
match call(f,some(s)){
some(p)=>print(Str.from_c(p))
none=>print("none")
}
s.free()
}
}
"#;
    let exe = common::build_exe("maybe-fnptr", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((out.status.code(), common::text(&out.stdout).replace("\r\n", "\n").as_str()), (Some(0), "true\nhere\n"), "{}", common::text(&out.stderr));
}

/// Where C keeps or enters by itself the type is `Ptr[T]` alone, and `check` says so.
#[test]
fn a_callback_a_field_and_a_variadic_argument_take_a_pointer() {
    let main = "fn main(){\nprint(1)\n}\n";
    for (decl, code) in [
        ("@export(c)\nfn cb(x:Opt[Ptr[U8]])->Int{\n1\n}\n", "E0476"),
        ("@export(c)\nfn cb(x:Int)->Opt[Ptr[U8]]{\nnone\n}\n", "E0476"),
        ("@layout(c)\nstruct L{\np:Opt[Ptr[U8]]\n}\n", "E0307"),
        ("extern\"c\"{\nfn printf(f:Ptr[U8],...)->I32\n}\nfn go(p:Opt[Ptr[U8]])!ffi!unsafe{\nunsafe{\nlet _n=printf(\"%p\".to_c(),p)\n}\n}\n", "E0438"),
    ] {
        let codes = common::codes(&format!("{decl}{main}"));
        assert!(codes.iter().any(|c| c == code), "{decl}: {codes:?}");
    }
}
