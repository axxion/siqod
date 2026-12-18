//! Standard input and output are bytes (9.686, finding 003 of an outside fuzz campaign): on Windows the interpreter read standard input through the C
//! library in text mode, so `io.read_bytes()` ended at a 0x1A byte and read a CRLF as LF, and `io.write` wrote an LF as CRLF, where the native program
//! (and Linux and the Mac) keep every byte. The interpreter and a native build of the same program are run with the same input and must print the
//! same, and what the bytes say.
//!
//! The decision for text: `read_line` drops a `\n` and a `\r` before it (and only that: a `\r` in the middle of a line stays), `read_all` and
//! `read_bytes` keep every byte, `\r` and 0x1A included, on every system.

mod common;

use common::{output_within_input, siq};
use std::path::Path;
use std::process::Command;

/// The bytes of a program's output: the status and standard output untouched (`common::Out` turns a CRLF into an LF).
fn raw(cmd: &mut Command, input: &[u8]) -> (i32, Vec<u8>) {
    let o = output_within_input(cmd, Some(input)).unwrap();
    (o.status.code().unwrap_or(-1), o.stdout)
}

fn on_interpreter(dir: &Path, file: &str, input: &[u8]) -> (i32, Vec<u8>) {
    raw(Command::new(siq()).current_dir(dir).args(["run", file]), input)
}

fn native(dir: &Path, file: &str, input: &[u8]) -> (i32, Vec<u8>) {
    let exe = dir.join(format!("{file}.exe"));
    if !exe.exists() {
        let o = common::siq_in(dir, &["build", file, "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{file}: {}{}", o.stdout, o.stderr);
    }
    raw(&mut Command::new(&exe), input)
}

/// The inputs: the three of the report and the bytes that a text mode touches.
fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut long = vec![b'A'; 146];
    long.push(0x1a);
    long.push(b'B');
    vec![
        ("one 0x1A", vec![0x1a]),
        ("CRLF", b"A\r\nB".to_vec()),
        ("0x1A in the middle", long),
        ("all bytes", (0..=255u8).collect()),
        ("empty", vec![]),
        ("lone CR and CRLF pairs", b"\r\r\n\n\r".to_vec()),
        ("lines", b"A\r\nB\r\n\r\nC\rD\n\nE".to_vec()),
        ("block of 100000 bytes", (0..100000u32).map(|i| (i * 7 % 251) as u8).collect()),
    ]
}

#[test]
fn read_bytes_gives_every_byte_on_the_interpreter_and_natively() {
    let src = "fn main(){\nlet b=io.read_bytes()\nvar sum=0\nfor x in b.to_list(){\nsum+=x\n}\nprint(\"{b.len()} {sum}\")\n}\n";
    let dir = common::program("stdin_bytes.sq", src);
    for (what, input) in inputs() {
        let want = format!("{} {}\n", input.len(), input.iter().map(|&b| b as usize).sum::<usize>());
        let a = on_interpreter(&dir, "stdin_bytes.sq", &input);
        let b = native(&dir, "stdin_bytes.sq", &input);
        assert_eq!((a.0, String::from_utf8_lossy(&a.1).replace("\r\n", "\n")), (0, want.clone()), "interpreter, input {what}");
        assert_eq!((b.0, String::from_utf8_lossy(&b.1).replace("\r\n", "\n")), (0, want), "native, input {what}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_all_keeps_every_cr_and_read_line_drops_the_one_before_a_newline() {
    // read_all: the number of bytes of the text and of its carriage returns; read_line: the length of each line, `|` apart
    let all = "fn main(){\nlet s=io.read_all()\nvar cr=0\nfor b in s.to_bytes().to_list(){\nif b==13{\ncr+=1\n}\n}\nprint(\"{s.byte_len()} {cr}\")\n}\n";
    let lines = "fn main(){\nvar parts:List[Str]=[]\nloop{\nmatch io.read_line(){\nsome(l)=>parts.push(\"{l.byte_len()}\")\nnone=>break\n}\n}\nprint(parts.join(\"|\"))\n}\n";
    let dir = common::program("stdin_text.sq", all);
    std::fs::write(dir.join("stdin_lines.sq"), lines).unwrap();
    let ascii: Vec<(&str, Vec<u8>)> = inputs().into_iter().filter(|(_, b)| b.is_ascii()).collect();
    for (what, input) in &ascii {
        let want = format!("{} {}\n", input.len(), input.iter().filter(|&&b| b == 13).count());
        for (who, got) in [("interpreter", on_interpreter(&dir, "stdin_text.sq", input)), ("native", native(&dir, "stdin_text.sq", input))] {
            assert_eq!((got.0, String::from_utf8_lossy(&got.1).replace("\r\n", "\n")), (0, want.clone()), "read_all, {who}, input {what}");
        }
    }
    // "A\r\nB\r\n\r\nC\rD\n\nE": A, B, an empty line, `C\rD` (a CR in the middle stays), an empty line, E
    let want_lines = [("lines", "1|1|0|3|0|1\n"), ("CRLF", "1|1\n"), ("empty", "\n"), ("lone CR and CRLF pairs", "1|0|0\n")];
    for (what, want) in want_lines {
        let input = &ascii.iter().find(|(w, _)| *w == what).unwrap().1;
        for (who, got) in [("interpreter", on_interpreter(&dir, "stdin_lines.sq", input)), ("native", native(&dir, "stdin_lines.sq", input))] {
            assert_eq!((got.0, String::from_utf8_lossy(&got.1).replace("\r\n", "\n")), (0, want.to_string()), "read_line, {who}, input {what}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_puts_the_bytes_it_is_given() {
    // `io.write` and `print` end no line with a CR the program did not write; the interpreter and the native program print the same bytes
    let src = "fn main(){\nio.write(\"a\\nb\\r\\nc\\n\")\nio.write(\"\\u{1a}z\")\nprint(\"!\")\n}\n";
    let dir = common::program("stdout_bytes.sq", src);
    let want = b"a\nb\r\nc\n\x1az!\n".to_vec();
    let a = on_interpreter(&dir, "stdout_bytes.sq", b"");
    let b = native(&dir, "stdout_bytes.sq", b"");
    assert_eq!(a, (0, want.clone()), "interpreter");
    assert_eq!(b, (0, want), "native");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn eprint_and_files_keep_the_bytes_too() {
    // standard error is the compiler's own native call on the interpreter and the program's on the native side, as `print` is: no CR is added, and
    // `fs.read_bytes` of a file that holds a 0x1A byte and a CRLF gives all of it
    let src = "use std.fs\nfn main()!fs{\nio.eprint(\"a\\nb\\r\\n\\u{1a}z\")\nlet w=fs.write_bytes(\"data.bin\",Bytes.of([65,13,10,66,26,67]))\nmatch fs.read_bytes(\"data.bin\"){\nok(b)=>print(\"{b.len()}\")\nerr(_)=>print(\"cannot read\")\n}\nlet _w=w\n}\n";
    let dir = common::program("stderr_files.sq", src);
    let both = |cmd: &mut Command| {
        let o = output_within_input(cmd.current_dir(&dir), Some(b"")).unwrap();
        (o.status.code().unwrap_or(-1), o.stderr, String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))
    };
    let want = (0, b"a\nb\r\n\x1az\n".to_vec(), "6\n".to_string());
    assert_eq!(both(Command::new(siq()).args(["run", "stderr_files.sq"])), want, "interpreter");
    let exe = dir.join("stderr_files.exe");
    let b = common::siq_in(&dir, &["build", "stderr_files.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    assert_eq!(both(&mut Command::new(&exe)), want, "native");
    let _ = std::fs::remove_dir_all(&dir);
}
