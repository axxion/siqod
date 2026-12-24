//! The second authority checker (`selfhost/src/core_*.sq`, off unless `siq check --core-enforce` or `--core-cap` asks for it) decides
//! what `effects.sq` decides: the same verdict and the same errors at the same places, on the programs of `effect_values.rs` and on
//! every fixture of `tests/diag`. A rule changed on one side only fails here. A file the core is not built for (it does not parse) is
//! a skip, and the skips are pinned too. Warnings are not compared (`--core-enforce` prints errors only).

mod common;

include!("effect_values/cases.rs");

/// The programs where the two differ today, each with why. One that starts to agree, or a new one, fails the test.
const DIFFER: &[&str] = &[
    // The same codes and the same number of findings, at other places: the core names the closure or the argument where
    // `effects.sq` names what is inside or around it.
    "e0464_e0465_e0466_threads.sq",
    "e0485_closure_waits.sq",
    "job_pool_closure.sq",
    "spawn_thread_closure.sq",
];

/// The fixtures the core is not built for.
const SKIPPED: &[&str] = &[
    "attrs_broken.sq",
    "e0001_bidi_code.sq",
    "e0001_char.sq",
    "e0002_linefeed.sq",
    "e0002_string.sq",
    "e0003_escape.sq",
    "e0004_number.sq",
    "e0005_brace_blank_line.sq",
    "e0005_brace_by_indent.sq",
    "e0005_brackets.sq",
    "e0005_comma_line.sq",
    "e0005_missing_last_brace.sq",
    "e0005_one_missing_depth1.sq",
    "e0005_one_missing_depth3.sq",
    "e0005_one_missing_depth9.sq",
    "e0005_open_depth1.sq",
    "e0005_open_depth3.sq",
    "e0005_open_depth9.sq",
    "e0005_open_eof_depth3.sq",
    "e0005_paren_mid_line.sq",
    "e0005_surplus_depth1.sq",
    "e0005_surplus_depth3.sq",
    "e0005_surplus_depth9.sq",
    "e0005_unclosed_generic.sq",
    "e0005_unmatched_close.sq",
    "e0006_interp.sq",
    "e0006_regex_compile.sq",
    "e0007_char.sq",
    "e0008_bidi_comment.sq",
    "e0008_bidi_string.sq",
    "e0008_char_literal.sq",
    "e0008_doc_comment.sq",
    "e0008_form_feed_code.sq",
    "e0008_invisible_comment.sq",
    "e0008_invisible_string.sq",
    "e0008_lone_cr_comment.sq",
    "e0008_tag_comment.sq",
    "e0008_tag_string.sq",
    "e0008_terminator_comment.sq",
    "e0008_terminator_string.sq",
    "e0100_else_if_after_condition.sq",
    "e0100_else_if_let.sq",
    "e0100_expected.sq",
    "e0100_format_spec.sq",
    "e0100_leading_operator.sq",
    "e0100_leading_operator_condition.sq",
    "e0100_long_line.sq",
    "e0100_open_brace_dropped.sq",
    "e0100_two_arms_one_line.sq",
    "e0100_two_fields_one_line.sq",
    "e0100_two_variants_one_line.sq",
    "e0100_var_without_value.sq",
    "e0100_variant_of.sq",
    "e0101_item.sq",
    "e0102_endline.sq",
    "e0102_main.sq",
    "e0103_one_line_block.sq",
    "e0103_semicolon.sq",
    "e0104_chained.sq",
    "e0105_body.sq",
    "e0105_fnptr_top.sq",
    "e0106_operators.sq",
    "e0106_tight_operators.sq",
    "e0107_testname.sq",
    "e0108_type.sq",
    "e0109_keyword_name.sq",
    "e0109_let_mut.sq",
    "e0109_pattern.sq",
    "e0110_generics.sq",
    "e0110_res_option_nested.sq",
    "e0111_fntype.sq",
    "e0112_closure.sq",
    "e0113_underscore.sq",
    "e0114_deep_parens.sq",
    "e0418_constructors.sq",
    "hint_arrow_lambda.sq",
    "hint_c_style_for.sq",
    "hint_const_in_impl.sq",
    "hint_foreign_fn_function.sq",
    "hint_import_from.sq",
    "hint_include_line.sq",
    "hint_postfix_increment.sq",
    "hint_rust_type_names.sq",
    "hint_rust_type_names_more.sq",
    "hint_try_catch.sq",
    "hint_use_double_colon.sq",
    "interpolation.sq",
    "keywords_as_names.sq",
    "local_items.sq",
    "recover_items.sq",
    "recover_match.sq",
    "recover_struct.sq",
    "w0007_count.sq",
];

/// The exit status and the errors (`place CODE`) of `siq check MODE file`.
fn verdict(dir: &std::path::Path, mode: &str, file: &str) -> (i32, Vec<String>) {
    let o = common::siq_in(dir, &["check", mode, file]);
    let text = o.stdout + &o.stderr;
    assert!(!text.lines().any(|l| l.starts_with("error: ")), "`siq check {mode} {file}` did not check:\n{text}");
    let mut errors: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let mut words = l.split(' ');
            let (place, code) = (words.next()?, words.next()?);
            (code.len() == 5 && code.starts_with('E') && place.matches(':').count() >= 2).then(|| format!("{place} {code}"))
        })
        .collect();
    errors.sort();
    errors.dedup();
    (o.status, errors)
}

/// Compares both on `file`; records it in `differ` or `skipped`.
fn compare(dir: &std::path::Path, name: &str, file: &str, differ: &mut Vec<(String, String)>, skipped: &mut Vec<String>) {
    let audit = common::siq_in(dir, &["check", "--core-cap", file]);
    assert!(audit.status == 0 && !audit.stdout.contains("\"error\":"), "`--core-cap {file}` failed:\n{}{}", audit.stdout, audit.stderr);
    if audit.stdout.contains("\"skipped\":") {
        skipped.push(name.to_string());
    }
    let ast = verdict(dir, "--brief", file);
    let core = verdict(dir, "--core-enforce", file);
    if ast != core {
        differ.push((name.to_string(), format!("effects.sq {ast:?}\n      core {core:?}")));
    }
}

fn judge(differ: Vec<(String, String)>, skipped: Vec<String>, known: &[&str], pinned: &[&str]) {
    let new: Vec<String> = differ.iter().filter(|d| !known.contains(&d.0.as_str())).map(|d| format!("{}: {}", d.0, d.1)).collect();
    assert!(new.is_empty(), "the two checkers differ:\n{}", new.join("\n"));
    let gone: Vec<&&str> = known.iter().filter(|k| !differ.iter().any(|d| d.0 == **k)).collect();
    assert!(gone.is_empty(), "these agree now, take them off the list: {gone:?}");
    assert_eq!(skipped, pinned, "the files the core is not built for changed");
}

#[test]
fn the_core_agrees_on_the_values_of_listed_function_types() {
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    for (name, body) in REFUSED.iter().chain(ACCEPTED) {
        let file = format!("{name}.sq");
        let dir = common::program(&file, &format!("{HEAD}{body}\n"));
        compare(&dir, name, &file, &mut differ, &mut skipped);
    }
    // `loop_value`: both refuse it; `effects.sq` points at the value the `break` gives, the core at the `loop`.
    judge(differ, skipped, &["loop_value"], &[]);
}

#[test]
fn the_core_agrees_on_the_diagnostic_fixtures() {
    let dir = common::root().join("compiler/tests/diag");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".sq"))
        .collect();
    files.sort();
    assert!(files.len() > 250, "only {} fixtures", files.len());
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    for f in &files {
        compare(&dir, f, f, &mut differ, &mut skipped);
    }
    judge(differ, skipped, DIFFER, SKIPPED);
}
