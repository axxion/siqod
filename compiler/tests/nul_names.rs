//! A name that holds a NUL (a file, a directory, a variable of the environment, a host, a library, a symbol) is refused: the calls of the system take a name to
//! end at its NUL and would work on another one. On the disk and in the fakes, on the interpreter and in a native program.

mod common;

const PROGRAM: &str = include_str!("nul_names/fs.sq");

fn want() -> String {
    let refused = "the name holds a NUL";
    let mut rows = String::from("exists: false false false\n");
    for what in [
        "read_text", "read_bytes", "read_range", "write_text", "write_bytes", "append_text", "write_atomic", "write new", "open", "create", "open_bytes", "copy from",
        "copy to", "rename from", "rename to", "remove", "remove_dir", "list_dir", "list_dir_bytes", "create_dir", "sync_dir", "metadata", "set_mode", "is_link", "map",
    ] {
        let why = if what == "rename to" { "the new name holds a NUL" } else { refused };
        rows.push_str(&format!("{what}: {why}\n"));
    }
    rows.push_str("left: [\"a\", \"dir\"] [\"x\"] keep keep\n--\n");
    let rest = "sys_file: true 0 keep\nenv: true true true\nwatch: false\nresolve: true\nconnect: true true\nlisten: true\nfake: true true true\n";
    format!("{rows}{rows}{rest}")
}

#[test]
fn a_name_with_a_nul_is_no_name() {
    let dir = common::scratch("nul_names");
    std::fs::write(dir.join("t.sq"), PROGRAM).unwrap();
    let o = common::siq_in_env(&dir, &["run", "t.sq"], "NUL_NAME", "set".as_ref());
    assert_eq!((o.status, o.stdout.as_str()), (0, want().as_str()), "{}", o.stderr);
    std::fs::remove_dir_all(dir.join("d")).unwrap();
    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
    let b = common::siq_in(&dir, &["build", "t.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    let mut c = std::process::Command::new(&exe);
    let o = common::out_of(common::output_within(c.current_dir(&dir).env("NUL_NAME", "set")).unwrap());
    assert_eq!((o.status, o.stdout.as_str()), (0, want().as_str()), "{}", o.stderr);
}

/// The memory file system is prepared with names too, by calls that give no `Err`.
#[test]
fn a_memory_file_is_not_made_with_a_nul_in_its_name() {
    for call in ["file(\"a\\0b\", \"x\")", "file_bytes(\"a\\0b\", Bytes.of([1]))"] {
        let e = common::interp(&format!("use std.fs\nfn main() {{\n    let m = fs.memory().{call}\n    with fs = m {{ print(fs.exists(\"a\")) }}\n}}\n")).unwrap_err();
        assert!(e.contains("fs.memory: the name of a file holds a NUL"), "{e}");
    }
}

/// The names of `@link` and `@symbol` go into the image as C strings.
#[test]
fn a_library_and_a_symbol_have_no_nul() {
    for (link, symbol, want) in [("m", "cbrt", 0), ("m\\0x", "cbrt", 1), ("m", "cbrt\\0x", 1)] {
        let src = format!("@link(\"{link}\")\nextern \"c\" {{\n    @symbol(\"{symbol}\")\n    fn root3(x: Float) -> Float\n}}\nfn main() !ffi !unsafe {{\n    unsafe {{ print(root3(8.0)) }}\n}}\n");
        assert_eq!(common::codes(&src).iter().filter(|c| *c == "E0477").count(), want, "{src}{:?}", common::codes(&src));
    }
}
