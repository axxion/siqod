//! Character positions in a text (`len`, `find`, `s[i]`, `s[a..b]`) are counted sixteen or eight bytes at a time: they give what
//! the list of the characters gives, for characters of one to four bytes at every place in a block, and trap with the same words
//! in the program's own line.

mod common;

const PROGRAM: &str = r#"fn at(t: Str, i: Int) -> Char {
    t[i]
}

fn cut(t: Str, a: Int, b: Int) -> Str {
    t[a..b]
}

fn tail(t: Str, a: Int) -> Str {
    t[a..]
}

fn check(t: Str) {
    let cs = t.chars()
    if t.len() != cs.len() {
        panic("len of {t}")
    }
    for i in 0..cs.len() {
        let rest = cs[i..cs.len()].join("")
        if at(t, i) != cs[i] or tail(t, i) != rest or t.find(rest).unwrap_or(-1) > i {
            panic("at {i} of {t}")
        }
        for j in i..cs.len() + 1 {
            if cut(t, i, j) != cs[i..j].join("") {
                panic("{i}..{j} of {t}")
            }
        }
    }
    if tail(t, cs.len()) != "" or cut(t, cs.len(), cs.len()) != "" {
        panic("the end of {t}")
    }
}

fn main() {
    let parts = ["a", "é", "€", "𝄞", "b"]
    for n in 0..36 {
        check("x" * n + "é€𝄞" + "y" * (n % 19))
        check((0..n).map(|i| parts[(i * 7 + n) % 5]).join(""))
    }
    let t = "abcé€𝄞defgh"
    match arg(0) {
        "at" => print(at(t, arg(1).int()))
        "cut" => print(cut(t, arg(1).int(), arg(2).int()))
        "tail" => print(tail(t, arg(1).int()))
        _ => print("ok")
    }
}
"#;

const TRAPS: [(&[&str], &str, &str); 6] = [
    (&["at", "-1"], "index -1 out of bounds for length 11", "in at at pos.sq:2"),
    (&["at", "11"], "index 11 out of bounds for length 11", "in at at pos.sq:2"),
    (&["cut", "3", "2"], "slice 3..2 out of bounds for length 11", "in cut at pos.sq:6"),
    (&["cut", "0", "12"], "slice 0..12 out of bounds for length 11", "in cut at pos.sq:6"),
    (&["tail", "-1"], "slice -1..11 out of bounds for length 11", "in tail at pos.sq:10"),
    (&["tail", "12"], "slice 12..11 out of bounds for length 11", "in tail at pos.sq:10"),
];

fn expect(run: impl Fn(&[&str]) -> (i32, String, String), what: &str) {
    let (status, out, err) = run(&["all"]);
    assert_eq!((status, out.trim()), (0, "ok"), "{what}: {err}");
    for (args, message, frame) in TRAPS {
        let (status, _, err) = run(args);
        let lines: Vec<&str> = err.lines().map(str::trim).collect();
        assert_eq!((status, &lines[..2]), (101, &[&format!("error: {message}")[..], frame][..]), "{what} {args:?}: {err}");
    }
}

#[test]
fn positions_count_characters_and_trap_in_the_line_of_the_program_on_the_interpreter() {
    let dir = common::program("pos.sq", PROGRAM);
    expect(
        |args| {
            let mut all = vec!["run", "pos.sq", "--"];
            all.extend_from_slice(args);
            let o = common::siq_in(&dir, &all);
            (o.status, o.stdout, o.stderr)
        },
        "interpreter",
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn positions_count_characters_and_trap_in_the_line_of_the_program_natively() {
    let dir = common::program("pos.sq", PROGRAM);
    let exe = dir.join(if cfg!(windows) { "pos.exe" } else { "pos" });
    let o = common::siq_in(&dir, &["build", "pos.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    expect(
        |args| {
            let ran = common::output_within(std::process::Command::new(&exe).args(args)).unwrap();
            (ran.status.code().unwrap_or(-1), common::text(&ran.stdout), common::text(&ran.stderr))
        },
        "native",
    );
    let _ = std::fs::remove_dir_all(&dir);
}
