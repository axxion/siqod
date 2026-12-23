//! Differential oracle and mutant tests for SP.2 std byte loops (`base64`, `Bytes.hex`, `Bytes` word readers,
//! `Buf[U8]` word writers, `memh`, `url`): runs `tests/lib/bytes_speed.sq` on the interpreter and natively (including
//! 1 MiB inputs with `--check-leaks`), and verifies that deliberate mutants in each modified std file are caught.

mod common;

use std::path::Path;
use std::process::Command;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_dir(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

#[test]
fn bytes_speed_oracle_passes_on_interpreter() {
    let dir = common::scratch("bytes-speed-interp");
    std::fs::copy(common::root().join("compiler/tests/lib/bytes_speed.sq"), dir.join("bytes_speed.sq")).unwrap();
    let o = common::siq_in(&dir, &["run", "bytes_speed.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout.trim(), "bytes_speed ok");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn bytes_speed_oracle_passes_natively_including_1mib() {
    let dir = common::scratch("bytes-speed-native");
    std::fs::copy(common::root().join("compiler/tests/lib/bytes_speed.sq"), dir.join("bytes_speed.sq")).unwrap();
    let exe = dir.join(if cfg!(windows) { "bytes_speed.exe" } else { "bytes_speed" });
    let o = common::siq_in(&dir, &["build", "bytes_speed.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).arg("full")).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout).trim(), "bytes_speed ok");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Deliberate mutants in the rewritten std byte loops: every mutant must fail `bytes_speed.sq`.
#[test]
fn bytes_speed_catches_mutants() {
    let mutants: [(&str, &str, &str); 6] = [
        // 1. base64 encode_bytes: wrong bit shift in grouped loop
        ("base64.sq", "out[o.wrap_add(2)]=tbl[(w>>6)&63]\nout[o.wrap_add(3)]=tbl[w&63]", "out[o.wrap_add(2)]=tbl[(w>>6)&63]\nout[o.wrap_add(3)]=tbl[(w>>1)&63]"),
        // 2. base64 decode_bytes: drop mixed-alphabet flag check
        ("base64.sq", "if(flags&67108864)!=0 or(flags&50331648)==50331648 or bad_tail{", "if(flags&67108864)!=0 or bad_tail{"),
        // 3. base64 decode_bytes: drop unused trailing bits check
        ("base64.sq", "if(v1&15)!=0{", "if(v1&7)!=0{"),
        // 4. core.sq Bytes.hex: swap hi/lo nibbles
        ("core.sq", "out[o]=tbl[b0>>4]\nout[o.wrap_add(1)]=tbl[b0&15]", "out[o]=tbl[b0&15]\nout[o.wrap_add(1)]=tbl[b0>>4]"),
        // 5. core.sq Bytes.u32_le: wrong byte shift
        ("core.sq", "(self.byte_at(i.wrap_add(2))<<16)|(self.byte_at(i.wrap_add(3))<<24))", "(self.byte_at(i.wrap_add(2))<<16)|(self.byte_at(i.wrap_add(3))<<23))"),
        // 6. memh.sq clean_digits: stop skipping underscores
        ("memh.sq", "if b==95{\ncontinue\n}", "if b==94{\ncontinue\n}"),
    ];
    for (i, (file, from, to)) in mutants.iter().enumerate() {
        let dir = common::scratch(&format!("bytes-speed-mutant{i}"));
        let std_dir = dir.join("std");
        copy_dir(&common::root().join("compiler/std"), &std_dir);
        let target_file = std_dir.join(file);
        let src = std::fs::read_to_string(&target_file).unwrap().replace("\r\n", "\n");
        assert_eq!(src.matches(from).count(), 1, "mutant {i} ({file}): anchor not unique: {from}");
        std::fs::write(&target_file, src.replace(from, to)).unwrap();
        std::fs::copy(common::root().join("compiler/tests/lib/bytes_speed.sq"), dir.join("bytes_speed.sq")).unwrap();
        let o = common::siq_in(&dir, &["run", "--std", &std_dir.to_string_lossy(), "bytes_speed.sq"]);
        let passed = o.status == 0 && o.stdout.trim() == "bytes_speed ok";
        assert!(!passed, "mutant {i} ({file}: {from}) was NOT caught!");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
