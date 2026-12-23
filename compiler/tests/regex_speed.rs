//! Differential oracle and mutant tests for SP.1 (`std.regex` DFA step loop,
//! self-loop acceleration, end-anchor reverse scan, and bounded backtracker).
//!
//! Compiles and runs a deterministic randomized corpus against both the current
//! `std.regex` and the baseline oracle (`tests/regex_speed/regex_old.sq`) via `--std`,
//! verifying byte-for-byte identical API results across `find`, `find_all`,
//! `find_iter`, `count`, `matches`, `replace`, and `split`. Also verifies that
//! targeted mutants of each optimization are caught by the oracle.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const ORACLE_REGEX: &str = include_str!("regex_speed/regex_old.sq");

const CORPUS_SQ: &str = r#"use std.regex

fn next_rng(s:Int)->Int{
s.wrap_mul(6364136223846793005).wrap_add(1442695040888963407)&0x7fffffffffffffff
}

fn dump_one(re:regex.Regex,t:Str)->Str{
var s=""
for m in re.find_all(t){
s+=" [{m.start},{m.end}"
for g in 0..re.groups{
s+=",{m.group(g)}"
}
s+="]"
}
var it_n=0
for m in re.find_iter(t){
it_n+=m.end-m.start+1
}
let f=match re.find(t){
some(m)=>"F({m.start},{m.end})"
none=>"N"
}
"{s}|c={re.count(t)}|m={re.matches(t)}|i={it_n}|{f}|r={re.replace(t,"<$0:$1>")}|s={re.split(t).len()}"
}

fn main(){
let fixed_pats=[
"^([^ ]+) [^ ]+ [^ ]+ \\[[^]]+\\] \"[^\"]*\" ([0-9]+) [^ ]+ \"[^\"]*\" \"[^\"]*\"",
"^[0-9-]+T[^ ]+ ip=([^ ]+) status=([0-9]+)",
"([0-9]+)ms$",
"a|b$",
"(a|b)$",
"[^a]*b",
"[^ ]+ ",
"[^ ]+$",
"([^ ]+) ([^ ]+)",
"[^a]*é",
"(?m)^[a-z]+$",
"\\b([0-9]+)\\b",
"a.*b",
"a.*?b",
"(?i)[^a]+a",
"([0-9]+)-([0-9]+)$",
"(?:a|ab)(?:c|bcd)$",
"[^x]*x[^y]*y"
]
let fixed_texts=[
"192.0.2.1 - - [2026-01-01T00:00:00Z] \"GET /api/v1 HTTP/1.1\" 200 1234 \"-\" \"Mozilla/5.0\" 330ms",
"2026-01-01T00:00:00Z ip=10.0.0.1 status=404 latency=12ms",
"2026-01-01T00:00:00Z ip=10.0.0.1 status=500 noise",
"a",
"b",
"ab",
"xa",
"xb",
"café é b a",
"héllo world ",
"xxxéyyy b zzz",
"123ms",
"123ms ",
"foo 456ms\nbar 789ms",
"abc-def 12-34",
"xxxyyyxzzzy",
"a1b2c3",
""
]
for p in fixed_pats{
let re=regex.compile(p).unwrap()
let re_dfa=re.with_dfa_from(0)
let re_nodfa=re.with_dfa_from(1<<60)
for t in fixed_texts{
let a=dump_one(re_dfa,t)
let b=dump_one(re_nodfa,t)
if a!=b{
print("INTERNAL_DIFF {p}|{t}: {a} vs {b}")
}
print("{p}|{t.byte_len()}|{a}")
}
}
// Randomized sweep
let frags=["a","b","c"," ","é","[^ ]+","[^a]*","[^b]+","[0-9]+","[a-c]+","(a|b)","([0-9]+)","([^ ]+)","$","^",".",".*",".+?","a|b$","ms$"]
let alpha=["a","b","c"," ","1","2","m","s","é","\n"]
var rng=987654321
var total=0
for _k in 0..200{
rng=next_rng(rng)
let nf=1+(rng>>20)%3
var pat=""
for _f in 0..nf{
rng=next_rng(rng)
pat+=frags[(rng>>20)%frags.len()]
}
match regex.compile(pat){
ok(re)=>{
let re_dfa=re.with_dfa_from(0)
for _j in 0..3{
rng=next_rng(rng)
let len=1+(rng>>20)%40
var t=""
for _c in 0..len{
rng=next_rng(rng)
t+=alpha[(rng>>20)%alpha.len()]
}
print("R{total}|{dump_one(re_dfa,t)}")
total+=1
}
}
err(_)=>{}
}
}
print("DONE {total}")
}
"#;

fn copy_std_with_regex(dst: &Path, regex_src: &str) {
    let std_dir = common::root().join("compiler/std");
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(&std_dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name();
            if name == "regex.sq" {
                std::fs::write(dst.join(&name), regex_src).unwrap();
            } else {
                std::fs::copy(&path, dst.join(&name)).unwrap();
            }
        }
    }
}

fn build_with_std(tag: &str, std_dir: Option<&Path>, extra: &[&str]) -> Result<PathBuf, String> {
    let dir = common::scratch(tag);
    let src = dir.join("corpus.sq");
    let exe = dir.join(if cfg!(windows) { "corpus.exe" } else { "corpus" });
    std::fs::write(&src, CORPUS_SQ).unwrap();
    let mut cmd = Command::new(common::siq());
    cmd.arg("build");
    if let Some(sd) = std_dir {
        cmd.arg("--std").arg(sd);
    }
    cmd.arg(&src).arg("-o").arg(&exe);
    for a in extra {
        cmd.arg(a);
    }
    let out = cmd.output().map_err(|e| format!("failed to run siq: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "build failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(exe)
}

fn run_corpus(exe: &Path) -> String {
    let out = common::run_exe(exe, &[]);
    assert_eq!(
        (out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()),
        (Some(0), ""),
        "corpus failed"
    );
    lf(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn new_regex_matches_old_oracle_on_corpus() {
    let new_exe = build_with_std("regex-speed-new", None, &["--check-leaks"]).expect("build new");
    let oracle_dir = common::scratch("regex-speed-oracle-std");
    copy_std_with_regex(&oracle_dir, &lf(ORACLE_REGEX));
    let old_exe = build_with_std("regex-speed-old", Some(&oracle_dir), &[]).expect("build oracle");

    let new_out = run_corpus(&new_exe);
    let old_out = run_corpus(&old_exe);

    let _ = std::fs::remove_dir_all(new_exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(old_exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(&oracle_dir);

    assert!(!new_out.contains("INTERNAL_DIFF"), "internal DFA vs non-DFA diff found");
    assert_eq!(new_out, old_out, "new std.regex output differs from regex_old.sq oracle");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn mutants_are_caught_by_differential_oracle() {
    let oracle_dir = common::scratch("regex-mut-oracle-std");
    copy_std_with_regex(&oracle_dir, &lf(ORACLE_REGEX));
    let old_exe = build_with_std("regex-mut-old", Some(&oracle_dir), &[]).expect("build oracle");
    let oracle_out = run_corpus(&old_exe);
    let _ = std::fs::remove_dir_all(old_exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(&oracle_dir);

    let cur_regex = lf(&std::fs::read_to_string(common::root().join("compiler/std/regex.sq")).unwrap());

    let mutants: &[(&str, &str, &str)] = &[
        (
            "accel_skip_non_ascii",
            "if b==ab or b>=128{",
            "if b==ab{",
        ),
        (
            "end_anch_bypass_check",
            "if end_anch{\nlet fpos=ops.len()-3",
            "if false{\nlet fpos=ops.len()-3",
        ),
        (
            "op18_wrong_stop_char",
            "if neg and ranges.len()==1 and ranges[0].0==stop and ranges[0].1==stop{",
            "if neg and ranges.len()==1{",
        ),
    ];

    for (name, target, replacement) in mutants {
        assert!(cur_regex.contains(target), "mutant {name}: target not found in regex.sq");
        let mutated = cur_regex.replacen(target, replacement, 1);
        let mdir = common::scratch(&format!("regex-mut-{name}-std"));
        copy_std_with_regex(&mdir, &mutated);
        let mexe = build_with_std(&format!("regex-mut-{name}"), Some(&mdir), &[]).expect("build mutant");
        let mout = run_corpus(&mexe);
        let _ = std::fs::remove_dir_all(mexe.parent().unwrap());
        let _ = std::fs::remove_dir_all(&mdir);
        assert_ne!(
            mout, oracle_out,
            "mutant {name} was NOT caught by the differential oracle!"
        );
    }
}
