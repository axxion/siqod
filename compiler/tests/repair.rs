//! The repair loop (6.2d): what `siq fix` does alone for the mistakes models make, and the script
//! (`bench/gen/repair_loop.py`) that measures it over mutants of the verified programs.
mod common;

use std::process::Command;

/// `siq fix` (or `fix --all`) on a program: the program after it, and what the command said.
fn fixed(src: &str, all: bool) -> (String, String) {
    let dir = common::program("t.sq", src);
    let o = if all { common::siq_in(&dir, &["fix", "--all", "t.sq"]) } else { common::siq_in(&dir, &["fix", "t.sq"]) };
    let text = std::fs::read_to_string(dir.join("t.sq")).unwrap().replace("\r\n", "\n");
    let _ = std::fs::remove_dir_all(&dir);
    (text, o.stderr)
}

/// A `let` that a closure written in the function changes (the function itself changing a `let` makes it a `var`,
/// 6.1l) gets the `var` it needs: a safe patch, since the program says it wants to change the value.
#[test]
fn an_immutable_binding_that_is_changed_becomes_a_var() {
    let plain = "fn f(xs:List[Int])->Int{\nlet total=0\nlet seen=[]\nfor x in xs{\ntotal+=x\nseen.push(x)\n}\ntotal+seen.len()\n}\nprint(f([1,2]))\n";
    assert!(common::codes(plain).is_empty(), "{:?}", common::codes(plain));
    assert_eq!(common::interp(plain).unwrap(), "5\n");
    let src = "fn f(xs:List[Int])->Int{\nlet total=0\nlet seen=[]\nxs.for_each(|x|{\ntotal+=x\nseen.push(x)\n})\ntotal+seen.len()\n}\nprint(f([1,2]))\n";
    let codes = common::codes(src);
    assert!(codes.contains(&"E0408".to_string()) && codes.contains(&"E0426".to_string()), "{codes:?}");
    let (text, said) = fixed(src, false);
    assert!(text.contains("var total=0") && text.contains("var seen=[]"), "{text}
{said}");
    assert!(said.contains("0 errors left"), "{said}");
    assert_eq!(common::interp(&text).unwrap(), "5\n");
    // A parameter has no `let` to change: the patch is `mut` before its name.
    let param = "fn bump(n:Int)->Int{\nn+=1\nn\n}\nprint(bump(1))\n";
    let d = common::check_json(param);
    assert!(d.iter().any(|d| d.get("code").and_then(|c| c.as_str()) == Some("E0408") && d.get("fix").and_then(|f| f.as_array()).is_some_and(|f| !f.is_empty())), "{d:?}");
}

/// `elif` is `else if`, safely.
#[test]
fn elif_is_else_if() {
    let src = "fn f(n:Int)->Int{\nif n>3{\n1\n}elif n>2{\n2\n}else{\n3\n}\n}\nprint(f(3))\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("}else if n>2{"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "2\n");
}

/// A method name from another language (`length`, `append`, `startswith`) is fixed to Siqod's, but only as a guess:
/// `fix` leaves it, `fix --all` applies it.
#[test]
fn borrowed_method_names_are_guesses() {
    let src = "let xs=[1,2,3]\nvar ys=xs\nys.append(4)\nprint(\"{ys.length()} {\"abc\".startswith(\"a\")}\")\n";
    let (text, _) = fixed(src, false);
    assert!(text.contains("append") && text.contains("length"), "a safe fix changed a guess:\n{text}");
    let (text, said) = fixed(src, true);
    assert!(text.contains("ys.push(4)") && text.contains("ys.len()") && text.contains("starts_with"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "4 true\n");
}

/// The script runs, is deterministic for a seed, and reports the fixes above as working.
#[test]
fn the_repair_loop_script_measures_deterministically() {
    let python = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("no python: the repair loop script is not run");
        return;
    };
    let script = common::root().join("bench/gen/repair_loop.py");
    let dir = common::scratch("repair");
    let run = |name: &str| -> common::json::Value {
        let out = dir.join(name);
        let mut cmd = Command::new(python);
        cmd.arg(&script).arg("--siq").arg(common::siq()).args(["--seed", "7", "--limit", "24", "--json"]).arg(&out);
        cmd.env("PYTHONIOENCODING", "utf-8");
        let o = common::output_within(&mut cmd).unwrap();
        assert!(o.status.success(), "{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        common::json::parse(&std::fs::read_to_string(out).unwrap()).unwrap()
    };
    let a = run("a.json");
    let b = run("b.json");
    assert_eq!(a.to_json(), b.to_json(), "the same seed must give the same report");
    let failing = a.get("failing").and_then(|f| f.as_i64()).unwrap();
    assert!(failing >= 10, "only {failing} failing programs");
    // Every code whose fix is exact must be repaired by one `siq fix`.
    for row in a.get("codes").and_then(|c| c.as_array()).unwrap() {
        let code = row.get("code").and_then(|c| c.as_str()).unwrap();
        if ["E0103", "E0106", "E0440"].contains(&code) {
            let n = row.get("programs").and_then(|c| c.as_i64()).unwrap();
            let ok = row.get("compiles_after_fix").and_then(|c| c.as_i64()).unwrap();
            assert_eq!(n, ok, "{code}: {ok} of {n} programs compile after one `siq fix`");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
