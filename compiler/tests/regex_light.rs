//! The Unicode tables of `std.regex` (about 50 KB of a program) are linked only when a pattern may need them (`without_unicode` in `selfhost/src/stdlink.sq`, the constant
//! `UNICODE` of `compiler/std/regex.sq`): when every `regex.compile` of the program, and of the library modules it reaches, takes a string literal with no `\p`, no flag group
//! and no interpolation, the constant is 0 and the tables are not in the executable. Any other call (a name, a sum, a function value) keeps them. What a pattern means never
//! depends on this: the programs below give the same answers either way, and the sizes show which way each was built.

mod common;

fn build_and_run(name: &str, src: &str, args: &[&str]) -> (u64, String) {
    let exe = common::build_exe(name, src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let size = std::fs::metadata(&exe).unwrap().len();
    let out = common::run_exe(&exe, args);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    (size, text)
}

/// The size of the program of plain literal patterns, built once.
fn light() -> u64 {
    static SIZE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| build_and_run("regex_light_a", PLAIN, &[]).0)
}

const PLAIN: &str = r#"use std.regex
fn main() {
    let re = regex.compile("[a-z]+\\d").unwrap()
    let ok = regex.compile("(?P<y>\\d+)-(?:a|b)").unwrap()
    let t1 = "ab1 cd2 e"
    let t2 = "12-a 3-c 45-b"
    print("{re.find_all(t1).len()} {ok.find_all(t2).len()}")
}
"#;

const NAMED: &str = r#"use std.regex
fn main() {
    let p = "[a-z]+\\d"
    let q = "(?P<y>\\d+)-(?:a|b)"
    let re = regex.compile(p).unwrap()
    let ok = regex.compile(q).unwrap()
    let t1 = "ab1 cd2 e"
    let t2 = "12-a 3-c 45-b"
    print("{re.find_all(t1).len()} {ok.find_all(t2).len()}")
}
"#;

#[test]
fn a_program_of_plain_literal_patterns_leaves_the_unicode_tables_out_and_gives_the_same_answers() {
    let light = light();
    let (_, out) = build_and_run("regex_light_a2", PLAIN, &[]);
    assert_eq!(out, "2 2\n");
    let (full, out2) = build_and_run("regex_light_b", NAMED, &[]);
    assert_eq!(out2, "2 2\n");
    assert!(light + 30_000 < full, "light {light} bytes, full {full} bytes");
}

#[test]
fn a_property_a_flag_group_or_a_unicode_word_keeps_the_tables_and_works() {
    for (name, pattern, text, want) in [
        ("regex_light_p", r"\\p\{L}+", "aé É b", "3"),
        ("regex_light_i", "(?i)é", "é É", "2"),
        ("regex_light_u", r"(?u)\\w+", "é", "1"),
        ("regex_light_f", "(?i:é)", "é É", "2"),
    ] {
        let src = format!("use std.regex\nfn main() {{\n    let re = regex.compile(\"{pattern}\").unwrap()\n    let t = \"{text}\"\n    print(\"{{re.find_all(t).len()}}\")\n}}\n");
        let (size, out) = build_and_run(name, &src, &[]);
        assert_eq!(out, format!("{want}\n"), "{name}");
        assert!(size > light() + 30_000, "{name}: {size} bytes, light is {}", light());
    }
}

#[test]
fn the_other_ways_to_make_a_pattern_keep_the_tables() {
    // A name, an alias of the module, a sum, a pattern with an argument in it.
    let progs = [
        ("regex_light_n", "use std.regex\nfn main() {\n    let p = \"\\\\p\\{L}+\"\n    let t = \"aé b\"\n    print(\"{regex.compile(p).unwrap().find_all(t).len()}\")\n}\n"),
        ("regex_light_s", "use std.regex\nfn main() {\n    let p = \"\\\\\" + \"p\\{L}+\"\n    let t = \"aé b\"\n    print(\"{regex.compile(p).unwrap().find_all(t).len()}\")\n}\n"),
        ("regex_light_l", "use std.regex as rx\nfn main() {\n    let p = \"\\\\p\\{L}+\"\n    let t = \"aé b\"\n    print(\"{rx.compile(p).unwrap().find_all(t).len()}\")\n}\n"),
        ("regex_light_g", "use std.regex\nfn main() {\n    let a = arg(0)\n    let p = \"\\\\p\\{L}\" + a\n    let t = \"aé b\"\n    print(\"{regex.compile(p).unwrap().find_all(t).len()}\")\n}\n"),
    ];
    for (name, src) in progs {
        let (size, out) = build_and_run(name, src, &["+"]);
        assert_eq!(out, "2\n", "{name}");
        assert!(size > light() + 30_000, "{name}: {size} bytes, light is {}", light());
    }
}
