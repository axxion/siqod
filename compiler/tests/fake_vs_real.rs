//! 9.548: the fakes of the library against the world they stand for. `fake_vs_real/` is one program of small operations: the file system (`fs.memory()` against a
//! directory of the disk), the network (`net.fake` against sockets on loopback) and time (`time.fixed` against the real clock with short sleeps). Every row is
//! run twice and the runner prints `NAME, real, fake, same|DIFF`. A pair that differs is fixed in the fake or pinned in `expected_differences.txt` with its reason
//! (a host limit, a documented simplification, a gap); the test fails for a difference that is not pinned and for a pin that no difference matches. Rows print a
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

/// The pins that hold on this host: (row or prefix, reason).
fn pins() -> Vec<(String, String)> {
    let text = std::fs::read_to_string(pkg().join("expected_differences.txt")).unwrap();
    let mut out = vec![];
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let c: Vec<&str> = l.split('\t').collect();
        assert_eq!(c.len(), 3, "a pin of three cells (host, row, reason): {l}");
        assert!(["any", "windows", "unix"].contains(&c[0]), "{l}");
        assert!(c[2].len() > 20, "a pin has a reason: {l}");
        if c[0] == "any" || c[0] == host() {
            out.push((c[1].to_string(), c[2].to_string()));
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
    for p in &pins {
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
        ("time: a sleep does not move the clock", "time.sleep_30_ms_lasts_at_least_30_ms", vec![("time.sq", "if time.sys_fake()!=0{\ntime.advance(d.nanos)\n}", "if time.sys_fake()!=0{\ntime.advance(0)\n}")]),
    ];
    for (what, row, edits) in mutants {
        let red = mutant_reds(what, &baseline, &edits);
        assert!(red.iter().any(|r| r == row), "the mutant `{what}` did not turn `{row}` red (red: {red:?})");
    }
}
