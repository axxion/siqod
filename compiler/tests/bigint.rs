//! `std.bigint` and `std.decimal` (6.6a): the package `tests/bigint` prints, for numbers a deterministic generator makes (zero, carries,
//! 2^k +- 1, runs of f, thousands of digits so that Karatsuba and long division run, negatives), the result of every operation, a short
//! one in full and a long one as ten hexadecimal digits of its SHA-256, and for decimals the sums, products, seven rounding modes,
//! quotients and parsing. `tools/golden_bigint.py` writes the same lines with Python's integers, `decimal` and `fractions`: the independent
//! check, which this test runs when Python is there. `expected.txt` holds the lines: the same on the interpreter, natively (1, 2 and 8
//! threads) and on wasm. The laws (`src/props.sq`) run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/bigint"), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/bigint/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/bigint/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_numbers_are_the_same_on_the_interpreter() {
    let dir = package("bigint-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lines are what Python's own integers, `decimal` and `fractions` give (skipped without Python).
#[test]
fn python_agrees_with_the_expected_lines() {
    let script = common::root().join("compiler/tests/bigint/tools/golden_bigint.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).arg("--version").output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(&script).output().unwrap();
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        assert_lines(&common::text(&ran.stdout), &format!("{cmd} (tools/golden_bigint.py)"));
        return;
    }
    eprintln!("skipped: no Python");
}

#[test]
fn the_laws_hold() {
    let dir = package("bigint-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_numbers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("bigint-native");
    let exe = dir.join(if cfg!(windows) { "numbers.exe" } else { "numbers" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_numbers_are_the_same_on_wasm() {
    let dir = package("bigint-wasm");
    let module = dir.join("numbers.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs `program` on the interpreter and, built with `--check-leaks`, natively: it ends with `done` on both and says nothing else.
fn runs_clean(tag: &str, program: &str) {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("main.sq"), program).unwrap();
    let o = common::siq_in(&dir, &["run", "main.sq"]);
    assert_eq!((o.status, o.stderr.as_str(), o.stdout.trim()), (0, "", "done"), "interpreter");
    let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    let b = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr), common::text(&ran.stdout).trim().to_string()), (Some(0), String::new(), "done".into()), "native");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Division by a number of one limb takes another path for divisors below 2^13, below 2^18 and above, several limbs at a
/// step; the dividends have every length from 0 to 12 limbs and remainders of 0, 1 and one less than the divisor.
const ONE_LIMB_DIVISORS: &str = r#"use std.bigint

fn check_divmod(a:bigint.Big,d:bigint.Big){
let(q,r)=a.divmod(d)
assert q*d+r==a
assert a/d==q
assert a%d==r
assert r.abs()<d.abs()
if not r.is_zero(){
assert r.is_neg()==a.is_neg()
}
}

fn main(){
let divisors=[1,2,3,5,7,25,255,256,4096,8191,8192,8193,57121,65535,65536,131072,262143,262144,262145,536870911,536870912,536870913,1000000000,1073741822,1073741823]
var base=bigint.zero()
for limbs in 0..13{
let below=if base.is_zero(){bigint.zero()}else{base-bigint.one()}
for d in divisors{
let db=bigint.of(d)
for x in [base,base+bigint.one(),below]{
check_divmod(x,db)
check_divmod(-x,db)
check_divmod(x,-db)
check_divmod(-x,-db)
}
for rest in [0,1,d-1]{
if rest<d{
let a=base*db+bigint.of(rest)
assert a/db==base
assert a%db==bigint.of(rest)
assert (-a)/db==-base
assert (-a)%db==-bigint.of(rest)
}
}
}
base=base.shl(30)+bigint.of(1073741823-limbs*7919)
}
// Carries and borrows that run through every limb.
for k in [30,60,90,120,600,7650,7680,7710,20000]{
let p=bigint.one().shl(k)
let below=p-bigint.one()
assert below+bigint.one()==p
assert bigint.one()+below==p
assert p-below==bigint.one()
assert (p+below)-below==p
}
print("done")
}
"#;

#[test]
fn one_limb_divisors_give_the_quotient_and_the_remainder() {
    runs_clean("bigint-one-limb", ONE_LIMB_DIVISORS);
}

/// The sum, the difference and the division by one limb write their result over a copy of an operand's limbs: the operand,
/// also when it is both sides, held twice or held in a struct or a list, is the same afterwards.
const OPERANDS: &str = r#"use std.bigint

struct Pair{
a:bigint.Big
b:bigint.Big
}

fn main(){
// From 256 limbs on (7680 bits) a sum and a difference take the path that writes over a copy.
for bits in [1,29,30,31,90,200,3000,7650,7680,7710,20000]{
let x=bigint.one().shl(bits)-bigint.one()
let same=x
let held=[x,x]
let pair=Pair{a:x,b:-x}
let text=x.hex()
let minus="-{text}"
let twice=x*bigint.of(2)
assert x+x==twice
assert x-x==bigint.zero()
assert x+(-x)==bigint.zero()
assert x*x==same*same
assert x/x==bigint.one()
assert x%x==bigint.zero()
assert (x+bigint.one())-bigint.one()==x
assert (x-bigint.one())+bigint.one()==x
let short=bigint.of(12345)
assert (x+short)-short==x
assert short+x-x==short
assert x.shl(30)-x+x==x.shl(30)
for d in [1,3,8191,8192,262143,262144,1073741823]{
let db=bigint.of(d)
assert x/db*db+x%db==x
assert pair.a/db*db+pair.a%db==x
assert held[0]/db*db+held[0]%db==x
let _text=x.radix(10)
}
var y=x
y=y+y
assert y==twice
y=y-x
assert y==x
assert x.hex()==text
assert same.hex()==text
assert held[0].hex()==text and held[1].hex()==text
assert pair.a.hex()==text and pair.b.hex()==minus
assert bigint.parse(x.radix(10))==some(x)
}
print("done")
}
"#;

#[test]
fn an_operation_leaves_its_operands_as_they_were() {
    runs_clean("bigint-operands", OPERANDS);
}

/// `List.times`, which the arithmetic builds its limbs with, has its own path for a list of one element.
const REPEATED: &str = r#"fn main(){
for n in [0,1,2,3,4,5,6,7,8,9,15,16,17,1000]{
let zeros=[0]*n
assert zeros.len()==n
for v in zeros{
assert v==0
}
let texts=["a{n}"]*n
assert texts.len()==n
for v in texts{
assert v=="a{n}"
}
let lists=[[n,1]]*n
assert lists.len()==n
for v in lists{
assert v==[n,1]
}
if n>1{
var first=lists[0]
first.push(2)
assert first==[n,1,2]
assert lists[0]==[n,1] and lists[1]==[n,1]
}
assert ([1,2,3]*n).len()==3*n
}
assert ([7]*(-3)).is_empty()
assert (["x"]*(-9223372036854775807)).is_empty()
let none_:List[Int]=[]
assert (none_*9223372036854775807).is_empty()
print("done")
}
"#;

#[test]
fn a_repeated_list_holds_every_copy() {
    runs_clean("bigint-repeated", REPEATED);
}
