//! The private keys of ECDSA (`crypto.ecdsa_public`, `crypto.ecdsa_sign`: the size of the curve, `0 < d < n`, anything else a
//! panic) and of `std.tls` (a key in PEM out of that range is an `err` of `tls.identity`; the P-256 key the library makes of a
//! hash is always in it: checked on a copy of the library that makes `tls.p256_scalar` public), on the interpreter and natively. The decapsulation keys of ML-KEM are in `tests/mlkem`.

mod common;

const PROGRAM: &str = r#"use std.base64
use std.crypto
use std.env
use std.tls

fn nibble(c: Int) -> Int {
    if c <= 57 { c - 48 } else { c - 87 }
}

fn unhex(s: Str) -> List[Int] {
    var out: List[Int] = []
    var i = 0
    while i < s.byte_len() {
        out.push(nibble(s.byte_at(i)) * 16 + nibble(s.byte_at(i + 1)))
        i += 2
    }
    out
}

const N256 = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551"
const N384 = "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973"

// The key of the case `kind` for a curve whose keys have `size` bytes and whose order is `n` (its last byte is above 0).
fn key(kind: Str, size: Int, n: List[Int]) -> Bytes {
    var one: List[Int] = [0] * size
    one[size - 1] = 1
    var below = n[0..size]
    below[size - 1] = below[size - 1] - 1
    var above = n[0..size]
    above[size - 1] = above[size - 1] + 1
    match kind {
        "one" => Bytes.of(one)
        "below" => Bytes.of(below)
        "zero" => Bytes.of([0] * size)
        "order" => Bytes.of(n)
        "above" => Bytes.of(above)
        "ones" => Bytes.of([255] * size)
        "empty" => Bytes.of([])
        "short" => Bytes.of(one[1..size])
        // One byte too many, the value itself in range.
        "long" => Bytes.of([0] + one)
        _ => Bytes.of([1] * (80 - size))
    }
}

fn good() {
    let h = crypto.sha256("message".to_bytes())
    for c in [crypto.Curve.P256, crypto.Curve.P384] {
        let p256 = c == crypto.Curve.P256
        let size = if p256 { 32 } else { 48 }
        let n = unhex(if p256 { N256 } else { N384 })
        let g = crypto.ecdsa_public(c, key("one", size, n))
        let minus_g = crypto.ecdsa_public(c, key("below", size, n))
        // (n - 1) G = -G: the same x, another y.
        print(g.slice(0, size + 1).hex() == minus_g.slice(0, size + 1).hex())
        print(g.hex() != minus_g.hex())
        for kind in ["one", "below"] {
            let d = key(kind, size, n)
            let sig = crypto.ecdsa_sign(c, crypto.Hash.Sha256, d, h)
            print(crypto.ecdsa_verify(c, crypto.ecdsa_public(c, d), h, sig))
        }
    }
}

fn pem(label: Str, der: List[Int]) -> Str {
    "-----BEGIN {label}-----\n{base64.encode_bytes(Bytes.of(der), false)}\n-----END {label}-----\n"
}

// An `EC PRIVATE KEY` (SEC 1) of the key `d`.
fn identity(d: List[Int]) -> Str {
    let body = [2, 1, 1, 4, d.len()] + d
    match tls.identity(pem("CERTIFICATE", [48, 0]), pem("EC PRIVATE KEY", [48, body.len()] + body)) {
        ok(_) => "ok"
        err(e) => e.show()
    }
}

fn keys_of_tls() {
    let n = unhex(N256)
    print(identity(key("one", 32, n).to_list()))
    print(identity(key("below", 32, n).to_list()))
    // A key written without its leading zeros.
    print(identity([7]))
    print(identity(key("short", 32, n).to_list()))
    print(identity(key("zero", 32, n).to_list()))
    print(identity([]))
    print(identity(n))
    print(identity([255] * 32))
    print(identity([0] + key("one", 32, n).to_list()))
}

fn main() {
    let args = env.args()
    if args.len() == 0 {
        good()
        keys_of_tls()
    } else {
        let p256 = args[1] == "P256"
        let c = if p256 { crypto.Curve.P256 } else { crypto.Curve.P384 }
        let d = key(args[2], if p256 { 32 } else { 48 }, unhex(if p256 { N256 } else { N384 }))
        if args[0] == "public" {
            print(crypto.ecdsa_public(c, d).hex())
        } else {
            print(crypto.ecdsa_sign(c, crypto.Hash.Sha256, d, crypto.sha256(d)).hex())
        }
    }
}
"#;

const REFUSED: [&str; 8] = ["zero", "order", "above", "ones", "empty", "short", "long", "other"];

fn expected() -> Vec<&'static str> {
    const NOT_A_KEY: &str = r#"Cert("the key is not a P-256 key")"#;
    let mut v = vec!["true"; 8];
    v.extend(["ok", "ok", "ok", "ok", NOT_A_KEY, NOT_A_KEY, NOT_A_KEY, NOT_A_KEY, NOT_A_KEY]);
    v
}

/// Every refused case is a panic that names the function and prints nothing of the key.
fn check_refused(what: &str, run: impl Fn(&[&str]) -> (i32, String, String)) {
    for op in ["public", "sign"] {
        for curve in ["P256", "P384"] {
            for kind in &REFUSED {
                let (status, stdout, stderr) = run(&[op, curve, kind]);
                assert!(
                    status != 0 && stdout.is_empty() && stderr.contains(&format!("crypto.ecdsa_{op}: the private key")),
                    "{what} {op} {curve} {kind}: status {status}\n{stdout}{stderr}"
                );
            }
        }
    }
}

#[test]
fn a_private_key_out_of_range_is_refused_on_the_interpreter() {
    let dir = common::scratch("key-range-interp");
    std::fs::write(dir.join("k.sq"), PROGRAM).unwrap();
    let run = |args: &[&str]| {
        let mut all = vec!["run", "k.sq", "--"];
        all.extend_from_slice(args);
        let o = common::siq_in_envs(&dir, &all, &[("SIQ_RUN_INTERPRETER", "1")]);
        (o.status, o.stdout.replace("\r\n", "\n"), o.stderr)
    };
    let (status, stdout, stderr) = run(&[]);
    assert_eq!((status, stdout.lines().collect::<Vec<_>>()), (0, expected()), "{stderr}");
    check_refused("interpreter", run);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_private_key_out_of_range_is_refused_natively() {
    let exe = common::build_exe("key-range", PROGRAM, &[]).unwrap();
    let run = |args: &[&str]| {
        let o = common::run_exe(&exe, args);
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (status, stdout, stderr) = run(&[]);
    assert_eq!((status, stdout.lines().collect::<Vec<_>>()), (0, expected()), "{stderr}");
    check_refused("native", run);
}

/// `std.tls` makes its P-256 key share of a SHA-256, which is not a private key about once in 2^32: that one is hashed again. No handshake
/// can be made to draw such a hash, so the function is called in a copy of the library.
#[test]
fn a_hash_that_is_not_a_private_key_is_hashed_again_in_tls() {
    const HASHES: &str = r#"use std.crypto
use std.tls

fn main() {
    let n: List[Int] = [255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 188, 230, 250, 173, 167, 23, 158, 132, 243, 185, 202, 194, 252, 99, 37, 81]
    // One in range is itself.
    for d in [Bytes.of([7] * 32), Bytes.of(n[0..31] + [80])] {
        print(tls.p256_scalar(d).hex() == d.hex())
    }
    for d in [Bytes.of([0] * 32), Bytes.of(n), Bytes.of([255] * 32)] {
        print(tls.p256_scalar(d).hex() == crypto.sha256(d).hex())
    }
}
"#;
    let dir = common::scratch("key-range-tls");
    let std_dir = dir.join("std");
    std::fs::create_dir_all(&std_dir).unwrap();
    for e in std::fs::read_dir(common::root().join("compiler/std")).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, std_dir.join(p.file_name().unwrap())).unwrap();
    }
    let tls = std::fs::read_to_string(std_dir.join("tls.sq")).unwrap();
    assert_eq!(tls.matches("\nfn p256_scalar(").count(), 1);
    std::fs::write(std_dir.join("tls.sq"), tls.replace("\nfn p256_scalar(", "\npub fn p256_scalar(")).unwrap();
    std::fs::write(dir.join("h.sq"), HASHES).unwrap();
    let o = common::siq_in_envs(&dir, &["run", "h.sq", "--std", "std"], &[("SIQ_RUN_INTERPRETER", "1")]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, "true\n".repeat(5)), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
