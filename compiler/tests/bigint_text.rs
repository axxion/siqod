//! Subquadratic text conversion and division for `std.bigint` (6.6a2):
//! - Boundary and differential tests against Python across all bases 2..=36,
//!   powers of base, sparse zero runs, dense all-max digits, negatives, and
//!   large balanced/unbalanced `divmod` cases (including `a2 == b1` triggers).
//! - Random limb counts around the thresholds, every line checked by Python.
//! - A growth gate: an operation on eight times the length must cost well under 64 times as much.

mod common;

use std::process::Command;

const DIFF_PROG: &str = r#"use std.bigint
use std.hash

fn digest(text:Str)->Str{
if text.len()<=32{text}else{hash.sha256(text)[0..16]}
}

fn check_val(tag:Str,x:bigint.Big,base:Int){
let s=x.radix(base)
let back=bigint.parse_radix(s,base)
assert back==some(x)
print("{tag} b{base} len={s.len()} h={digest(s)}")
}

fn main(){
let bases=[2,3,4,5,7,8,10,16,27,32,36]
for b in bases{
for v in [0,1,-1,b-1,b,b+1,b*b-1,b*b,b*b+1]{
check_val("small",bigint.of(v),b)
}
}

let ten=bigint.of(10)
for e in [8,9,10,287,288,289,575,576,577,1023,1024,1025,1151,1152,1153,2304,4608]{
let p=ten.pow(e)
check_val("p10_{e}_m",p-bigint.one(),10)
check_val("p10_{e}_0",p,10)
check_val("p10_{e}_p",p+bigint.one(),10)
check_val("p10_{e}_n",-p,10)
}

let sparse=[
ten.pow(5000)+bigint.one(),
-(ten.pow(5000)+ten.pow(2500)+bigint.of(7)),
ten.pow(4096)+ten.pow(100)+bigint.one(),
bigint.one().shl(10000)+bigint.one(),
bigint.of(3).pow(6000)+bigint.of(3).pow(2000)+bigint.one(),
-(bigint.one().shl(8192)-bigint.one()),
]
for (idx,v) in sparse.enumerate(){
for b in [2,4,8,10,16,32,36]{
check_val("sp{idx}",v,b)
}
}

let big=bigint.of(3).pow(3200)+bigint.of(7).pow(1500)+bigint.of(123456789)
for b in 2..=36{
check_val("allp",big,b)
check_val("alln",-big,b)
}

// Large division edge cases (balanced, unbalanced, exact multiples, and a2 == b1 triggers).
let b1=bigint.one().shl(6000)+bigint.one().shl(3000)-bigint.one()
let a1=b1.shl(3000)-bigint.one()
let b2=bigint.one().shl(4800)+bigint.of(17)
let a2=b2*bigint.of(3).pow(3000)+(b2-bigint.one())
let b3=bigint.of(10).pow(2500)
let a3=bigint.of(10).pow(5000)-bigint.one()
let b4=bigint.one().shl(2500)-bigint.one()
let a4=bigint.one().shl(10000)-bigint.one()
let divs=[(a1,b1),(a2,b2),(a3,b3),(a4,b4),(-a1,b1),(a2,-b2),(-a3,-b3)]
for (idx,(num,den)) in divs.enumerate(){
let (q,r)=num.divmod(den)
assert q*den+r==num
assert r.abs()<den.abs()
print("div{idx} q={digest(q.show())} r={digest(r.show())}")
}
}
"#;

// Each operation on a number and on one eight times as long, turn by turn in one process; the smallest of the rounds
// counts, so what else the machine does cannot make one size look slower than the other. Quadratic is 64 times,
// Karatsuba about 27, linear 8.
const PERF_PROG: &str = r#"use std.bigint
use std.time

fn best(a:Int,b:Int)->Int{
if a==0 or b<a{b}else{a}
}

fn main()!stdio!time{
let big=bigint.of(3).pow(400000)
let small=bigint.of(3).pow(50000)
let big_half=bigint.of(3).pow(200000)
let small_half=bigint.of(3).pow(25000)
var dec_s=0
var dec_b=0
var hex_s=0
var hex_b=0
var b36_s=0
var b36_b=0
var div_s=0
var div_b=0
for _round in 0..5{
var t=time.now()
let ds=small.show()
dec_s=best(dec_s,time.elapsed(t).nanos()+1)
t=time.now()
let db=big.show()
dec_b=best(dec_b,time.elapsed(t).nanos()+1)
t=time.now()
var n=0
for _i in 0..20{
n+=small.hex().len()
}
hex_s=best(hex_s,time.elapsed(t).nanos()+1)
t=time.now()
var m=0
for _i in 0..20{
m+=big.hex().len()
}
hex_b=best(hex_b,time.elapsed(t).nanos()+1)
t=time.now()
let rs=small.radix(36)
b36_s=best(b36_s,time.elapsed(t).nanos()+1)
t=time.now()
let rb=big.radix(36)
b36_b=best(b36_b,time.elapsed(t).nanos()+1)
t=time.now()
let (qs,_)=small.divmod(small_half)
div_s=best(div_s,time.elapsed(t).nanos()+1)
t=time.now()
let (qb,_)=big.divmod(big_half)
div_b=best(div_b,time.elapsed(t).nanos()+1)
assert ds.len()<db.len() and n<m and rs.len()<rb.len()
assert qs==small_half and qb==big_half
}
assert bigint.parse(big.show())==some(big)
assert bigint.parse_radix(big.radix(36),36)==some(big)
assert bigint.parse_hex(big.hex())==some(big)
print("dec {dec_s} {dec_b}")
print("hex {hex_s} {hex_b}")
print("b36 {b36_s} {b36_b}")
print("div {div_s} {div_b}")
}
"#;

// A seeded generator of numbers by their limbs of 30 bits (random, all ones, a top limb of 1 over zeros, sparse),
// divided and written out; Python checks every line against its own `int`.
const RANDOM_PROG: &str = r#"use std.bigint

fn next(mut seed:List[Int])->Int{
seed[0]=(seed[0]*1103515245+12345)%2147483648
seed[0]
}

fn number(limbs:Int,pattern:Int,mut seed:List[Int])->bigint.Big{
var x=bigint.zero()
for i in 0..limbs{
var v=0
if pattern==0{
v=(next(mut seed)>>8)*128+(next(mut seed)>>24)
}else if pattern==1{
v=1073741823
}else if pattern==2{
v=if i==0{1}else{0}
}else{
v=if next(mut seed)%19==0 or i==0{1+next(mut seed)%1073741823}else{0}
}
x=x.shl(30)+bigint.of(v%1073741824)
}
x
}

fn case(a:bigint.Big,b:bigint.Big){
let (q,r)=a.divmod(b)
print("D {a.hex()} {b.hex()} {q.hex()} {r.hex()}")
}

fn main(){
var seed=[20261223]
for n in [1,2,63,64,65,79,80,81,101,159,160,161,319,320,321]{
for extra in [0,1,79,80,81,161,2*n+3]{
for pattern in 0..4{
let b=number(n,pattern,mut seed)
if b.is_zero(){
continue
}
var a=number(n+extra,(pattern+extra)%4,mut seed)
if next(mut seed)%4==0{
a=-a
}
case(a,if next(mut seed)%4==0{-b}else{b})
// Just below and at a multiple: the estimate of a quotient block is at its largest.
let m=b*number(extra+1,1,mut seed)
case(m-bigint.one(),b)
case(m,b)
case(b.shl(30*extra)-bigint.one(),b)
}
}
}
for base in [3,7,10,11,36]{
for n in [1,31,32,33,63,64,65,66,127,128,129,200,257,700]{
for pattern in 0..4{
let x=number(n,pattern,mut seed)
print("T {base} {x.hex()} {x.radix(base)}")
}
// A power of the base and its neighbours: the splits of the conversion fall on runs of zeros.
let p=bigint.of(base).pow(n*5)
for y in [p-bigint.one(),p,p+bigint.one()]{
print("T {base} {y.hex()} {y.radix(base)}")
}
}
}
}
"#;

const PY_CHECK: &str = r#"
import sys
if hasattr(sys, "set_int_max_str_digits"):
    sys.set_int_max_str_digits(0)
DIGITS = "0123456789abcdefghijklmnopqrstuvwxyz"
def text(x, base):
    n, out = abs(x), []
    while n:
        n, r = divmod(n, base)
        out.append(DIGITS[r])
    return ("-" if x < 0 else "") + ("".join(reversed(out)) or "0")
count = 0
for number, line in enumerate(open(sys.argv[1]), 1):
    f = line.split()
    if f[0] == "D":
        a, b, q, r = (int(v, 16) for v in f[1:])
        want = abs(a) // abs(b)
        if (a < 0) != (b < 0):
            want = -want
        ok = q == want and r == a - want * b
    else:
        ok = f[3] == text(int(f[2], 16), int(f[1]))
    if not ok:
        sys.exit(f"line {number} differs from Python")
    count += 1
print(count)
"#;

const PY_DIFF: &str = r#"
import hashlib, sys
if hasattr(sys, "set_int_max_str_digits"):
    sys.set_int_max_str_digits(0)

DIGITS = "0123456789abcdefghijklmnopqrstuvwxyz"

def digest(text):
    return text if len(text) <= 32 else hashlib.sha256(text.encode()).hexdigest()[:16]

def to_radix(x, base):
    if x == 0:
        return "0"
    neg = x < 0
    n = -x if neg else x
    if base == 10:
        s = str(n)
    elif base == 16:
        s = format(n, "x")
    elif base == 2:
        s = format(n, "b")
    elif base == 8:
        s = format(n, "o")
    else:
        out = []
        while n:
            n, r = divmod(n, base)
            out.append(DIGITS[r])
        s = "".join(reversed(out))
    return ("-" if neg else "") + s

def tdivmod(a, b):
    q = abs(a) // abs(b)
    if (a < 0) != (b < 0):
        q = -q
    return q, a - q * b

def check_val(tag, x, b):
    s = to_radix(x, b)
    print(f"{tag} b{b} len={len(s)} h={digest(s)}")

bases = [2, 3, 4, 5, 7, 8, 10, 16, 27, 32, 36]
for b in bases:
    for v in [0, 1, -1, b - 1, b, b + 1, b * b - 1, b * b, b * b + 1]:
        check_val("small", v, b)

for e in [8, 9, 10, 287, 288, 289, 575, 576, 577, 1023, 1024, 1025, 1151, 1152, 1153, 2304, 4608]:
    p = 10 ** e
    check_val(f"p10_{e}_m", p - 1, 10)
    check_val(f"p10_{e}_0", p, 10)
    check_val(f"p10_{e}_p", p + 1, 10)
    check_val(f"p10_{e}_n", -p, 10)

sparse = [
    10 ** 5000 + 1,
    -(10 ** 5000 + 10 ** 2500 + 7),
    10 ** 4096 + 10 ** 100 + 1,
    (1 << 10000) + 1,
    3 ** 6000 + 3 ** 2000 + 1,
    -((1 << 8192) - 1),
]
for idx, v in enumerate(sparse):
    for b in [2, 4, 8, 10, 16, 32, 36]:
        check_val(f"sp{idx}", v, b)

big = 3 ** 3200 + 7 ** 1500 + 123456789
for b in range(2, 37):
    check_val("allp", big, b)
    check_val("alln", -big, b)

b1 = (1 << 6000) + (1 << 3000) - 1
a1 = (b1 << 3000) - 1
b2 = (1 << 4800) + 17
a2 = b2 * (3 ** 3000) + (b2 - 1)
b3 = 10 ** 2500
a3 = 10 ** 5000 - 1
b4 = (1 << 2500) - 1
a4 = (1 << 10000) - 1
for idx, (num, den) in enumerate([(a1, b1), (a2, b2), (a3, b3), (a4, b4), (-a1, b1), (a2, -b2), (-a3, -b3)]):
    q, r = tdivmod(num, den)
    print(f"div{idx} q={digest(str(q))} r={digest(str(r))}")
"#;

fn run_python(code: &str) -> Option<String> {
    for cmd in ["python3", "python"] {
        let Ok(v) = Command::new(cmd).arg("--version").output() else { continue };
        if !v.status.success() {
            continue;
        }
        let ran = Command::new(cmd).args(["-I", "-c", code]).output().unwrap();
        assert!(ran.status.success(), "python failed: {}", String::from_utf8_lossy(&ran.stderr));
        return Some(common::text(&ran.stdout).replace("\r\n", "\n"));
    }
    None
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
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn differential_boundaries_and_all_bases_against_python() {
    let dir = common::scratch("bigint-text-diff");
    let src = dir.join("main.sq");
    std::fs::write(&src, DIFF_PROG).unwrap();

    // Native (--check-leaks)
    let exe = dir.join(if cfg!(windows) { "diff.exe" } else { "diff" });
    let build = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(build.status, 0, "native build failed: {}", build.stderr);
    let nat = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((nat.status.code(), common::text(&nat.stderr)), (Some(0), String::new()));
    let nat_out = common::text(&nat.stdout).replace("\r\n", "\n");

    // Independent Python check
    if let Some(py_out) = run_python(PY_DIFF) {
        if nat_out != py_out {
            let first = nat_out.lines().zip(py_out.lines()).position(|(a, b)| a != b).unwrap_or(0);
            panic!(
                "native differs from Python at line {}:\n got: {}\nwant: {}",
                first + 1,
                nat_out.lines().nth(first).unwrap_or("(none)"),
                py_out.lines().nth(first).unwrap_or("(none)")
            );
        }
    } else {
        eprintln!("skipped Python diff check: no Python");
    }

    // Interpreter must match native identically
    let interp = common::siq_in(&dir, &["run", "main.sq"]);
    assert_eq!((interp.status, interp.stderr.as_str()), (0, ""));
    let interp_out = interp.stdout.replace("\r\n", "\n");
    assert_eq!(interp_out, nat_out, "interpreter differs from native");

    // Wasm must match native identically
    let wasm = dir.join("diff.wasm");
    let wbuild = common::siq_in(&dir, &["build", "main.sq", "--target", "wasm", "-o", &wasm.to_string_lossy(), "--check-leaks"]);
    assert_eq!(wbuild.status, 0, "wasm build failed: {}", wbuild.stderr);
    if let Some(cmd) = wasm_runtime() {
        let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&wasm).output().unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), nat_out, "wasm differs from native");
    } else {
        eprintln!("skipped wasm check: no WASI runtime");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn random_sizes_divide_and_print_as_python_does() {
    let Some(_) = run_python("print()") else {
        eprintln!("skipped: no Python");
        return;
    };
    let dir = common::scratch("bigint-text-random");
    std::fs::write(dir.join("main.sq"), RANDOM_PROG).unwrap();
    let exe = dir.join(if cfg!(windows) { "random.exe" } else { "random" });
    let build = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(build.status, 0, "native build failed: {}", build.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    let file = dir.join("out.txt");
    std::fs::write(&file, &ran.stdout).unwrap();
    let python = ["python3", "python"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success())).unwrap();
    let check = Command::new(python).args(["-I", "-c", PY_CHECK]).arg(&file).output().unwrap();
    assert!(check.status.success(), "{}", common::text(&check.stderr));
    let lines: usize = common::text(&check.stdout).trim().parse().unwrap();
    assert!(lines > 1800, "only {lines} cases");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn text_and_division_grow_slower_than_the_square_of_the_length() {
    let dir = common::scratch("bigint-text-perf");
    std::fs::write(dir.join("perf.sq"), PERF_PROG).unwrap();
    let exe = dir.join(if cfg!(windows) { "perf.exe" } else { "perf" });
    let build = common::siq_in(&dir, &["build", "perf.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(build.status, 0, "perf build failed: {}", build.stderr);
    // Eight times the length: 64 for a quadratic method, about 27 for Karatsuba, 8 for a linear one.
    let limits = [("dec", 45), ("hex", 24), ("b36", 45), ("div", 45)];
    // The times are of the clock on the wall, so another process that takes the processor in the middle of a long operation
    // makes it look slower. What counts is the least time of each size over the runs so far; a further run is made only while
    // a ratio is over its limit, and more runs cannot bring a quadratic method under it.
    let mut least = [(u64::MAX, u64::MAX); 4];
    let mut seen = String::new();
    for _run in 0..6 {
        let ran = common::output_within(&mut Command::new(&exe)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
        let out = common::text(&ran.stdout).replace("\r\n", "\n");
        eprintln!("{out}");
        assert_eq!(out.lines().count(), limits.len(), "unexpected output:\n{out}");
        for ((line, (name, _)), best) in out.lines().zip(limits).zip(&mut least) {
            let f: Vec<&str> = line.split(' ').collect();
            assert_eq!(f[0], name, "{out}");
            *best = (best.0.min(f[1].parse().unwrap()), best.1.min(f[2].parse().unwrap()));
        }
        seen += &out;
        if limits.iter().zip(least).all(|(&(_, limit), (small, big))| big < limit * small) {
            break;
        }
    }
    for ((name, limit), (small, big)) in limits.into_iter().zip(least) {
        assert!(big < limit * small, "{name}: eight times the length took {big} ns against {small} ns (limit {limit} times); every run:\n{seen}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
