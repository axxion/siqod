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

/// What `std.http` opens and closes under `net.fake` is of that network, so a request there needs no `!net`; the program's own `close` of a
/// connection it may have made on the system's network is charged as before, inside the block too.
#[test]
fn a_request_to_a_fake_host_needs_no_net_and_an_explicit_close_does() {
    let head = "use std.http\nuse std.net\n\nfn main() {\n    with net = net.fake([(\"a.test:80\", |_q| \"HTTP/1.1 200 OK\\r\\nContent-Length: 2\\r\\n\\r\\nok\")]) {\n";
    for (tag, call) in [
        ("get", "print(http.get(\"http://a.test/\").unwrap().text())"),
        ("post", "print(http.post(\"http://a.test/\", \"x\").unwrap().text())"),
        ("deadline", "print(http.get_within(\"http://a.test/\", 1000).unwrap().text())"),
        ("client", "var c = http.client()\n        print(c.get(\"http://a.test/\").unwrap().text())"),
        ("send-all", "var c = http.client()\n        print(c.send_all([http.Call { method: \"GET\", url: \"http://a.test/\", headers: [], body: Bytes.of([]) }]).len())"),
    ] {
        let out = effects(&format!("guard-http-{tag}"), &format!("{head}        {call}\n    }}\n}}\n"));
        assert!(!out.lines().any(|l| l.starts_with("main:") && l.contains("net")), "{tag}: {out}");
    }
    for (tag, ty, call) in [("close-conn", "net.Conn", "c.close()"), ("close-listener", "net.Listener", "c.close()"), ("close-udp", "net.Udp", "c.close()")] {
        let dir = common::scratch(&format!("guard-{tag}"));
        std::fs::write(dir.join("m.sq"), format!("use std.net\n\npub fn quiet(c: {ty}) {{\n    with net = net.fake([]) {{\n        {call}\n    }}\n}}\n")).unwrap();
        let o = common::siq_in(&dir, &["check", "m.sq"]);
        assert!(o.status != 0 && o.stderr.contains("E0440") && o.stderr.contains("`!net`"), "{tag}: {}{}", o.stdout, o.stderr);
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
