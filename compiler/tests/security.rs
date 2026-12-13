//! The security fixes of the book audit (9.286 to 9.292): each test is the replay of a reproduced failure and failed
//! before its fix. The programs are in `tests/security/`.

mod common;

fn program(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/security").join(name)).unwrap().replace("\r\n", "\n")
}

/// Runs the case `case` of `crypto_contracts.sq` on the interpreter and natively: the same answer both times.
fn crypto_case(case: &str) -> Result<String, String> {
    common::interp_named("crypto_contracts.sq", &program("crypto_contracts.sq"), &[case], &[])
}

/// 9.289: a misused primitive fails loudly. Before the change a 5-byte AES key, a 16-byte GCM nonce, an 8-byte ChaCha20
/// nonce, a 31-byte X25519 scalar and an HKDF length of 8,161 bytes all gave an answer (or an index error from inside the
/// cipher); now each is a panic that names the range, and the valid calls and the published vectors are unchanged.
#[test]
fn crypto_contracts_refuse_misuse() {
    let refused = [
        ("aead_short_key", "crypto.aead: the key has 5 bytes, Aes128Gcm takes 16"),
        ("aead_long_key", "crypto.aead: the key has 33 bytes, Aes256Gcm takes 32"),
        ("aead_chacha_key", "crypto.aead: the key has 31 bytes, ChaCha20Poly1305 takes 32"),
        ("seal_nonce16", "crypto.Aead.seal: the nonce has 16 bytes, not 12"),
        ("seal_nonce8", "crypto.Aead.seal: the nonce has 8 bytes, not 12"),
        ("seal_nonce0", "crypto.Aead.seal: the nonce has 0 bytes, not 12"),
        ("open_nonce13", "crypto.Aead.open: the nonce has 13 bytes, not 12"),
        ("chacha_key", "crypto.chacha20: the key has 16 bytes, not 32"),
        ("chacha_nonce", "crypto.chacha20: the nonce has 8 bytes, not 12"),
        ("chacha_counter_neg", "crypto.chacha20: the counter is 0 to 2^32 - 1 and the blocks must not pass 2^32"),
        ("chacha_counter_big", "crypto.chacha20: the counter is 0 to 2^32 - 1 and the blocks must not pass 2^32"),
        ("chacha_counter_wrap", "crypto.chacha20: the counter is 0 to 2^32 - 1 and the blocks must not pass 2^32"),
        ("x25519_short_scalar", "crypto.x25519: the scalar has 31 bytes, not 32"),
        ("x25519_short_point", "crypto.x25519: the point has 5 bytes, not 32"),
        ("x25519_empty_point", "crypto.x25519: the point has 0 bytes, not 32"),
        ("x25519_base_short", "crypto.x25519: the scalar has 16 bytes, not 32"),
        ("ed25519_public_short", "crypto.ed25519_public: the seed has 31 bytes, not 32"),
        ("ed25519_public_long", "crypto.ed25519_public: the seed has 33 bytes, not 32"),
        ("ed25519_sign_short", "crypto.ed25519_sign: the seed has 16 bytes, not 32"),
        ("ed25519_sign_empty", "crypto.ed25519_sign: the seed has 0 bytes, not 32"),
        ("hkdf_over", "crypto.hkdf_expand: the length is 0 to 8160 bytes (255 digests), not 8161"),
        ("hkdf_over_sha512", "crypto.hkdf_expand: the length is 0 to 16320 bytes (255 digests), not 16321"),
        ("hkdf_negative", "crypto.hkdf_expand: the length is 0 to 8160 bytes (255 digests), not -1"),
    ];
    for (case, message) in refused {
        match crypto_case(case) {
            Err(m) => assert!(m.contains(message), "{case}: {m}"),
            Ok(out) => panic!("{case} was accepted: {out}"),
        }
    }
    let out = crypto_case("vectors").unwrap();
    let want = "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691\n\
        true\n\
        c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552\n\
        3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865\n\
        8160 3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865\n\
        0\n\
        16320\n\
        19 true 68719476704\n\
        19 true 68719476704\n\
        19 true 274877906880\n\
        64\n";
    assert_eq!(out.replace("\r\n", "\n"), want);
    assert_eq!(crypto_case("chacha_counter_last").unwrap().trim(), "64");
    // 9.171: a verification of anything of another size is false and never a trap.
    let out = crypto_case("ed25519_odd_lengths").unwrap();
    let want = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a\n\
        e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b\n\
        true\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\n";
    assert_eq!(out.replace("\r\n", "\n"), want);
}

/// Makes a symbolic link at `at` to `target`; `false` where the system refuses (Windows without the privilege or developer mode).
fn symlink(target: &std::path::Path, at: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, at).is_ok()
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, at).is_ok()
    }
}

/// Runs `atomic_write.sq` on `dir` on the interpreter and as a native program, each on a fresh directory made by `setup`,
/// and checks what is left in it.
fn write_atomic_both(dir: &std::path::Path, setup: &dyn Fn(&std::path::Path), verify: &dyn Fn(&std::path::Path, &str)) {
    let src = program("atomic_write.sq");
    let exe = common::build_exe("atomic_write", &src, &[]).unwrap_or_else(|e| panic!("{e}"));
    for native in [false, true] {
        let kind = if native { "native" } else { "interpreter" };
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        setup(dir);
        let d = dir.to_string_lossy().replace('\\', "/");
        let answer = if native {
            common::text(&common::run_exe(&exe, &[&d]).stdout)
        } else {
            common::interp_named("atomic_write.sq", &src, &[&d], &[]).unwrap()
        };
        assert_eq!(answer.trim(), "ok", "{kind}");
        assert_eq!(std::fs::read_to_string(dir.join("data")).unwrap(), "new", "{kind}: data");
        // Every name that is not `data` is what the test planted; no temporary file of the writer is left.
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        names.sort();
        for n in &names {
            assert!(["data", "data.tmp", "victim"].contains(&n.as_str()), "{kind}: a stray file {n} in {names:?}");
        }
        verify(dir, kind);
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// 9.290: a symbolic link planted at the old temporary name `data.tmp` (to an existing file, or dangling) was followed: the
/// bytes went into the victim and the link itself was renamed to `data`. Now the temporary file is a new name made with an
/// exclusive create, so the planted names are not touched and `data` is a regular file with the new bytes.
#[test]
fn write_atomic_ignores_planted_links() {
    let base = common::scratch("atomic-links");
    let dir = base.join("d");
    let probe = base.join("probe");
    if !symlink(std::path::Path::new("x"), &probe) {
        eprintln!("skipped: this system does not let the test make a symbolic link (Windows needs the privilege or developer mode)");
        return;
    }
    let _ = std::fs::remove_file(&probe);
    // A link to a file that exists.
    write_atomic_both(
        &dir,
        &|d| {
            std::fs::write(d.join("victim"), "old").unwrap();
            assert!(symlink(&d.join("victim"), &d.join("data.tmp")));
        },
        &|d, kind| {
            assert_eq!(std::fs::read_to_string(d.join("victim")).unwrap(), "old", "{kind}: the victim was written through the link");
            assert!(std::fs::symlink_metadata(d.join("data.tmp")).unwrap().file_type().is_symlink(), "{kind}: the planted link was moved");
            assert!(!std::fs::symlink_metadata(d.join("data")).unwrap().file_type().is_symlink(), "{kind}: data is the link");
        },
    );
    // A dangling link: its target must not be created.
    write_atomic_both(
        &dir,
        &|d| {
            assert!(symlink(&d.join("victim"), &d.join("data.tmp")));
        },
        &|d, kind| {
            assert!(!d.join("victim").exists(), "{kind}: the dangling link was followed and its target created");
            assert!(std::fs::symlink_metadata(d.join("data.tmp")).unwrap().file_type().is_symlink(), "{kind}: the planted link was moved");
        },
    );
    // An existing `data` is replaced and leaves no temporary file.
    write_atomic_both(&dir, &|d| std::fs::write(d.join("data"), "before").unwrap(), &|_, _| {});
    let _ = std::fs::remove_dir_all(&base);
}

/// Permission bits of `write_atomic` (Linux and macOS; Windows has none): a new file gets 0644 whatever the umask says (the
/// temporary file was 0666 less the umask, so under umask 002 a file written for a secret was group-writable), a file that is
/// there keeps its bits (0600 stays 0600, 0640 stays 0640), and no temporary file is left.
#[cfg(unix)]
#[test]
fn write_atomic_sets_the_mode_of_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let src = program("atomic_write.sq");
    let exe = common::build_exe("atomic_write", &src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let dir = common::scratch("atomic-mode");
    let run = |umask: &str| {
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("umask {umask}; exec \"$0\" \"$@\""), &exe.to_string_lossy(), &dir.to_string_lossy()])
            .output()
            .unwrap();
        assert_eq!(common::text(&out.stdout).trim(), "ok", "umask {umask}: {}", String::from_utf8_lossy(&out.stderr));
    };
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    for (umask, existing, want) in [("002", None, 0o644), ("077", None, 0o644), ("002", Some(0o600), 0o600), ("002", Some(0o640), 0o640), ("077", Some(0o664), 0o664)] {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(m) = existing {
            std::fs::write(dir.join("data"), "old").unwrap();
            std::fs::set_permissions(dir.join("data"), std::fs::Permissions::from_mode(m)).unwrap();
        }
        run(umask);
        assert_eq!(std::fs::read_to_string(dir.join("data")).unwrap(), "new");
        assert_eq!(mode(&dir.join("data")), want, "umask {umask}, existing {existing:?}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "a temporary file is left");
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// Runs a program of `tests/security` on the interpreter and as a native executable: the same output both times.
fn both(name: &str) -> String {
    let src = program(name);
    let i = common::interp_named(name, &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let exe = common::build_exe(&name.replace(".sq", ""), &src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let n = common::text(&common::run_exe(&exe, &[]).stdout);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(i.replace("\r\n", "\n"), n.replace("\r\n", "\n"), "{name}: the interpreter and the native program differ");
    n.replace("\r\n", "\n")
}

/// 9.286: `url.parse` refuses control bytes, space and a backslash in the authority; forty rows of ordinary and hostile URLs.
#[test]
fn url_parse_is_strict_about_control_bytes_and_authority() {
    assert_eq!(both("url_table.sq"), "rows 40\nbad 0\n");
}

/// 9.286: a header with CR LF, NUL or a bad name is a 500 on the server (HTTP/1.1 and HTTP/2) and an `Err` on the client, a
/// `Content-Length` and a `Connection` of a handler are not written twice, and a URL with CR LF never reaches the wire.
#[test]
fn http_refuses_injection_on_both_sides() {
    let want = "h2 plain 200\n\
        h2 injected 500\n\
        split HTTP/1.1 500 Internal Server Error injected=false value=false\n\
        badname HTTP/1.1 500 Internal Server Error\n\
        nul HTTP/1.1 500 Internal Server Error\n\
        length HTTP/1.1 200 OK lines=1 right=true\n\
        connection lines=1\n\
        te HTTP/1.1 500 Internal Server Error\n\
        plain HTTP/1.1 200 OK city=true\n\
        url url\n\
        method bad\n\
        header bad\n\
        name bad\n\
        h2 url url\n\
        h2 header bad\n";
    assert_eq!(both("http_inject.sq"), want);
}

/// 9.292: a child started with `proc.run` does not keep the listening socket of its parent. A native build with four threads
/// listens, starts a child that runs for a second or more in a task, closes the listener, waits and connects: before the fix
/// the connection was accepted on Windows (the child held the socket); now it is refused. Two children started together, each
/// read to its end, finish. On Unix the child has no descriptor of the parent that is new since the listener (`ls` opens one of its own).
#[test]
fn a_child_does_not_inherit_the_sockets_of_its_parent() {
    let src = program("handle_leak.sq");
    let exe = common::build_exe("handle_leak", &src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let long: &[&str] = if cfg!(windows) { &["ping", "-n", "4", "127.0.0.1"] } else { &["sleep", "2"] };
    let run = |mode: &str, extra: &[&str]| {
        let mut args = vec![mode];
        args.extend_from_slice(extra);
        let o = common::run_exe_env(&exe, &args, &[("SIQ_THREADS", std::ffi::OsStr::new("4"))]);
        common::text(&o.stdout).replace("\r\n", "\n")
    };
    let out = run("listener", long);
    assert!(out.lines().any(|l| l == "refused") && !out.contains("accepted"), "the child kept the listening socket:\n{out}");
    let out = run("pipes", long);
    assert!(out.contains("quick 0 within3s=true") && out.contains("long 0"), "{out}");
    if cfg!(unix) {
        let out = run("fds", &["x"]);
        let extras: i32 = out.trim().strip_prefix("extras ").and_then(|n| n.parse().ok()).unwrap_or(99);
        assert!(extras <= 1, "the child has descriptors the parent did not have before it listened: {out}");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
