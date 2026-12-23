//! A repetition whose body can match the empty text (finding F-010 of the second independent review): `(?:|.)+` on `ab` is the empty match at 0 in Perl and Python,
//! `std.regex` gave `0 2` because the thread that came back to the head of the loop in the same place was dropped and the branch after it took its priority. An
//! iteration that matched the empty text now ends the loop. `tests/regex_nullable/corpus.sq` prints 12,800 lines (32 bodies, 10 quantifiers, 4 contexts, 10 texts: every
//! body can be empty); the lines are the same on the interpreter, natively (with the leak check) and on `wasm`, their SHA-256 is recorded below (the lines were
//! checked against Python's `re` and Perl when they were recorded), and where Python 3 (or Perl) is installed they are checked against it again.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("regex_nullable/corpus.sq");
const DIGEST: &str = "d8d0c73b22cc8efbdcd7a8557e7f896eb01c4c1b6dfed2af30bba23172e41c27";

fn digest_of(out: &str) -> String {
    common::sha256::hex(&common::sha256::sha256(lf(out).as_bytes()))
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_cases_of_the_review_match_the_empty_text() {
    let src = "use std.regex\nfn show(p: Str, t: Str) {\n    let r = regex.compile(p).unwrap()\n    match r.find(t) {\n        some(m) => print(\"{m.start} {m.end} [{m.text}]\")\n        none => print(\"none\")\n    }\n}\nfn main() {\n    show(\"(?:|.)+\", \"ab\")\n    show(\"(?:b??|.??)+\", \"bcccbac\")\n    show(\"(?:a??|b??)+\", \"ba\")\n    show(\"(?:a|.)+?\", \"ab\")\n    show(\"(?:a*)*\", \"aab\")\n    show(\"(a|)*\", \"aab\")\n    show(\"(?:)*x\", \"x\")\n    show(\"(?:a|)+b\", \"aab\")\n    show(\"(?:a*?)+b\", \"aab\")\n}\n";
    let got = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), "0 0 []\n0 0 []\n0 0 []\n0 1 [a]\n0 2 [aa]\n0 2 [aa]\n0 1 [x]\n0 3 [aab]\n0 3 [aab]\n");
}

#[test]
fn the_sweep_is_the_recorded_one_on_the_interpreter() {
    let got = common::interp_named("regex_nullable.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(digest_of(&got), DIGEST);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_sweep_is_the_recorded_one_natively() {
    let exe = common::build_exe("regex_nullable", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(digest_of(&String::from_utf8_lossy(&out.stdout)), DIGEST);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_sweep_is_the_recorded_one_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_nullable.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-nullable-wasm");
    let path = dir.join("regex_nullable.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(digest_of(&String::from_utf8_lossy(&out.stdout)), DIGEST, "wasm: {}", String::from_utf8_lossy(&out.stderr));
}

/// The lines against an independent engine: Python's `re` (and Perl's) search the same pattern and text, and the span must be the same.
#[test]
fn the_sweep_agrees_with_python_and_perl_where_they_are_installed() {
    let got = lf(&common::interp_named("regex_nullable.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}")));
    let dir = common::scratch("regex-nullable-oracle");
    let lines = dir.join("lines.txt");
    std::fs::write(&lines, &got).unwrap();
    let py = ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)"]).output().is_ok_and(|o| o.status.success()));
    match py {
        Some(py) => {
            let script = "import re,sys\nbad=[]\nn=0\nfor line in open(sys.argv[1],encoding='utf-8'):\n    p,t,res=line.rstrip('\\n').split('\\t')\n    if res=='err':\n        continue\n    m=re.search(p,t)\n    want='none' if m is None else '%d %d'%(m.start(),m.end())\n    n+=1\n    if want!=res:\n        bad.append((p,t,res,want))\nprint(n,len(bad))\nfor b in bad[:10]:\n    print(b)\n";
            let s = dir.join("oracle.py");
            std::fs::write(&s, script).unwrap();
            let o = Command::new(py).arg(&s).arg(&lines).output().unwrap();
            let text = String::from_utf8_lossy(&o.stdout).replace("\r", "");
            assert!(o.status.success() && text.starts_with("12800 0\n"), "Python disagrees: {text}{}", String::from_utf8_lossy(&o.stderr));
        }
        None => eprintln!("skipped: no Python 3"),
    }
    let perl_works = Command::new("perl").arg("-e").arg("exit 0").output().is_ok_and(|o| o.status.success());
    if perl_works {
        let script = "my($bad,$n)=(0,0);\nwhile(<STDIN>){chomp;my($p,$t,$r)=split(/\\t/,$_,-1);next if $r eq 'err';my $w;if($t=~/$p/){$w=\"$-[0] $+[0]\"}else{$w='none'}$n++;if($w ne $r){$bad++;print \"MISMATCH $p | $t | got $r want $w\\n\" if $bad<=10}}\nprint \"checked $n mismatches $bad\\n\";\n";
        let s = dir.join("oracle.pl");
        std::fs::write(&s, script).unwrap();
        let o = Command::new("perl").arg(&s).stdin(std::fs::File::open(&lines).unwrap()).output().unwrap();
        let text = String::from_utf8_lossy(&o.stdout).replace('\r', "");
        assert!(o.status.success() && text.starts_with("checked 12800 mismatches 0\n"), "Perl disagrees: {text}{}", String::from_utf8_lossy(&o.stderr));
    } else {
        eprintln!("skipped: no Perl");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Finding F-006: the groups of a loop inside a loop over bodies that can be empty. Two threads that reach an op in one step with different sets of loops entered
/// since the last character are not the same thread (one ends its loop at the next `Back`, the other goes round again), and the Pike VM, the matcher of the interpreter
/// and the closure of the DFA used to merge them (they only knew whether a loop had been entered, not which). The expected lines are Python's `re` (and Perl's).
const F006_SRC: &str = "use std.regex\nfn show(p: Str, t: Str) {\n    let r = regex.compile(p).unwrap()\n    for d in [false, true] {\n        let q = if d { r.with_dfa_from(0) } else { r }\n        match q.find(t) {\n            some(m) => {\n                var gs: List[Str] = []\n                for g in 1..q.groups {\n                    gs.push(\"[{m.group(g)}]\")\n                }\n                print(\"{m.start} {m.end} {gs.join(\" \")}\")\n            }\n            none => print(\"none\")\n        }\n    }\n}\nfn main() {\n    show(\"((?:a?)\\{2,})*\", \"a\")\n    show(\"((?:a?)\\{2,})*b\", \"ab\")\n    show(\"(\\\\.|(?:a\\{,2})\\{3,})*\", \"a\")\n    show(\"((?:(?:a?)\\{2,})\\{2,})*\", \"a\")\n    show(\"((?:a?)\\{2,})*?b\", \"ab\")\n    show(\"(((?:a?)\\{2,})*)+\", \"aa\")\n    show(\"((?:a|)\\{2,})*\", \"a\")\n    show(\"((?:a?)\\{2,})*\", \"aab\")\n    show(\"(a?)*\", \"a\")\n}\n";
const F006_WANT: &str = "0 1 []\n0 1 []\n0 2 []\n0 2 []\n0 1 []\n0 1 []\n0 1 []\n0 1 []\n0 2 [a]\n0 2 [a]\n0 2 [] []\n0 2 [] []\n0 1 []\n0 1 []\n0 2 []\n0 2 []\n0 1 []\n0 1 []\n";

#[test]
fn a_loop_inside_a_loop_over_empty_bodies_keeps_the_groups_of_its_last_iteration_on_the_interpreter() {
    let got = common::interp(F006_SRC).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), F006_WANT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_loop_inside_a_loop_over_empty_bodies_keeps_the_groups_of_its_last_iteration_natively() {
    let exe = common::build_exe("regex_f006", F006_SRC, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), F006_WANT);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn a_loop_inside_a_loop_over_empty_bodies_keeps_the_groups_of_its_last_iteration_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_f006.sq", F006_SRC, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-f006-wasm");
    let path = dir.join("regex_f006.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), F006_WANT, "wasm: {}", String::from_utf8_lossy(&out.stderr));
}
