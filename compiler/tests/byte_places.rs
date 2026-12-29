//! A byte place in a text that comes from outside (a source file, a path, an environment variable, a host name) may be
//! inside a character. Each case here put one there and trapped the compiler or the library (`byte range .. is not within
//! a text of .. bytes at character boundaries`); the language server's and the MCP server's headers are in `lsp.rs` and `mcp.rs`.

mod common;

use std::path::Path;

/// Writes `src` as `name` and runs `siq ARGS`: the status and everything it wrote, which never holds a trap of a byte place.
fn run(dir: &Path, name: &str, src: &str, args: &[&str]) -> (i32, String) {
    let file = dir.join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, src).unwrap();
    said(common::siq_in(dir, args))
}

fn said(o: common::Out) -> (i32, String) {
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(!all.contains("at character boundaries") && !all.contains("out of bounds for length"), "{all}");
    (o.status, all)
}

/// The search for `comptime embed` looks eight bytes back from a word `embed`.
#[test]
fn the_word_embed_after_a_letter_of_two_bytes_is_not_comptime() {
    let dir = common::scratch("bytes-embed");
    let (status, all) = run(&dir, "a.sq", "fn main(){\n// éabcdefg embed\nprint(1)\n}\n", &["check", "a.sq"]);
    assert_eq!(status, 0, "{all}");
}

/// A hint looks a fixed number of bytes back from its report.
#[test]
fn a_hint_reads_the_source_before_a_report_in_whole_characters() {
    let dir = common::scratch("bytes-hint");
    for pad in ["", "x"] {
        let src = format!("fn main(){{\n// {}{pad}\nlet x:Opt[Int]=ok(1)\n}}\n", "é".repeat(400));
        let (status, all) = run(&dir, "a.sq", &src, &["check", "a.sq"]);
        assert!(status == 1 && all.contains("E0400"), "{status} {all}");
    }
}

/// The values a contract was checked with are printed as they are.
#[test]
fn a_broken_contract_prints_text_and_characters_beyond_ascii() {
    let dir = common::scratch("bytes-contract");
    for (ty, want, given) in [("Str", "\"a\"", "\"é€\""), ("Char", "'a'", "'é'")] {
        let src = format!("fn f(s:{ty})->Int\nrequires s=={want}\n{{\nprint(s)\n1\n}}\nfn main(){{\nprint(f({given}))\n}}\n");
        let (status, all) = run(&dir, "a.sq", &src, &["check", "a.sq"]);
        assert!(status == 1 && all.contains("E0435") && all.contains(&format!("s = {given}")), "{status} {all}");
    }
}

/// The fix for a `mut` parameter looks four bytes back from the parameter's name for the word `mut`.
#[test]
fn a_mut_parameter_after_a_comment_beyond_ascii() {
    let dir = common::scratch("bytes-mut");
    for pad in ["a", "ab"] {
        let src = format!("fn f(a:Int,mut //éé{pad}\nx:Int){{\nprint(x+a)\n}}\nfn main(){{\nf(1,2)\n}}\n");
        let (status, all) = run(&dir, "a.sq", &src, &["check", "a.sq"]);
        assert!(status == 1 && all.contains("E0405"), "{status} {all}");
    }
}

/// A property looks for the word `assert` at the place of every trap, also one of a contract.
#[test]
fn a_property_reads_the_place_of_a_contract_as_bytes() {
    let dir = common::scratch("bytes-prop");
    let src = "fn g(s:Str)->Int{\nassert \"€€€\"!=s\n1\n}\nstruct T{\ns:Str\ninvariant \"€€€\"!=s\n}\nprop \"p\"(x:Int){\nlet _v=g(\"a\")\nlet _t=T{s:\"b\"}\nassert x<1000000\n}\n";
    let (status, all) = run(&dir, "a.sq", src, &["test", "a.sq"]);
    assert!(status == 1 && all.contains("falsified by x"), "{status} {all}");
}

/// The patch of a naming error compares the old name at the declaration of every other member, also a shorter one.
#[test]
fn the_patch_of_a_name_beside_a_comment_beyond_ascii() {
    let dir = common::scratch("bytes-rename");
    for pad in ["x", "xy"] {
        let src = format!("enum E{{\nA //{pad}éééééééé\nbad_variant\n}}\nfn main(){{\nprint(E.bad_variant==E.A)\n}}\n");
        let (status, all) = run(&dir, "a.sq", &src, &["check", "a.sq"]);
        assert!(status == 1 && all.contains("BadVariant"), "{status} {all}");
    }
}

/// A test's relative paths are put below its own directory: whether a path has a drive is its second byte.
#[test]
fn a_test_may_use_a_path_that_begins_beyond_ascii() {
    let dir = common::scratch("bytes-path");
    let (status, all) = run(&dir, "a.sq", "test \"t\"{\nassert not fs.exists(\"é.txt\")\n}\n", &["test", "a.sq"]);
    assert_eq!(status, 0, "{all}");
    let (status, all) = run(&dir, "é/b.sq", "test \"t\"{\nassert 1+1==2\n}\n", &["test", "é/b.sq"]);
    assert_eq!(status, 0, "{all}");
}

/// `SIQ_CACHE_DIR` that is no path from a root keeps nothing.
#[test]
fn a_cache_directory_that_begins_beyond_ascii() {
    let dir = common::scratch("bytes-cache");
    std::fs::write(dir.join("siq.toml"), "[package]\nname=\"p\"\nversion=\"0.1.0\"\nedition=\"2027\"\n").unwrap();
    std::fs::write(dir.join("main.sq"), "test \"t\"{\nassert 1+1==2\n}\n").unwrap();
    let (status, all) = said(common::siq_in_env(&dir, &["test", "--changed"], "SIQ_CACHE_DIR", "é".as_ref()));
    assert_eq!(status, 0, "{all}");
}

/// A simulated test is refused a variable whose name is cut in the message, between two characters.
#[test]
fn a_refusal_of_the_simulation_cuts_a_long_name_between_characters() {
    let dir = common::scratch("bytes-sim");
    let src = format!("test \"t\"{{\nlet _=env.get(\"a{}\")\n}}\n", "é".repeat(40));
    let (status, all) = run(&dir, "a.sq", &src, &["test", "a.sq", "--sim"]);
    assert!(status != 0 && all.contains(&format!("\"a{}...\"", "é".repeat(29))), "{status} {all}");
}

/// `std.memh` names the whole character that is not a digit.
#[test]
fn memh_names_a_digit_beyond_ascii() {
    let dir = common::scratch("bytes-memh");
    let src = "use std.memh\nfn main(){\nfor t in [\"0é\",\"@é\",\"1€2\"]{\nmatch memh.read_hex(t,32){\nok(_)=>print(\"read\")\nerr(e)=>print(\"{e}\")\n}\n}\n}\n";
    let (status, all) = run(&dir, "a.sq", src, &["run", "a.sq"]);
    assert!(status == 0 && all.matches("`é` is not a digit").count() == 2 && all.contains("`€` is not a digit"), "{status} {all}");
}

/// A host name ending in a dot is cut by bytes. (Two dots leave an empty label, so nothing is sent.)
#[test]
fn a_host_name_beyond_ascii_that_ends_in_a_dot() {
    let dir = common::scratch("bytes-dns");
    let src = "use std.net\nfn main(){\nprint(net.resolve_via(net.Addr{host:\"127.0.0.1\",port:9},\"éé..\").is_err())\n}\n";
    let (status, all) = run(&dir, "a.sq", src, &["run", "a.sq"]);
    assert!(status == 0 && all.contains("true"), "{status} {all}");
}
