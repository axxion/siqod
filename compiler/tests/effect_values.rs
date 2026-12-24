//! A function type that lists its effects holds every value that goes into it to the list (E0488), written there as a closure or not:
//! one program per place a value meets a declared function type, and per way it can come from somewhere else.

mod common;

include!("effect_values/cases.rs");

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
