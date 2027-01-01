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
    assert!(codes.is_empty(), "6.1n: a `let` a closure changes is a `var` with no report: {codes:?}");
    assert_eq!(common::interp(src).unwrap(), "5
");
    // A parameter has no `let` to change: the patch is a copy, or `mut` before its name.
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
        if ["E0103", "W0030", "E0440"].contains(&code) {
            let n = row.get("programs").and_then(|c| c.as_i64()).unwrap();
            let ok = row.get("compiles_after_fix").and_then(|c| c.as_i64()).unwrap();
            assert_eq!(n, ok, "{code}: {ok} of {n} programs compile after one `siq fix`");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dropped `)` goes back where the line ends when that is the only place after which the program compiles (6.2d1): a safe
/// patch. The parser alone gave up at the next line and the old patch put the `)` at the end of the file.
#[test]
fn a_dropped_paren_goes_back_where_the_program_compiles() {
    let src = "let xs=[1,2,3]\nprint(xs.map(|x|x+1).sum()\nprint(xs.len())\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("print(xs.map(|x|x+1).sum())"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "9\n3\n");
    // In the middle of the line: `get(1.unwrap_or(0))` is `get(1).unwrap_or(0)` (the end of the line would parse, and not compile).
    let mid = "let xs=[10,20]\nprint(xs.get(1.unwrap_or(0))\n";
    let (text, said) = fixed(mid, false);
    assert_eq!(common::interp(&text).unwrap(), "20\n", "{text}\n{said}");
}

/// A dropped `}` goes where the indentation ends the block, or on the blank line that stands where it was (6.2d1): safe patches.
#[test]
fn a_dropped_brace_goes_where_the_layout_ends_the_block() {
    let indented = "fn pick(a: Int, b: Int) -> Int {\n    var r = b\n    if a > b {\n        r = a\n    r + 1\n}\nprint(pick(3, 1))\n";
    let (text, said) = fixed(indented, false);
    assert_eq!(common::interp(&text).unwrap(), "4\n", "{text}\n{said}");
    let blank = "fn sign(n:Int)->Int{\nif n>0{\n1\n}else{\nif n<0{\n-1\n\n}else{\n0\n}\n}\n}\nprint(sign(-3))\nprint(sign(3))\nprint(sign(0))\n";
    let (text, said) = fixed(blank, false);
    assert_eq!(common::interp(&text).unwrap(), "-1\n1\n0\n", "{text}\n{said}");
}

/// A `}` that closes nothing is deleted when the program then parses (the other way to read it is a dropped `{`).
#[test]
fn a_stray_close_brace_is_deleted() {
    let src = "print(1)\n}\nprint(2)\n";
    let (text, said) = fixed(src, false);
    assert_eq!(common::interp(&text).unwrap(), "1\n2\n", "{text}\n{said}");
}

/// A dropped `{` goes at the end of the line the parser expected it on.
#[test]
fn a_dropped_open_brace_goes_at_the_end_of_the_line() {
    let src = "let n=3\nif n>2\nprint(\"big\")\n}\nprint(\"done\")\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("if n>2{"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "big\ndone\n");
}

/// An unknown name is read as `print` or as the function that takes this many arguments, as guesses (6.2d2).
#[test]
fn unknown_names_use_the_prelude_and_the_arity() {
    let src = "fn perimeter(w:Int,h:Int)->Int{\n2*(w+h)\n}\nprnt(perim(2,3))\n";
    let (text, _) = fixed(src, false);
    assert!(text.contains("prnt(perim("), "a safe fix changed a guess:\n{text}");
    let (text, said) = fixed(src, true);
    assert!(text.contains("print(perimeter(2,3))"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "10\n");
}

/// A float where an integer is wanted, an integer where a float is wanted and a number where a text is wanted get the conversion
/// the note names (6.2d3): `fix --all` only, except a float literal that holds a whole number, which is the integer.
#[test]
fn numbers_and_texts_are_converted_by_guess() {
    let src = "fn count(n:Int)->Int{\nn+1\n}\nfn half(x:Float)->Float{\nx/2.0\n}\nfn label(s:Str)->Str{\ns\n}\nfn run(r:Float,n:Int,s:Str){\nprint(count(3.0))\nprint(count(r*2.0))\nprint(half(n+1))\nprint(label(n))\nprint(count(s))\n}\nrun(2.5,4,\"12\")\n";
    let (text, _) = fixed(src, false);
    assert!(text.contains("count(3)") && text.contains("count(r*2.0)"), "{text}");
    let (text, said) = fixed(src, true);
    assert!(text.contains("count((r*2.0).to[Int]())") && text.contains("half((n+1).to[Float]())"), "{text}\n{said}");
    assert!(text.contains("label(\"{n}\")") && text.contains("count(s.int())"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "4\n6\n2.5\n4\n13\n");
}

/// `x.to_string()` is `"{x}"` (6.2d4): safe for a number, a flag, a character and a text; the call is replaced, not the expression.
#[test]
fn to_string_is_interpolation() {
    let src = "let n=42\nlet xs=[1,2]\nprint(n.to_string()+\"!\")\nprint(xs.len().to_string())\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("\"{n}\"+\"!\"") && text.contains("\"{xs.len()}\""), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "42!\n2\n");
}

/// A method whose return type differs from the trait's gets the trait's, and a char literal with several characters is a text.
#[test]
fn trait_return_types_and_char_literals() {
    let src = "trait Shape{\nfn area(self)->Int\n}\nstruct Sq{\nside:Int\n}\nimpl Shape for Sq{\nfn area(self)->Str{\nself.side*self.side\n}\n}\nprint(Sq{side:3}.area())\n";
    let (text, _) = fixed(src, false);
    assert!(text.contains("->Str"), "a safe fix changed a guess:\n{text}");
    let (text, said) = fixed(src, true);
    assert_eq!(common::interp(&text).unwrap(), "9\n", "{text}\n{said}");
    let chars = "let s='ab'\nprint(s)\n";
    let (text, said) = fixed(chars, false);
    assert!(text.contains("\"ab\""), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "ab\n");
}

/// A parameter that the body changes becomes `mut`, and the calls that pass it say so (and the other way round: a `mut` argument for a
/// parameter that is not `mut` is `mut` in the parameter when the body changes it).
#[test]
fn mut_parameters_and_call_sites() {
    let src = "fn bump(n:Int){\nn+=1\nprint(n)\n}\nvar x=1\nbump(x)\nprint(x)\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("fn bump(mut n:Int)") && text.contains("bump(mut x)"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "2\n2\n");
    let dropped = "fn bump(n:Int){\nn+=1\nprint(n)\n}\nvar x=1\nbump(mut x)\nprint(x)\n";
    let (text, said) = fixed(dropped, false);
    assert!(text.contains("fn bump(mut n:Int)") && text.contains("bump(mut x)"), "{text}\n{said}");
}

/// A parameter that the body changes and that a call gives a literal cannot be `mut` (the call would be E0405): the safe patch is a local
/// copy, and the program is right after it. A function that is called with a variable too, or used as a value, gets the same patch as a guess,
/// because the caller's variable may have been meant.
#[test]
fn a_changed_parameter_with_a_literal_argument_becomes_a_copy() {
    let src = "fn bump(n:Int)->Int{\nn+=1\nn\n}\nprint(bump(1))\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("var n=n") && !text.contains("mut n"), "{text}\n{said}");
    assert!(common::codes(&text).is_empty(), "{text}\n{:?}", common::codes(&text));
    assert_eq!(common::interp(&text).unwrap(), "2\n");
    for src in ["fn bump(n:Int)->Int{\nn+=1\nn\n}\nvar x=1\nprint(bump(x)+bump(1))\n", "fn bump(n:Int)->Int{\nn+=1\nn\n}\nprint([1,2].map(bump).len())\n"] {
        let (text, said) = fixed(src, false);
        assert_eq!(text, src, "a guess was applied by the safe fix\n{said}");
        let (text, said) = fixed(src, true);
        assert!(text.contains("var n=n"), "{text}\n{said}");
        assert!(common::codes(&text).iter().all(|c| !c.starts_with('E')), "{text}\n{:?}", common::codes(&text));
    }
}

/// C35: an enum variant written where a type goes (`Shape.Circle`, `json.Value.Null`) is E0202 with the guessed fix to the
/// enum: only `fix --all` applies it.
#[test]
fn a_variant_in_a_type_position_becomes_its_enum() {
    let src = "use std.json\n\nenum Shape {\n    Circle(Float)\n}\n\nfn area(s: Shape.Circle) -> Int {\n    0\n}\n\nfn null(v: json.Value.Null) -> Int {\n    0\n}\n\nfn main() {}\n";
    let (text, _) = fixed(src, false);
    assert_eq!(text, src, "a guess was applied by the safe fix");
    let (text, said) = fixed(src, true);
    assert!(text.contains("fn area(s:Shape)") && text.contains("fn null(v:json.Value)"), "{text}\n{said}");
    let codes = common::codes(&text);
    assert!(codes.iter().all(|c| !c.starts_with("E")), "{codes:?}");
}

/// A declared return type that the body contradicts (6.2d7): when every return site finds the same other type and the program with that
/// declaration has fewer errors, `fix --all` (never `fix`) writes the type the body returns; a body that disagrees with its callers
/// gets no such patch.
#[test]
fn a_declared_return_type_that_the_body_contradicts() {
    let src = "fn shout(w:Str)->Int{\nif w.is_empty(){\nreturn w\n}\nw.upper()+\"!\"\n}\nprint(shout(\"hi\"))\n";
    let (text, _) = fixed(src, false);
    assert!(text.contains("->Int"), "a safe fix changed a guess:\n{text}");
    let (text, said) = fixed(src, true);
    assert!(text.contains("fn shout(w:Str)->Str{") && !text.contains(".int()"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "HI!\n");
    let callers = "fn size(w:Str)->Int{\nw.upper()\n}\nprint(size(\"ab\")+1)\n";
    let d = common::check_json(callers);
    assert!(d.iter().all(|d| !format!("{d:?}").contains("the body returns")), "{d:?}");
}

/// `True`, `False` and `None` are `true`, `false` and `none`, and `=` where an `if` condition ends is `==`, a guess.
#[test]
fn literals_of_other_languages_and_assignment_in_a_condition() {
    let src = "var ok=True\nif ok{\nprint(\"yes\")\n}\n";
    let (text, said) = fixed(src, false);
    assert!(text.contains("var ok=true"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "yes\n");
    let cond = "let n=3\nif n=3{\nprint(\"three\")\n}\n";
    let (text, _) = fixed(cond, false);
    assert!(text.contains("if n=3{"), "a safe fix changed a guess:\n{text}");
    let (text, said) = fixed(cond, true);
    assert!(text.contains("if n==3{"), "{text}\n{said}");
    assert_eq!(common::interp(&text).unwrap(), "three\n");
}
