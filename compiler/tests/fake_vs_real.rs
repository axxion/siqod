//! 9.548: the fakes of the library against the world they stand for. `fake_vs_real/` is one program of small operations: the file system (`fs.memory()` against a
//! directory of the disk), the network (`net.fake` against sockets on loopback) and time (`time.fixed` against the real clock with short sleeps). Every row is
//! run twice and the runner prints `NAME, real, fake, same|DIFF`. A pair that differs is fixed in the fake or pinned in `expected_differences.txt` with its reason
//! (a host limit, a documented simplification, a gap); the test fails for a difference that is not pinned and for a pin that no difference matches (but for `macos?`). Rows print a
//! property (the variant of an error, the number of bytes that arrived), never a path, an address or the segments the real stack used. The mutants are damaged
//! copies of the library (`compiler/std`): each must turn a row of the table red.

mod common;

use std::path::{Path, PathBuf};

fn pkg() -> PathBuf {
    common::root().join("compiler/tests/fake_vs_real")
}

struct Row {
    name: String,
    real: String,
    fake: String,
    same: bool,
}

fn run_table(std_dir: Option<&Path>) -> Vec<Row> {
    let sd = std_dir.map(|d| d.to_string_lossy().to_string());
    let mut args = vec!["run", "."];
    if let Some(d) = &sd {
        args.push("--std");
        args.push(d);
    }
    let o = common::siq_in(&pkg(), &args);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let mut rows = vec![];
    for l in o.stdout.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        assert_eq!(c.len(), 4, "a row of four cells: {l}");
        rows.push(Row { name: c[0].to_string(), real: c[1].to_string(), fake: c[2].to_string(), same: c[3] == "same" });
    }
    rows
}

fn host() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else {
        "unix"
    }
}

/// The pins that hold on this host: (row or prefix, reason, whether a difference must match it). `macos` is a pin of macOS alone;
/// `macos?` is one of a row that differs in some runs there and not in others, so it is never stale.
fn pins() -> Vec<(String, String, bool)> {
    let text = std::fs::read_to_string(pkg().join("expected_differences.txt")).unwrap();
    let mut out = vec![];
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let c: Vec<&str> = l.split('\t').collect();
        assert_eq!(c.len(), 3, "a pin of three cells (host, row, reason): {l}");
        assert!(["any", "windows", "unix", "macos", "macos?"].contains(&c[0]), "{l}");
        assert!(c[2].len() > 20, "a pin has a reason: {l}");
        if c[0] == "any" || c[0] == host() || (cfg!(target_os = "macos") && c[0].starts_with("macos")) {
            out.push((c[1].to_string(), c[2].to_string(), c[0] != "macos?"));
        }
    }
    out
}

fn pinned(pin: &str, name: &str) -> bool {
    match pin.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pin == name,
    }
}

#[test]
fn every_pair_of_the_table_is_equal_or_pinned_with_its_reason() {
    let rows = run_table(None);
    let pins = pins();
    let differing: Vec<&Row> = rows.iter().filter(|r| !r.same).collect();
    for r in &differing {
        assert!(pins.iter().any(|p| pinned(&p.0, &r.name)), "the row `{}` differs and is not pinned: real `{}`, fake `{}`", r.name, r.real, r.fake);
    }
    for p in pins.iter().filter(|p| p.2) {
        assert!(differing.iter().any(|r| pinned(&p.0, &r.name)), "the pin `{}` matches no difference any more (a stale pin)", p.0);
    }
    let names: std::collections::BTreeSet<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names.len(), rows.len(), "a row name is used twice");
    // The three areas are there, with a floor on the size of the table.
    for area in ["fs.", "net.", "time."] {
        assert!(rows.iter().filter(|r| r.name.starts_with(area)).count() >= 12, "{area}");
    }
    assert!(rows.len() >= 140, "{} rows", rows.len());
    eprintln!("fake_vs_real on {}: {} rows, {} equal, {} pinned", host(), rows.len(), rows.len() - differing.len(), differing.len());
}

fn copy_std(to: &Path) {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let p = e.unwrap().path();
            let t = to.join(p.file_name().unwrap());
            if p.is_dir() {
                copy(&p, &t);
            } else {
                std::fs::copy(&p, &t).unwrap();
            }
        }
    }
    copy(&common::root().join("compiler/std"), to);
}

/// A damaged copy of the library: `(file, old text, new text)`, the texts with `\n` line ends. The names of the rows that differ and did not before.
fn mutant_reds(what: &str, baseline: &[Row], edits: &[(&str, &str, &str)]) -> Vec<String> {
    let dir = common::scratch("fake-vs-real-mutant");
    let std = dir.join("std");
    copy_std(&std);
    for (file, old, new) in edits {
        let path = std.join(file);
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert_eq!(text.matches(old).count(), 1, "the mutant text is not in {file} exactly once: {old}");
        std::fs::write(&path, text.replace(old, new)).unwrap();
    }
    eprintln!("mutant: {what}");
    let rows = run_table(Some(&std));
    let was: std::collections::BTreeSet<&str> = baseline.iter().filter(|r| !r.same).map(|r| r.name.as_str()).collect();
    rows.iter().filter(|r| !r.same && !was.contains(r.name.as_str())).map(|r| r.name.clone()).collect()
}

#[test]
fn a_damaged_fake_turns_a_row_red() {
    let baseline = run_table(None);
    // (area, the row that must turn red, the damage)
    let mutants: Vec<(&str, &str, Vec<(&str, &str, &str)>)> = vec![
        ("fs: create_dir stops refusing a file", "fs.create_dir_over_a_file", vec![("fs.sq", "if m.files.contains(name){\nfs.put(own m)\nreturn err(fs.Err.Exists(path))\n}\nif fs.long_name(name){", "if fs.long_name(name){")]),
        ("fs: a write is cut short and the file is not what was written", "fs.write_at_past_the_end_fills_zeros", vec![("fs.sq", "let end=a+cut.len()\nvar buf:Buf[U8]=old.to_buf()", "let end=a+cut.len()\nvar buf:Buf[U8]=old.to_buf()\nif a>olen{\ncut=Bytes.of([])\n}")]),
        ("net: a write after a shutdown goes through", "net.write_after_shutdown", vec![("net.sq", "if p.shut or f.conns[q].closed{", "if f.conns[q].closed{")]),
        ("net: a read on a closed end is not refused", "net.read_after_local_close", vec![("net.sq", "if p.route<0{\nif p.closed{\nnet.put(own f)\nreturn err(net.Err.Other(9))\n}", "if p.route<0{\nif false{\nnet.put(own f)\nreturn err(net.Err.Other(9))\n}")]),
        ("net: the end of the stream is not reported", "net.read_after_the_peer_closed", vec![("net.sq", "if p.eof{\nnet.put(own f)\nreturn ok(Bytes.of([]))\n}", "if p.eof and false{\nnet.put(own f)\nreturn ok(Bytes.of([]))\n}")]),
        ("net: the loopback families are one host", "net.loopback_listener_does_not_take_the_ipv6_loopback", vec![("net.sq", "if a==b{\nreturn true\n}\nif a==\"\"or a==\"0.0.0.0\"{", "if a==b or(a==\"127.0.0.1\"and b==\"::1\"){\nreturn true\n}\nif a==\"\"or a==\"0.0.0.0\"{")]),
        ("net: connect_any does not look at the fake", "net.connect_any_reaches_the_listener", vec![("net.sq", "if net.sys_fake()!=0{\n// A network for tests answers each address", "if false{\n// A network for tests answers each address")]),
        ("net: a datagram arrives twice with no fault turned on", "net.udp_one_datagram_is_delivered_once", vec![("net.sq", "let copies=if sim.chance(12){2}else{1}", "let copies=if sim.chance(12){2}else{2}")]),
        ("time: a sleep does not move the clock", "time.sleep_30_ms_lasts_at_least_30_ms", vec![("time.sq", "if time.sys_fake()!=0{\ntime.advance(d.nanos)\n}", "if time.sys_fake()!=0{\ntime.advance(0)\n}")]),
    ];
    for (what, row, edits) in mutants {
        let red = mutant_reds(what, &baseline, &edits);
        assert!(red.iter().any(|r| r == row), "the mutant `{what}` did not turn `{row}` red (red: {red:?})");
    }
}

fn run_source(tag: &str, src: &str) -> (common::Out, PathBuf) {
    let dir = common::scratch(tag);
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::write(dir.join("work/p.sq"), src).unwrap();
    (common::siq_in(&dir.join("work"), &["run", "p.sq"]), dir)
}

/// 9.749 (finding 5 of the fifth review): the fake's `listen` takes the connections the system would. The wildcard takes the machine's own loopback addresses and no
/// name (`attacker.example` was `WILD_OK`), the families are apart (`127.0.0.1` did not refuse `::1`), `localhost` is `127.0.0.1` as `net.resolve` says, `::` takes both.
#[test]
fn a_fake_listener_takes_the_names_a_real_one_would() {
    let src = r#"use std.net
fn reach(at:Str,to:Str)->Bool!net{
    match net.listen(at,0){
        ok(l)=>{
            let ok_=net.connect_within(to,l.port(),0).is_ok()
            l.close()
            ok_
        }
        err(_)=>false
    }
}
fn main(){
    with net=net.fake([]){
        print("wild-foreign {reach("0.0.0.0","attacker.example")}")
        print("empty-foreign {reach("","attacker.example")}")
        print("wild-foreign-ip {reach("0.0.0.0","10.1.2.3")}")
        print("wild-loopback {reach("0.0.0.0","127.0.0.1")}")
        print("wild-localhost {reach("0.0.0.0","localhost")}")
        print("wild-other-loopback {reach("0.0.0.0","127.0.0.7")}")
        print("empty-loopback {reach("","127.0.0.1")}")
        print("v4-v6 {reach("127.0.0.1","::1")}")
        print("v6-v4 {reach("::1","127.0.0.1")}")
        print("v6-localhost {reach("::1","localhost")}")
        print("v6-v6 {reach("::1","::1")}")
        print("localhost-v4 {reach("localhost","127.0.0.1")}")
        print("v4-localhost {reach("127.0.0.1","localhost")}")
        print("v4-other-loopback {reach("127.0.0.1","127.0.0.2")}")
        print("dual-v6 {reach("::","::1")}")
        print("dual-v4 {reach("::","127.0.0.1")}")
        print("dual-foreign {reach("::","attacker.example")}")
    }
}
"#;
    let (o, _dir) = run_source("fake-listener-names", src);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let want = "wild-foreign false\nempty-foreign false\nwild-foreign-ip false\nwild-loopback true\nwild-localhost true\nwild-other-loopback true\nempty-loopback true\nv4-v6 false\nv6-v4 false\nv6-localhost false\nv6-v6 true\nlocalhost-v4 true\nv4-localhost true\nv4-other-loopback false\ndual-v6 true\ndual-v4 true\ndual-foreign false\n";
    assert_eq!(o.stdout, want);
}

/// 9.749 (finding 1): `net.connect_any` and the addresses of a name are answered by the fake like `connect`: a real listener of this process sees no connection.
#[test]
fn connect_any_inside_net_fake_opens_no_real_socket() {
    let real = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    real.set_nonblocking(true).unwrap();
    let port = real.local_addr().unwrap().port();
    let src = format!(
        "use std.net\nfn main(){{\n    with net=net.fake([(\"127.0.0.1:{port}\",|_q:Str|->Str{{\"pong\"}})]){{\n        let a=net.connect_any([\"127.0.0.1\"],{port},2000)\n        print(\"route {{a.is_ok()}}\")\n        let b=net.connect_any([\"10.9.9.9\",\"127.0.0.1\"],{port},2000)\n        print(\"second {{b.is_ok()}}\")\n    }}\n    with net=net.fake([]){{\n        let c=net.connect_any([\"127.0.0.1\"],{port},2000)\n        print(\"none {{c.is_err()}}\")\n        let d=net.connect_any([],{port},2000)\n        print(\"empty {{d.is_err()}}\")\n        let e=net.connect_within(\"127.0.0.1\",{port},2000)\n        print(\"within {{e.is_err()}}\")\n    }}\n}}\n"
    );
    let (o, _dir) = run_source("fake-connect-any", &src);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout, "route true\nsecond true\nnone true\nempty true\nwithin true\n");
    match real.accept() {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        other => panic!("the program reached the real listener: {other:?}"),
    }
    // and the effect stays what the fake discharges: no `net` for main
    let dir = common::scratch("fake-connect-any-effects");
    std::fs::write(dir.join("p.sq"), "use std.net\nfn main(){\n    with net=net.fake([]){\n        let _c=net.connect_any([\"127.0.0.1\"],9,100)\n    }\n}\n").unwrap();
    let e = common::siq_in(&dir, &["check", "--effects", "p.sq"]);
    assert_eq!(e.stdout.trim(), "main: none", "{}{}", e.stdout, e.stderr);
}

/// 9.749 (findings 2 and 6): the memory file system is a closed tree. `..` never leaves it, so `export` writes under its directory and nowhere else; a name that is not the same under
/// every system is refused by `export` before anything is written; and `//`, `.` and `..` read as text, as the system reads them for a directory that exists.
#[test]
fn a_memory_file_system_stays_inside_the_directory_it_is_exported_to() {
    let src = r#"use std.fs
fn main(){
    let m=fs.memory().file("../escape.txt","one").file("a//b/./c.txt","two").file("/abs/../../top.txt","three").file("x/../y.txt","four")
    let r=m.export("exp")
    print("export {r.is_ok()}")
    for p in ["exp/escape.txt","exp/a/b/c.txt","exp/top.txt","exp/y.txt","escape.txt","../escape.txt","top.txt","../top.txt","exp/x"]{
        print("{p} {fs.exists(p)}")
    }
    for bad in ["..\\..\\bad.txt","d\\e.txt","c:evil.txt","a/b:c.txt","NUL","ok/con.txt","a/b./c.txt"]{
        let r2=fs.memory().file("fine.txt","1").file(bad,"x").export("exp2")
        print("refused {bad} {r2.is_err()} {fs.exists("exp2")}")
    }
    let inside=fs.memory()
    with fs=inside{
        let _a=fs.write_text("d//x.txt","b")
        let _b=fs.write_text("../up.txt","u")
        let _c=fs.write_text("p/q/../r.txt","r")
        print("read {fs.read_text("d/x.txt").unwrap_or("MISSING")} {fs.read_text("up.txt").unwrap_or("MISSING")} {fs.read_text("p/r.txt").unwrap_or("MISSING")} {fs.read_text("./d/./x.txt").unwrap_or("MISSING")}")
        print("exists {fs.exists("d/")} {fs.exists("d/.")} {fs.exists("a/..")}")
    }
}
"#;
    let (o, dir) = run_source("memory-export", src);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let want = "export true\nexp/escape.txt true\nexp/a/b/c.txt true\nexp/top.txt true\nexp/y.txt true\nescape.txt false\n../escape.txt false\ntop.txt false\n../top.txt false\nexp/x false\nrefused ..\\..\\bad.txt true false\nrefused d\\e.txt true false\nrefused c:evil.txt true false\nrefused a/b:c.txt true false\nrefused NUL true false\nrefused ok/con.txt true false\nrefused a/b./c.txt true false\nread b u r b\nexists true true true\n";
    assert_eq!(o.stdout, want);
    // nothing outside `work/exp` was made, whatever the names said
    let mut seen: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    seen.sort();
    assert_eq!(seen, ["work"], "{seen:?}");
    let mut inside: Vec<String> = std::fs::read_dir(dir.join("work")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    inside.sort();
    assert_eq!(inside, ["exp", "p.sq"], "{inside:?}");
}
