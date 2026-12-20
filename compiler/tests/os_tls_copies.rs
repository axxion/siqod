//! SiqodOS has two copies of the HTTP and X.509 code: `os/libs/net_stack/src/http_tls.sq` (a package, with host tests) and the Ring 3
//! program `os/user/httpget.sq` (a single file that cannot import a package). Both carry the same certificate fixtures and the same
//! assertions on them (the chain verifier of finding T12-02, the chunked decoder of T12-03). This test fails when the fixtures drift
//! apart, so the two sets of tests keep checking the same bytes; the tests themselves run with `siq test` on both.

mod common;

fn read(rel: &str) -> String {
    let p = common::root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// `(name, hex)` of every `if name=="..."{ return <fn>("hex") }` of the fixture function.
fn fixtures(src: &str, hex_fn: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let needle = format!("{{\nreturn {hex_fn}(\"");
    let mut from = 0;
    while let Some(i) = src[from..].find(&needle) {
        let at = from + i;
        let head = &src[..at];
        let name_end = head.rfind("\"").expect("name quote");
        let name_start = head[..name_end].rfind("\"").expect("name quote") + 1;
        let name = head[name_start..name_end].to_string();
        let rest = &src[at + needle.len()..];
        let end = rest.find('"').expect("hex end");
        out.push((name, rest[..end].to_string()));
        from = at + needle.len() + end;
    }
    out
}

#[test]
fn the_certificate_fixtures_of_both_copies_are_the_same_bytes() {
    let lib = fixtures(&read("os/libs/net_stack/src/tls_fixtures.sq"), "hex_to_bytes");
    let user = fixtures(&read("os/user/httpget.sq"), "fx_hex_to_bytes");
    assert!(lib.len() >= 18, "the fixtures of net_stack were not found: {}", lib.len());
    assert_eq!(lib, user, "os/user/httpget.sq and os/libs/net_stack/src/tls_fixtures.sq must carry the same certificates");
    for (name, hex) in &lib {
        assert!(hex.len() % 2 == 0 && hex.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{name} is not lower case hex");
    }
}

#[test]
fn both_copies_have_the_same_named_tests_for_the_review_findings() {
    let lib = read("os/libs/net_stack/src/cert_tests.sq") + &read("os/libs/net_stack/src/http_tls.sq");
    let user = read("os/user/httpget.sq");
    for name in ["T12-02: with no trusted time the check fails closed unless insecure time is set", "T12-03: chunked sizes that overflow, run past the response or lack the CRLF are errors, never a trap"] {
        let t = format!("test\"{name}\"");
        assert!(lib.contains(&t), "net_stack lacks {name}");
        assert!(user.contains(&t), "httpget lacks {name}");
    }
}
