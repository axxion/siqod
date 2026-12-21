//! `std.tensor` (8.8) and `std.des` (8.9): the `test` blocks of `tests/lib/tensor_*.sq` and `tests/lib/des_*.sq` run under `siq test`, on the
//! interpreter and as native code, and nothing else in the suite runs them. The two M/M/c files of `des_queueing.sq` simulate 300,000
//! customers, so they run natively only (the interpreter takes minutes); every other file runs both ways. A test that did not run natively
//! (the `prop` tests of `tensor_prop.sq` stay on the interpreter) is named by the count the compiler prints, so a file cannot silently
//! drop out of native code. The last test is the link rule: a module is linked by `use std.tensor` or `use std.des` only, a local called
//! `tensor` or `des` links nothing.

mod common;

/// (file, tests in it, of which natively).
const FILES: &[(&str, usize, usize)] = &[
    ("tensor_basic.sq", 6, 6),
    ("tensor_ops.sq", 4, 4),
    ("tensor_matmul_einsum.sq", 4, 4),
    ("tensor_prop.sq", 5, 0),
    ("tensor_limits.sq", 3, 3),
    ("des_core.sq", 8, 8),
    ("des_models.sq", 4, 4),
    ("des_limits.sq", 3, 3),
    ("des_queueing.sq", 2, 2),
];

fn lib(name: &str) -> String {
    common::root().join("compiler/tests/lib").join(name).to_string_lossy().to_string()
}

fn tail(o: &common::Out) -> String {
    let all = format!("{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = all.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

#[test]
fn the_tests_of_std_tensor_and_std_des_pass_on_the_interpreter() {
    let dir = common::scratch("tensor-des-interp");
    let mut files: Vec<String> = Vec::new();
    let mut want = 0;
    for (f, n, _) in FILES {
        if *f != "des_queueing.sq" {
            files.push(lib(f));
            want += n;
        }
    }
    let mut args: Vec<&str> = vec!["test"];
    args.extend(files.iter().map(|s| s.as_str()));
    let o = common::siq_in(&dir, &args);
    assert_eq!(o.status, 0, "{}", tail(&o));
    assert!(o.stdout.contains(&format!("{want} passed, 0 failed")), "{}", tail(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_tests_of_std_tensor_and_std_des_pass_as_native_code() {
    let dir = common::scratch("tensor-des-native");
    for (f, n, native) in FILES {
        let o = common::siq_in(&dir, &["test", "--native", &lib(f)]);
        assert_eq!(o.status, 0, "{f}: {}", tail(&o));
        assert!(o.stdout.contains(&format!("{n} passed, 0 failed")), "{f}: {}", tail(&o));
        let line = format!("native: {native} of {n} tests ran natively");
        assert!(format!("{}{}", o.stdout, o.stderr).contains(&line), "{f}: expected `{line}`: {}", tail(&o));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program with a local called `tensor` or `des` (common words) runs without either module; with the imports the modules are linked.
#[test]
fn a_local_called_tensor_or_des_links_no_module_and_the_import_does() {
    let dir = common::scratch("tensor-des-link");
    let src = "struct Box{n:Int}\nfn main(){\nlet tensor=Box{n:3}\nlet des=Box{n:4}\nprint(tensor.n+des.n)\n}\n";
    std::fs::write(dir.join("local.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["run", "local.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "7\n"), "{}", tail(&o));
    let with = "use std.tensor\nuse std.des\nfn main(){\nlet t=tensor.from_list([1,2,3,4],[2,2]).unwrap()\nlet s=des.new(7)\nprint(\"{t.numel()} {s.now()}\")\n}\n";
    std::fs::write(dir.join("with.sq"), with).unwrap();
    let o = common::siq_in(&dir, &["run", "with.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "4 0\n"), "{}", tail(&o));
    let _ = std::fs::remove_dir_all(&dir);
}
