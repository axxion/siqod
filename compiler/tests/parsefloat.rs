//! `Str.parse_float` (7.35): the package `tests/parsefloat` reads `cases.txt` (6,000 decimal strings of every shape the parser has a path for, written
//! by `tests/tools/gen_floats.py`, each with the bits Python's float() gives it, or `none`) and compares; the interpreter and the native code both
//! must agree with every line; so must they on texts of up to a million digits, whose bits are those of Rust's parser, in a time that grows with the length and not with its square. The long run (10 million strings) is `gen_floats.py` with `check.sq`, described in the script.

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/parsefloat"), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

#[test]
fn parse_float_agrees_with_the_reference_on_the_interpreter() {
    let dir = package("parsefloat-interp");
    let o = common::siq_in(&dir, &["run", "src/check.sq", "--", "cases.txt"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("checked 60") && o.stdout.contains(", 0 differ"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn parse_float_agrees_with_the_reference_natively() {
    let dir = package("parsefloat-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/check.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(std::process::Command::new(&exe).arg("cases.txt").current_dir(&dir)).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    assert!(out.contains("checked 60") && out.contains(", 0 differ"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lines for `check.sq` with texts longer than the 800 digits the parser keeps, each with the bits of Rust's `f64` parser: numbers halfway between two floats (up to the
/// longest there are, of 768 digits) followed by zeros, by zeros and a last 1, and by nines from just below, as fractions, as whole numbers with a negative exponent, and
/// after as many zeros behind the point with an exponent that makes up for them.
fn long_cases(digits: usize) -> String {
    // the digits of n x 5^1075, which is n / 2^1075 with the point moved 1,075 digits
    let halves = |n: u64| -> String {
        let mut d: Vec<u32> = n.to_string().bytes().rev().map(|b| (b - b'0') as u32).collect();
        for _ in 0..1075 {
            let mut carry = 0;
            for x in d.iter_mut() {
                let v = *x * 5 + carry;
                *x = v % 10;
                carry = v / 10;
            }
            if carry > 0 {
                d.push(carry);
            }
        }
        d.iter().rev().map(|x| char::from(b'0' + *x as u8)).collect()
    };
    let longest = halves((1 << 54) - 1);
    assert_eq!(longest.len(), 768);
    let zeros = "0".repeat(digits);
    let mut out = String::new();
    for (tie, exp) in [("9007199254740993".to_string(), 0i64), ("9007199254740995".into(), 0), ("100000000000000011102230246251565404236316680908203125".into(), -53), (halves(1), -1075), (halves((1 << 53) - 1), -1075), (longest, -1075)] {
        let (front, last) = tie.split_at(tie.len() - 1);
        let below = format!("{front}{}", last.parse::<u32>().unwrap() - 1);
        for (m, tail) in [(&tie, zeros.clone()), (&tie, format!("{zeros}1")), (&below, "9".repeat(digits))] {
            for text in [
                format!("{m}.{tail}e{exp}"),
                format!("-{m}{tail}e{}", exp - tail.len() as i64),
                format!("0.{zeros}{m}{tail}e{}", exp + (digits + m.len()) as i64),
            ] {
                out += &format!("{text} {:016x}\n", text.parse::<f64>().unwrap().to_bits());
            }
        }
    }
    // an exponent of seven digits (for 100,000) that only the length of the number makes up for
    out += &format!("1{}e-{} 3ff0000000000000\n", "0".repeat(10 * digits), 10 * digits);
    // out of range at both ends, and a text that is wrong only at its end
    out += &format!("1{zeros} 7ff0000000000000\n0.{zeros}1 0000000000000000\n1{zeros}x none\n");
    out
}

#[test]
fn long_texts_are_rounded_correctly_on_the_interpreter() {
    let dir = package("parsefloat-long-interp");
    std::fs::write(dir.join("long.txt"), long_cases(2000)).unwrap();
    let o = common::siq_in(&dir, &["run", "src/check.sq", "--", "long.txt"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, "checked 58, 0 differ\n", ""));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 58 texts of 100,000 to a million digits, and a JSON number of a million: a moment, and minutes when the work for a digit grows with the digits before it.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn long_texts_are_rounded_correctly_in_linear_time_natively() {
    let dir = package("parsefloat-long-native");
    std::fs::write(dir.join("long.txt"), long_cases(100_000)).unwrap();
    std::fs::write(dir.join("num.json"), format!("[0.{}]", "3".repeat(1_000_000))).unwrap();
    std::fs::write(dir.join("big.json"), format!("[{}]", "1".repeat(1_000_000))).unwrap();
    std::fs::write(
        dir.join("src/numbers.sq"),
        "use std.fs\nuse std.json\nfn main(){\nfor f in[\"num.json\",\"big.json\"]{\nmatch json.parse(fs.read_text(f).unwrap()){\nok(v)=>print(json.print(v))\nerr(e)=>print(e.text())\n}\n}\n}\n",
    )
    .unwrap();
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    for (src, arg, want) in [("check", "long.txt", "checked 58, 0 differ\n"), ("numbers", "", "[0.3333333333333333]\n")] {
        let exe = dir.join(format!("{src}{suffix}"));
        let o = common::siq_in(&dir, &["build", &format!("src/{src}.sq"), "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg(arg).current_dir(&dir);
        let ran = common::run_limited(cmd, 60);
        assert_ne!(ran.status, common::TIMED_OUT, "{src}: no answer in 60 s");
        assert_eq!((ran.status, ran.stderr.as_str()), (0, ""), "{src}: {}", ran.stdout);
        assert!(ran.stdout.starts_with(want), "{src}: {}", ran.stdout);
        assert!(src == "check" || ran.stdout.contains("1.8e308"), "{}", ran.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
