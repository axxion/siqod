//! A whole-file read of a file whose size reads as 0 (Linux `/proc`, a pipe): `fs.read_text`, `fs.read_bytes` and `fs.read_range` give what open and read give,
//! natively and under `siq run`.
#![cfg(target_os = "linux")]

mod common;

use std::process::Command;

const PROGRAM: &str = r#"use std.fs
use std.env

fn pieces(path: Str) -> Bytes !fs {
    let f = fs.open(path).unwrap()
    var parts: List[Bytes] = []
    loop {
        let b = f.read(1000).unwrap()
        if b.len() == 0 {
            break
        }
        parts.push(b)
    }
    Bytes.join_all(parts)
}

fn lines(b: Bytes) -> Int {
    b.to_list().filter(|x| x == 10).len()
}

fn main() !io !fs !env {
    let fifo = env.args()[0]
    print(fs.read_bytes(fifo).unwrap().len())
    for path in ["/proc/filesystems", "/proc/version"] {
        let want = pieces(path)
        print(want.len() > 0 and fs.read_bytes(path).unwrap() == want)
        print(fs.read_text(path).unwrap().to_bytes() == want)
        print(fs.read_range(path, 0, 1 << 40).unwrap() == want)
    }
    // Over 4 KiB, and its numbers move between two reads: the lines are compared.
    let cpu = lines(pieces("/proc/cpuinfo"))
    print(cpu > 0 and lines(fs.read_bytes("/proc/cpuinfo").unwrap()) == cpu)
    print(fs.read_bytes("empty").unwrap().len())
}
"#;

#[test]
fn a_size_of_zero_does_not_cut_a_read() {
    let dir = common::scratch("fs-unsized");
    std::fs::write(dir.join("main.sq"), PROGRAM).unwrap();
    std::fs::write(dir.join("empty"), "").unwrap();
    let fifo = dir.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let built = common::siq_in(&dir, &["build", "main.sq", "-o", "main", "--check-leaks"]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let want = format!("100000\n{}0\n", "true\n".repeat(7));
    let fifo_text = fifo.to_string_lossy().into_owned();
    for how in ["native", "run"] {
        let to = fifo.clone();
        // More than the first buffer, so it grows.
        let writer = std::thread::spawn(move || std::fs::write(to, vec![b'x'; 100_000]).unwrap());
        let got = if how == "native" {
            let o = common::output_within(Command::new(dir.join("main")).current_dir(&dir).arg(&fifo_text)).unwrap();
            assert!(o.status.success(), "{}", common::text(&o.stderr));
            common::text(&o.stdout)
        } else {
            let o = common::siq_in(&dir, &["run", "main.sq", "--", &fifo_text]);
            assert_eq!(o.status, 0, "{}", o.stderr);
            o.stdout
        };
        assert_eq!(got, want, "{how}");
        writer.join().unwrap();
    }
}
