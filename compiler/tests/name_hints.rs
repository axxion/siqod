//! A name that is not there gets a patch only when the name offered does the same thing: another verb, another kind of
//! data, another byte order, width or signedness is named in a note at most (`siq fix --all` applies guesses).

mod common;

fn check(src: &str) -> String {
    let dir = common::program("t.sq", src);
    let out = common::siq_in(&dir, &["check", "t.sq"]).stderr;
    common::siq_in(&dir, &["fix", "--all", "t.sq"]);
    let after = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert_eq!(after, src, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn another_operation_is_no_patch() {
    let out = check("use std.fs\n\nfn main() {\n    let r = fs.append_text_atomic(\"a.log\", \"x\")\n    print(r.is_ok())\n}\n");
    assert!(out.contains("append_text`"), "{out}");
    assert!(!out.contains("= fix"), "{out}");
    let out = check("use std.fs\n\nfn main() {\n    let r = fs.read_lines(\"a.txt\")\n    print(r.is_ok())\n}\n");
    assert!(out.contains("read_text"), "{out}");
    assert!(!out.contains("= fix"), "{out}");
}

#[test]
fn another_width_or_sign_is_no_patch() {
    // `u8_le` is nothing the library has, and `u16_le` is one letter off.
    let src = "fn main() {\n    let b = Bytes.of([1, 2, 3, 4])\n    print(b.u8_le(0).unwrap_or(0))\n}\n";
    let out = check(src);
    assert!(!out.contains("= fix"), "{out}");
}

#[test]
fn a_misspelling_still_gets_its_patch() {
    let dir = common::program("t.sq", "use std.fs\n\nfn main() {\n    print(fs.apend_text(\"a\", \"b\").is_ok())\n}\n");
    let out = common::siq_in(&dir, &["check", "t.sq"]).stderr;
    assert!(out.contains("append_text") && out.contains("= fix"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_signed_readers_sign_extend() {
    let src = "fn main() {\n    let b = Bytes.of([255, 254, 0, 1, 128, 0, 0, 0, 127, 255, 255, 255])\n    print(\"{b.i16_be(0).show()} {b.i16_le(0).show()} {b.i16_be(2).show()} {b.i32_be(4).show()} {b.i32_le(4).show()} {b.i32_be(8).show()} {b.i32_be(9).show()}\")\n    let buf = b.to_buf()\n    print(\"{buf.i16_be(0).show()} {buf.i16_le(0).show()} {buf.i32_be(4).show()} {buf.i32_le(8).show()}\")\n}\n";
    let want = "some(-2) some(-257) some(1) some(-2147483648) some(128) some(2147483647) none\nsome(-2) some(-257) some(-2147483648) some(-129)\n";
    let got = common::interp(src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(got.replace("\r\n", "\n"), want);
}
