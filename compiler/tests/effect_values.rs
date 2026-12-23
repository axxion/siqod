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
