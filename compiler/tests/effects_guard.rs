//! 9.792: the search for a function that reaches a primitive no replacement answers is made only where a `with` block could discharge an effect. What
//! is charged inside and outside such a block stays as before: these programs have the same effects whether the search runs or not.

mod common;

fn effects(tag: &str, src: &str) -> String {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["check", "m.sq", "--effects"]);
    assert!(o.status == 0, "{}{}", o.stdout, o.stderr);
    o.stdout
}

const HANDSHAKE: &str = "use std.net\nuse std.tls\n\nfn handshake() -> Int {\n    let _r = tls.connect_with(\"localhost\", 1, tls.options())\n    1\n}\n";

#[test]
fn a_function_that_reaches_the_real_system_is_charged_outside_and_inside_a_with_block() {
    let outside = format!("{HANDSHAKE}\nfn main() {{\n    let _a = handshake()\n}}\n");
    let inside = format!("{HANDSHAKE}\nfn main() {{\n    with net = net.fake([]) {{\n        let _a = handshake()\n    }}\n}}\n");
    for (tag, src) in [("guard-outside", outside), ("guard-inside", inside)] {
        let out = effects(tag, &src);
        assert!(out.lines().any(|l| l.starts_with("main:") && l.contains("net")), "{tag}: {out}");
    }
}

#[test]
fn a_replaced_effect_is_discharged_inside_a_with_block_only() {
    // The same private function called inside the block and outside it: `main` performs `!fs` only for the second.
    let read = "use std.fs\n\nfn read() -> Bool {\n    fs.exists(\"x\")\n}\n\nfn main() {\n";
    let faked = format!("{read}    with fs = fs.memory() {{\n        let _a = read()\n    }}\n}}\n");
    let real = format!("{read}    let _a = read()\n}}\n");
    let out = effects("guard-faked", &faked);
    assert!(!out.lines().any(|l| l.starts_with("main:") && l.contains("fs")), "{out}");
    let out = effects("guard-real", &real);
    assert!(out.lines().any(|l| l.starts_with("main:") && l.contains("fs")), "{out}");
}
