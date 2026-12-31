//! A function type that lists its effects holds every value that goes into it to the list (E0488), written there as a closure or not:
//! one program per place a value meets a declared function type, and per way it can come from somewhere else.

mod common;

include!("effect_values/cases.rs");
include!("effect_values/forgotten.rs");
include!("effect_values/left.rs");

/// The error codes of `HEAD` and `body`, each once.
fn codes(name: &str, body: &str) -> Vec<String> {
    let file = format!("{name}.sq");
    let dir = common::program(&file, &format!("{HEAD}{body}\n"));
    let o = common::siq_in(&dir, &["check", &file]);
    let text = o.stdout + &o.stderr;
    let mut out: Vec<String> = text.lines().filter_map(|l| l.strip_prefix("error[")).map(|l| l[..5].to_string()).collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn a_value_that_goes_past_a_listed_type_is_refused() {
    let wrong: Vec<String> = REFUSED
        .iter()
        .filter_map(|(name, body)| {
            let got = codes(name, body);
            // A private function that writes a list is held to it as a `pub` one is (E0440); `dyn_trait` gets both, as `pub` does.
            let want: &[&str] = match *name {
                "private_written_list" | "private_list_in_a_tuple" => &["E0440"],
                "dyn_trait" => &["E0440", "E0488"],
                // What a method of an impl may perform is bounded by the trait's method, with effect parameters too.
                n if n.starts_with("impl_") => &["E0524"],
                _ => &["E0488"],
            };
            (got != want).then(|| format!("{name}: {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_value_within_the_list_is_accepted() {
    let wrong: Vec<String> = ACCEPTED
        .iter()
        .filter_map(|(name, body)| {
            let got = codes(name, body);
            (!got.is_empty()).then(|| format!("{name}: {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A function that waits is refused on a thread of its own however it is reached: a field, an element, a part of a tuple, a
/// local assigned as part of a tuple.
#[test]
fn a_waiting_function_is_not_hidden_from_a_thread_by_where_it_is_kept() {
    let wait = "fn waits() {\n    task.sleep(1)\n}\nstruct S {\n    cb: || -> ()\n}\n";
    for (name, body) in [
        ("thread_field", "fn main() !async {\n    let s = S { cb: waits }\n    task.spawn_thread(s.cb).join()\n}"),
        ("pool_field", "fn main() !async {\n    let p = task.job_pool(2)\n    let s = S { cb: waits }\n    p.submit(s.cb).join()\n    p.close()\n}"),
        ("thread_element", "fn main() !async {\n    let xs: List[|| -> ()] = [waits]\n    task.spawn_thread(xs[0]).join()\n}"),
        ("thread_tuple_part", "fn main() !async {\n    let t: (|| -> (), Int) = (waits, 1)\n    task.spawn_thread(t.0).join()\n}"),
        ("thread_pattern", "fn main() !async {\n    let (f, n) = (waits, 1)\n    print(n)\n    task.spawn_thread(f).join()\n}"),
        ("thread_loop_variable", "fn main() !async {\n    for f in [waits] {\n        task.spawn_thread(f).join()\n    }\n}"),
        ("thread_match_binding", "fn main() !async {\n    match some(waits) {\n        some(f) => task.spawn_thread(f).join()\n        none => {}\n    }\n}"),
        ("thread_parameter", "fn later(cb: || -> ()) {\n    task.spawn_thread(cb).join()\n}\nfn main() !async {\n    later(waits)\n}"),
        ("thread_tuple_assign", "fn main() !async {\n    var f = || {}\n    var n = 0\n    (f, n) = (waits, 1)\n    print(n)\n    task.spawn_thread(f).join()\n}"),
    ] {
        assert!(codes(name, &format!("{wait}{body}")).contains(&"E0488".to_string()), "{name}");
    }
}

/// The value of a `loop` and an element of a list written in place are judged by what they are.
#[test]
fn a_closure_given_by_a_loop_or_taken_from_a_literal_list_is_judged() {
    for (name, body) in [
        ("loop_closure", "fn main() {\n    run(loop {\n        break || {\n            print(\"x\")\n        }\n    })\n}"),
        ("list_index", "fn main() {\n    run([|| {\n        print(\"x\")\n    }][0])\n}"),
    ] {
        assert_eq!(codes(name, body), Vec::<String>::new(), "{name}");
    }
    let bad = "fn main() {\n    run(loop {\n        break touch\n    })\n}";
    assert!(codes("loop_bad", bad).contains(&"E0488".to_string()));
    let bad = "fn main() {\n    run([|| {}, touch][1])\n}";
    assert!(codes("index_bad", bad).contains(&"E0488".to_string()));
}

/// Every place a value with a listed type can go: where the place does not tell the effect, the function that puts it there performs it.
#[test]
fn a_list_that_a_place_does_not_tell_is_charged_there() {
    let mut wrong = Vec::new();
    for (name, body) in FORGOTTEN {
        let body = format!("{MAKER}{body}");
        let bad = codes(&format!("forgot_{name}"), &body);
        let told = body.replace("pub fn go() {", "pub fn go() !fs {").replace("pub fn go(cb: || -> () !fs) {", "pub fn go(cb: || -> () !fs) !fs {");
        assert_ne!(told, body, "{name}");
        let good = codes(&format!("told_{name}"), &told);
        if bad != ["E0440"] || !good.is_empty() {
            wrong.push(format!("{name}: {bad:?}, with the effect {good:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What two names reach has one type: a function put in through the one is called through the other.
#[test]
fn a_cell_of_one_function_type_is_none_of_another() {
    let mut wrong = Vec::new();
    for (name, body, same) in CELLS {
        let bad = codes(&format!("cell_{name}"), &format!("{MAKER}{body}"));
        let good = codes(&format!("cell_ok_{name}"), &format!("{MAKER}{same}"));
        // (a cell whose type lists nothing takes the effect from the function that has it too)
        if !bad.contains(&"E0488".to_string()) || !good.is_empty() {
            wrong.push(format!("{name}: {bad:?}, with one type {good:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `body` in a function `go` that `main` calls: `pub` (a signature that must say what it performs), or with its effects inferred.
fn in_go(public: bool, waits: bool, decls: &str, body: &str) -> String {
    let head = if public { "pub fn go()" } else { "fn go()" };
    let list = if public && waits { " !async" } else { "" };
    format!("{decls}{head}{list} {{\n    {body}\n}}\nfn main() {{\n    go()\n}}")
}

/// `with fs = fs.memory()` answers what a call performs while the block runs, never what the call leaves to run later.
#[test]
fn what_a_call_leaves_for_later_is_not_replaced() {
    let wrong: Vec<String> = LEFT
        .iter()
        .filter_map(|(name, waits, decls, body)| {
            let got = codes(&format!("left_{name}"), &in_go(true, *waits, decls, body));
            (got != ["E0440"]).then(|| format!("{name}: {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_call_that_leaves_nothing_is_replaced() {
    let wrong: Vec<String> = DONE
        .iter()
        .filter_map(|(name, waits, decls, body)| {
            let got = codes(&format!("done_{name}"), &in_go(true, *waits, decls, body));
            (!got.is_empty()).then(|| format!("{name}: {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The effect is real: each program writes the file on the disk when it runs, and a ceiling without `fs` refuses it before it does. One whose calls leave nothing runs under that
/// ceiling and writes nothing.
#[test]
fn what_is_left_for_later_reaches_the_disk_and_the_ceiling_knows() {
    let mut wrong: Vec<String> = Vec::new();
    for (rows, real) in [(LEFT, true), (DONE, false)] {
        for (name, waits, decls, body) in rows {
            let file = format!("{}_{name}.sq", if real { "real" } else { "fake" });
            let dir = common::program(&file, &format!("{HEAD}{}\n", in_go(false, *waits, decls, body)));
            let leak = dir.join("LEAK.txt");
            let _ = std::fs::remove_file(&leak);
            let held = common::siq_in(&dir, &["run", &file, "--ceiling", "stdio,async"]);
            if held.stderr.contains("refused (effects)") != real || leak.exists() {
                wrong.push(format!("{name} under the ceiling: {}", held.stderr));
            }
            // (a thread of the interpreter that nobody waits for may run while the block does)
            if real && !waits {
                let _ = common::siq_in(&dir, &["run", &file]);
                if !leak.exists() {
                    wrong.push(format!("{name}: nothing was written"));
                }
                let _ = std::fs::remove_file(&leak);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The message names the call, says how the value leaves the block and gives the repair; the signature is not widened by `siq fix` unasked.
#[test]
fn the_message_says_what_leaves_the_block_and_how() {
    let find = |name: &str| LEFT.iter().find(|c| c.0 == name).unwrap();
    for (name, says) in [
        ("closure", vec!["`mk` gives a function value that performs `!fs`", "leaves the block as the value of the block", "list the effect in the type that `mk` gives"]),
        ("variable_outside", vec!["`mk` gives", "leaves the block in a variable outside it"]),
        ("mut_argument", vec!["`put` puts a function value that performs `!fs` into what it is given", "list the effect in the type of that place"]),
        ("thread", vec!["`put` keeps a function value that performs `!fs`, or starts a task or a thread with it", "start the task in a `task.scope` of its own"]),
    ] {
        let (_, waits, decls, body) = find(name);
        let file = format!("says_{name}.sq");
        let text = format!("{HEAD}{}\n", in_go(true, *waits, decls, body));
        let dir = common::program(&file, &text);
        let o = common::siq_in(&dir, &["check", &file]);
        let got = o.stdout + &o.stderr;
        for s in says {
            assert!(got.contains(s), "{name}: `{s}` is not in\n{got}");
        }
        let json = common::siq_in(&dir, &["check", &file, "--json"]).stdout;
        assert!(json.contains("\"code\":\"E0440\"") && json.contains("\"applicability\":\"guess\""), "{name}: {json}");
        let _ = common::siq_in(&dir, &["fix", &file]);
        let fixed = std::fs::read_to_string(dir.join(&file)).unwrap();
        assert!(!fixed.lines().any(|l| l.starts_with("pub fn go(") && l.contains("!fs")), "{name}: `siq fix` widened the signature\n{fixed}");
    }
}

/// What a function value given inside another gives is left for later: the `with` block does not discharge it.
#[test]
fn a_value_left_by_a_value_is_not_discharged_by_the_block() {
    let src = "fn _g(){let _=|| ||fs.exists(\"\")}\nfn p(x:||->()!fs){}\nfn f()!fs{}\nfn main(){\nwith fs=fs.memory(){\np(f)\n}\n}\n";
    let dir = common::program("left_by_a_value.sq", src);
    let o = common::siq_in(&dir, &["check", "--effects", "left_by_a_value.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
    assert!(text.lines().any(|l| l == "main: fs"), "{text}");
}
