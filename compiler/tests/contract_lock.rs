//! `siq semver --contracts OLD NEW`: what two versions of a package promise. A guarantee that got weaker, a new `requires` and
//! new `unsafe` or `extern` end with status 1; a version that cannot be read with status 2.

mod common;

use std::path::PathBuf;

fn package(dir: &std::path::Path, name: &str, source: &str) -> PathBuf {
    let root = dir.join(name);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("siq.toml"), "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(root.join("src/main.sq"), source).unwrap();
    root
}

const BASE: &str = "/// r\npub struct R {\n    lo: Int\n    hi: Int\n    invariant lo <= hi\n}\n/// a\npub fn a(x: Int, y: Int) -> Int\n    requires x > 0 and y > 0\n    ensures |r| r >= x\n{\n    x + y\n}\nfn helper(n: Int) -> Int\n    requires n > 0\n{\n    n\n}\nfn main() {}\n";

/// The status and the text of the comparison of `BASE` with `BASE` edited by `from` -> `to`.
fn changed(dir: &std::path::Path, name: &str, from: &str, to: &str) -> (i32, String) {
    assert!(BASE.contains(from), "{from}");
    let old = package(dir, "old", BASE);
    let new = package(dir, name, &BASE.replacen(from, to, 1));
    let o = common::siq_in(dir, &["semver", "--contracts", old.to_str().unwrap(), new.to_str().unwrap()]);
    (o.status, o.stdout + &o.stderr)
}

#[test]
fn every_change_of_a_guarantee_is_reported_with_its_status() {
    let dir = common::scratch("contract-lock");
    let cases = [
        ("same", "x + y", "x + y", 0, "0 weakened or breaking, 0 other"),
        ("renamed", "pub fn a(x: Int, y: Int) -> Int\n    requires x > 0 and y > 0\n    ensures |r| r >= x\n{\n    x + y", "pub fn a(p: Int, q: Int) -> Int\n    requires p > 0 // one\n    requires q > 0\n    ensures |s| s >= p\n{\n    p + q", 0, "0 weakened or breaking, 0 other"),
        ("ensures-gone", "    ensures |r| r >= x\n", "", 1, "fn a: `ensures |r| r >= x` removed"),
        ("ensures-new", "    ensures |r| r >= x\n", "    ensures |r| r >= x\n    ensures |r| r >= y\n", 0, "note: main: fn a: `ensures |r| r >= y` added"),
        ("requires-gone", "x > 0 and y > 0", "x > 0", 1, "`requires y > 0` removed: the protection it gave is gone"),
        ("requires-new", "x > 0 and y > 0", "x > 0 and y > 0 and x < 9", 1, "`requires x < 9` added: callers"),
        ("changed", "invariant lo <= hi", "invariant lo < hi", 1, "`invariant` changed from `lo <= hi` to `lo < hi`"),
        ("unsafe", "    x + y\n", "    unsafe {\n    }\n    x + y\n", 1, "fn a: new `unsafe` block"),
        ("extern", "fn main() {}\n", "fn main() {}\nextern \"c\" {\n    fn abs(x: Int) -> Int !ffi\n}\n", 1, "extern abs: new `extern`"),
        ("public-gone", "pub fn a(", "pub fn b(", 1, "fn a: public and gone"),
        ("private-gone", "fn helper(", "fn other(", 0, "fn helper: private and gone"),
        ("new-function", "fn main() {}\n", "fn main() {}\nfn z(n: Int) -> Int\n    requires n > 0\n{\n    n\n}\n", 0, "fn z: `requires n > 0` added"),
        ("or-clauses", "requires x > 0 and y > 0", "requires x > 0\n    requires y > 0", 0, "0 weakened or breaking, 0 other"),
        ("broken", "fn main() {}", "fn main( {}", 2, "does not parse"),
    ];
    for (name, from, to, status, text) in cases {
        let (got, out) = changed(&dir, name, from, to);
        assert!(got == status && out.contains(text), "{name}: status {got}, wanted {status} and `{text}`:\n{out}");
    }
    let o = common::siq_in(&dir, &["semver", "--contracts", "nowhere"]);
    assert!(o.status == 2 && o.stderr.contains("no `siq.toml`"), "{}{}", o.stdout, o.stderr);
}
