//! The hang and out-of-memory class of the round 11 sweep (an outside review called every public function of `compiler/std` with extreme arguments): a size, count, id or
//! iteration parameter, or a long input, ends at once with an answer or a clear trap, and no step is quadratic. The program `tests/lib/std_limits.sq` has one site for each function
//! that was changed (the first argument names it); every site is run natively with a limit of ten seconds (before the changes each one of the sites that hung or ran out of memory
//! took the whole limit or the whole heap). Not here, because they are as documented (`siq topic bytes`: a count that asks for one allocation of 2^40 or more, or more than the
//! heap takes, is `out of memory`): `Buf.new`, `with_capacity`, `repeat`, `pad_left`, `zfill`, `rand.bytes`, `sha3.shake128`, `decode_bc1` and the like.

mod common;

use std::path::PathBuf;
use std::process::Command;

const SRC: &str = include_str!("lib/std_limits.sq");

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn exe() -> PathBuf {
    static EXE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    // In a directory of the whole run: the test that asks first may end first, and its own scratch directory goes with it.
    EXE.get_or_init(|| {
        let dir = common::scratch_shared("std-limits");
        std::fs::write(dir.join("std_limits.sq"), lf(SRC)).unwrap();
        let o = common::siq_in(&dir, &["build", "std_limits.sq", "-o", "std_limits.exe"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        dir.join("std_limits.exe")
    })
    .clone()
}

enum Want {
    /// Exit status 0 and exactly this output.
    Prints(&'static str),
    /// Status 101 and a first line of stderr that starts with this text.
    Traps(&'static str),
}
use Want::*;

const LIMIT_SECS: u64 = 10;

fn run(site: &str, extra: &[&str]) -> common::Out {
    let mut cmd = Command::new(exe());
    cmd.arg(site).args(extra);
    common::run_limited(cmd, LIMIT_SECS)
}

fn check(site: &str, extra: &[&str], want: &Want) {
    let o = run(site, extra);
    assert_ne!(o.status, common::TIMED_OUT, "{site}: no answer in {LIMIT_SECS} seconds");
    match want {
        Prints(text) => assert_eq!((o.status, lf(&o.stdout).trim_end(), o.stderr.as_str()), (0, *text, ""), "{site}"),
        Traps(first) => {
            let line = lf(&o.stderr).lines().next().unwrap_or("").to_string();
            assert!(o.status == 101 && line.starts_with(first), "{site}: status {} first line `{line}`, wanted one that starts `{first}`", o.status);
        }
    }
}

fn table() -> Vec<(&'static str, Want)> {
    vec![
        ("art_set", Traps("error: requires #1 of `set` failed")),
        ("art_glow", Traps("error: requires #1 of `glow` failed")),
        ("art_ground", Traps("error: requires #1 of `ground` failed")),
        ("art_ok", Prints("65536")),
        ("dirs_empty", Prints("0")),
        ("cache_key", Prints("64 57baaf1a712d675c7f58274bab1c5c0ce24d0b435b8491b5ae50f258cceebf67")),
        ("bigint_hex", Prints("4194304")),
        ("bigint_dec", Prints("3321928")),
        ("bigint_roundtrip", Prints("0 123 true -255 true")),
        ("buf_slice", Traps("error: slice 1..2147483648 out of bounds for length 3")),
        ("buf_slice_low", Traps("error: slice -9223372036854775808..1 out of bounds for length 3")),
        ("float_fixed", Prints("5000002 1.0000 0.100000 2 0.12 NaN")),
        ("format_float", Prints("3000006")),
        ("aes_short", Traps("error: crypto.aes_encrypt: the key has 3 bytes, AES takes 16, 24 or 32")),
        ("aes_long", Traps("error: crypto.aes_encrypt: the key has 1048576 bytes")),
        ("scrypt_n", Traps("error: crypto.scrypt: the cost is a power of two below 2^(16 * r)")),
        ("scrypt_rfc", Traps("error: crypto.scrypt: the cost is a power of two below 2^(16 * r)")),
        ("scrypt_ok", Prints("16")),
        ("decimal_zero", Prints("2147483648 2147483648 2147483648")),
        ("fp_scale", Traps("error: requires #1 of `add_product` failed")),
        ("light_image", Traps("error: requires #1 of `light.to_image` failed")),
        ("light_plane", Traps("error: requires #1 of `light.to_plane` failed")),
        ("memh_hex", Prints("line 1: the value has 41")),
        ("memh_hex_x", Prints("line 1: the value has 41")),
        ("noise_fbm", Prints("true true true true")),
        ("simd_matmul", Traps("error: requires #1 of `matmul` failed")),
        ("simd_matmul_ok", Prints("[1.0, 2.0, 3.0, 4.0]")),
        ("texc_bc1", Traps("error: requires #1 of `texc.bc1` failed")),
        ("texc_bc5", Traps("error: requires #1 of `texc.bc5` failed")),
        ("texc_bc7", Traps("error: requires #1 of `texc.bc7` failed")),
        ("texc_mips", Traps("error: assertion failed: texc.mips: more levels than a chain of this size has")),
        ("texc_mips_short", Traps("error: requires #1 of `texc.mips` failed")),
        ("texc_mips_bc1", Traps("error: requires #1 of `texc.mips_bc1` failed")),
        ("texc_mips_bc5", Traps("error: assertion failed: texc.mips: more levels than a chain of this size has")),
        ("texc_mips_bc7", Traps("error: requires #1 of `texc.mips_bc7` failed")),
        ("texc_ok", Prints("8 2 16")),
        ("damage_tile", Prints("1")),
        ("row_at_long", Prints("true")),
        ("row_at_same", Prints("0 true")),
        ("frames", Traps("error: web_fake: 2147483648 frames pass the page's time limit")),
        ("frames_ok", Prints("50")),
    ]
}

#[test]
fn every_changed_function_ends_at_once_with_an_answer_or_a_clear_trap() {
    let rows = table();
    let sites: Vec<&(&str, Want)> = rows.iter().collect();
    // one at a time: a limit of ten seconds each, and a site that ran out of heap (4 GiB) must not run beside another
    for (site, want) in sites {
        check(site, &[], want);
    }
}

#[test]
fn the_walk_of_the_directories_under_a_path_is_bounded_in_depth() {
    let dir = common::scratch("std-limits-dirs");
    let mut deep = dir.clone();
    for _ in 0..80 {
        deep.push("d");
    }
    std::fs::create_dir_all(&deep).unwrap();
    let top = dir.join("d");
    // the top and 64 levels below it
    check("dirs_deep", &[top.to_str().unwrap()], &Prints("65"));
    let _ = std::fs::remove_dir_all(&dir);
}
