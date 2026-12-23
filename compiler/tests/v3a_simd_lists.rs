//! V.3a: SIMD `min`, `max` and `==` for `List[Int]` and `List[Float]`, and extended loop shapes
//! for `List.sum_from` (`for x in xs`, steps other than 1, and count accumulations).
//!
//! Checks that:
//! 1. Native (optimized), native (`--no-opt`), and interpreter produce identical results and traps
//!    across lengths 0..=65, extreme integers (`Int.MIN`/`Int.MAX`), signed zeros, infinities, and NaNs.
//! 2. SIR emits the specialized builtins (`List.min_int`, `List.max_int`, `List.min_float`,
//!    `List.max_float`, `eq`, `List.sum_from`, `List.sum_step`, `List.count_from`).
//! 3. Register allocation passes `--verify-regs`.

mod common;

const PROG: &str = r#"
fn min_i(xs:List[Int])->Opt[Int]{
xs.min()
}
fn max_i(xs:List[Int])->Opt[Int]{
xs.max()
}
fn min_f(xs:List[Float])->Opt[Float]{
xs.min()
}
fn max_f(xs:List[Float])->Opt[Float]{
xs.max()
}
fn eq_i(a:List[Int],b:List[Int])->Bool{
a==b
}
fn eq_f(a:List[Float],b:List[Float])->Bool{
a==b
}
fn sum_for_in(xs:List[Int],init:Int)->Int{
var t=init
for x in xs{
t+=x
}
t
}
fn sum_step2(xs:List[Int],init:Int)->Int{
var t=init
var i=0
while i<xs.len(){
t+=xs[i]
i+=2
}
t
}
fn sum_step2_odd(xs:List[Int],init:Int)->Int{
var t=init
var i=1
while i<xs.len(){
t+=xs[i]
i+=2
}
t
}
fn sum_step3(xs:List[Int],init:Int)->Int{
var t=init
var i=0
while i<xs.len(){
t+=xs[i]
i+=3
}
t
}
fn count_eq(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x==v{
c+=1
}
}
c
}
fn count_ne(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x!=v{
c+=1
}
}
c
}
fn count_gt(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x>v{
c+=1
}
}
c
}
fn count_lt(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x<v{
c+=1
}
}
c
}
fn count_ge(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x>=v{
c+=1
}
}
c
}
fn count_le(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x<=v{
c+=1
}
}
c
}
fn count_rev_op(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if v<x{
c+=1
}
}
c
}
fn count_else(xs:List[Int],v:Int)->Int{
var c=0
for x in xs{
if x==v{
}else{
c+=1
}
}
c
}
fn count_method(xs:List[Int],v:Int)->Int{
xs.count(_>v)
}
fn count_from_init(xs:List[Int],v:Int,init:Int)->Int{
var c=init
for x in xs{
if x==v{
c+=1
}
}
c
}
fn ref_min_i(xs:List[Int])->Opt[Int]{
if xs.is_empty(){
return none
}
var b=xs[0]
var i=1
while i<xs.len(){
if xs[i]<b{
b=xs[i]
}
i+=1
}
some(b)
}
fn ref_max_i(xs:List[Int])->Opt[Int]{
if xs.is_empty(){
return none
}
var b=xs[0]
var i=1
while i<xs.len(){
if xs[i]>b{
b=xs[i]
}
i+=1
}
some(b)
}
fn f_lt(a:Float,b:Float)->Bool{
if a<b{
return true
}
if a>b{
return false
}
if a==b{
return a.bits()<0 and b.bits()>=0
}
let an=a!=a
let bn=b!=b
not an and bn
}
fn ref_min_f(xs:List[Float])->Opt[Float]{
if xs.is_empty(){
return none
}
var b=xs[0]
var i=1
while i<xs.len(){
if f_lt(xs[i],b){
b=xs[i]
}
i+=1
}
some(b)
}
fn ref_max_f(xs:List[Float])->Opt[Float]{
if xs.is_empty(){
return none
}
var b=xs[0]
var i=1
while i<xs.len(){
if f_lt(b,xs[i]){
b=xs[i]
}
i+=1
}
some(b)
}
fn opt_f_bits(o:Opt[Float])->Int{
match o{
some(x)=>x.bits()
none=>-1234567
}
}
let mode=arg(0)
if mode=="trap_sum2"{
let mx=9223372036854775807
var xs:List[Int]=[]
for i in 0..20{
xs.push(if i==14{mx}else{1})
}
print("{sum_step2(xs,10)}")
}else if mode=="trap_count"{
let mx=9223372036854775807
var xs:List[Int]=[]
for _i in 0..20{
xs.push(7)
}
print("{count_from_init(xs,7,mx-5)}")
}else{
let mn=-9223372036854775807-1
let mx=9223372036854775807
// 1. Int min, max, == across lengths 0..=65 and extreme values
assert min_i([]).is_none()
assert max_i([]).is_none()
assert eq_i([],[])
var seed=123456789
for n in 0..=65{
var xs:List[Int]=[]
for _i in 0..n{
seed=(seed.wrap_mul(6364136223846793005)).wrap_add(1442695040888963407)
xs.push(seed)
}
assert min_i(xs)==ref_min_i(xs)
assert max_i(xs)==ref_max_i(xs)
var ys=xs.clone()
assert eq_i(xs,ys)
assert eq_i(xs,xs)
if n>0{
ys[0]=ys[0].wrap_add(1)
assert not eq_i(xs,ys)
ys[0]=xs[0]
ys[n-1]=ys[n-1].wrap_add(1)
assert not eq_i(xs,ys)
ys[n-1]=xs[n-1]
ys[n/2]=ys[n/2].wrap_add(1)
assert not eq_i(xs,ys)
}
// Extreme Int.MIN / Int.MAX at every position for n <= 20
if n>0 and n<=20{
for pos in 0..n{
var a:List[Int]=[]
for j in 0..n{
a.push(if j==pos{mn}else{j-10})
}
assert min_i(a)==some(mn)
var b:List[Int]=[]
for j in 0..n{
b.push(if j==pos{mx}else{j-10})
}
assert max_i(b)==some(mx)
}
}
}
assert not eq_i([1,2,3],[1,2])
// 2. Float min, max, == across lengths 0..=65, signed zeros, inf, NaN
let pz=0.0
let nz=-0.0
let inf=1.0/0.0
let ninf=-1.0/0.0
let nan=0.0/0.0
assert min_f([]).is_none()
assert max_f([]).is_none()
assert eq_f([],[])
assert not eq_f([1.0],[1.0,2.0])
for n in 0..=65{
var xs:List[Float]=[]
for i in 0..n{
let v=((i*17)%29-14).to[Float]()*0.5
xs.push(v)
}
assert opt_f_bits(min_f(xs))==opt_f_bits(ref_min_f(xs))
assert opt_f_bits(max_f(xs))==opt_f_bits(ref_max_f(xs))
var ys=xs.clone()
assert eq_f(xs,ys)
assert eq_f(xs,xs)
if n>0{
ys[n-1]=ys[n-1]+1.0
assert not eq_f(xs,ys)
}
}
// Signed zero tests: -0.0 < +0.0 for min/max, -0.0 == +0.0 for ==
for n in [1,2,7,8,9,16,17,33]{
for pos in [0,n-1,n/2]{
var zmin:List[Float]=[]
var zmax:List[Float]=[]
var a:List[Float]=[]
var b:List[Float]=[]
for i in 0..n{
zmin.push(if i==pos{nz}else{pz})
zmax.push(if i==pos{pz}else{nz})
a.push(if i==pos{nz}else{1.0})
b.push(if i==pos{pz}else{1.0})
}
assert opt_f_bits(min_f(zmin))==nz.bits()
assert opt_f_bits(max_f(zmax))==pz.bits()
assert eq_f(a,b)
}
}
// NaN tests: min ignores NaN (unless all NaN), max returns NaN, == returns false even for xs == xs
for n in [1,2,7,8,9,16,17,33]{
var all_nan:List[Float]=[]
for _i in 0..n{
all_nan.push(nan)
}
assert opt_f_bits(min_f(all_nan))==nan.bits()
assert opt_f_bits(max_f(all_nan))==nan.bits()
assert not eq_f(all_nan,all_nan)
for pos in [0,n-1,n/2]{
var xs:List[Float]=[]
for i in 0..n{
xs.push(if i==pos{nan}else if i%3==0{ninf}else if i%3==1{inf}else{2.5})
}
assert opt_f_bits(min_f(xs))==opt_f_bits(ref_min_f(xs))
assert opt_f_bits(max_f(xs))==opt_f_bits(ref_max_f(xs))
assert not eq_f(xs,xs)
var ys=xs.clone()
assert not eq_f(xs,ys)
}
}
// 3. Extended loop shapes: for-in, step 2, step 3, and counts
for n in 0..=65{
var xs:List[Int]=[]
for i in 0..n{
xs.push((i*7)%13-6)
}
var exp_all=100
var exp_s2=5
var exp_s2_1=7
var exp_s3=11
var exp_eq=0
var exp_ne=0
var exp_gt=0
var exp_lt=0
var exp_ge=0
var exp_le=0
for i in 0..n{
let x=xs[i]
exp_all+=x
if i%2==0{
exp_s2+=x
}else{
exp_s2_1+=x
}
if i%3==0{
exp_s3+=x
}
if x==0{exp_eq+=1}else{exp_ne+=1}
if x>0{exp_gt+=1}
if x<0{exp_lt+=1}
if x>=0{exp_ge+=1}
if x<=0{exp_le+=1}
}
assert sum_for_in(xs,100)==exp_all
assert sum_step2(xs,5)==exp_s2
assert sum_step2_odd(xs,7)==exp_s2_1
assert sum_step3(xs,11)==exp_s3
assert count_eq(xs,0)==exp_eq
assert count_ne(xs,0)==exp_ne
assert count_gt(xs,0)==exp_gt
assert count_lt(xs,0)==exp_lt
assert count_ge(xs,0)==exp_ge
assert count_le(xs,0)==exp_le
assert count_rev_op(xs,0)==exp_gt
assert count_else(xs,0)==exp_ne
assert count_method(xs,0)==exp_gt
}
print("ok")
}
"#;

#[test]
fn sir_emits_v3a_simd_builtins() {
    let dir = common::program("v3a_sir.sq", PROG);
    let o = common::siq_in(&dir, &["sir", "v3a_sir.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let sir = o.stdout;
    for want in [
        "builtin List.min_int(",
        "builtin List.max_int(",
        "builtin List.min_float(",
        "builtin List.max_float(",
        "builtin eq(",
        "builtin List.sum_from(",
        "builtin List.sum_step(",
        "builtin List.count_from(",
    ] {
        assert!(sir.contains(want), "expected `{want}` in SIR");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn v3a_matches_scalar_and_interpreter_and_verifies_regs() {
    let dir = common::program("v3a_run.sq", PROG);
    let interp = common::siq_in(&dir, &["run", "v3a_run.sq"]);
    assert_eq!((interp.status, interp.stderr.as_str()), (0, ""), "interp failed: {}", interp.stderr);
    assert_eq!(interp.stdout.trim(), "ok");

    let exe_opt = dir.join(if cfg!(windows) { "v3a_opt.exe" } else { "v3a_opt" });
    let b1 = common::siq_in(&dir, &["build", "v3a_run.sq", "-o", &exe_opt.to_string_lossy(), "--verify-regs", "--check-leaks"]);
    assert_eq!(b1.status, 0, "opt build failed: {}", b1.stderr);
    let r1 = common::run_exe(&exe_opt, &[]);
    assert_eq!((r1.status.code(), common::text(&r1.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&r1.stdout).trim(), "ok");

    let exe_noopt = dir.join(if cfg!(windows) { "v3a_noopt.exe" } else { "v3a_noopt" });
    let b2 = common::siq_in(&dir, &["build", "v3a_run.sq", "-o", &exe_noopt.to_string_lossy(), "--no-opt"]);
    assert_eq!(b2.status, 0, "no-opt build failed: {}", b2.stderr);
    let r2 = common::run_exe(&exe_noopt, &[]);
    assert_eq!((r2.status.code(), common::text(&r2.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&r2.stdout).trim(), "ok");

    for mode in ["trap_sum2", "trap_count"] {
        let ti = common::siq_in(&dir, &["run", "v3a_run.sq", "--", mode]);
        let to = common::run_exe(&exe_opt, &[mode]);
        let tn = common::run_exe(&exe_noopt, &[mode]);
        assert_eq!(ti.status, 101, "{mode}: interpreter must trap");
        assert_eq!(to.status.code(), Some(101), "{mode}: opt native must trap");
        assert_eq!(tn.status.code(), Some(101), "{mode}: no-opt native must trap");
        assert_eq!(common::trap_message(&common::text(&to.stderr)), common::trap_message(&ti.stderr), "{mode}: opt trap text");
        assert_eq!(common::trap_message(&common::text(&tn.stderr)), common::trap_message(&ti.stderr), "{mode}: no-opt trap text");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_constant_compared_with_is_counted_with_simd_and_a_long_step_stays_a_loop() {
    let src = "fn threes(xs: List[Int]) -> Int {\n    xs.count(_ == 3)\n}\nfn big(xs: List[Int]) -> Int {\n    var c = 0\n    for x in xs {\n        if x > 50 {\n            c += 1\n        }\n    }\n    c\n}\nfn third(xs: List[Int]) -> Int {\n    var t = 0\n    var i = 0\n    while i < xs.len() {\n        t += xs[i]\n        i += 3\n    }\n    t\n}\nfn main() {\n    let xs = [3, 60, 3, 1, 70, 3, 3, 80, 3, 90, 2]\n    print(\"{threes(xs)} {big(xs)} {third(xs)}\")\n}\n";
    let dir = common::program("v3a_const.sq", src);
    let o = common::siq_in(&dir, &["sir", "v3a_const.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.matches("builtin List.count_from(").count() >= 2, "{}", o.stdout);
    assert!(!o.stdout.contains("builtin List.sum_step("), "{}", o.stdout);
    let r = common::siq_in(&dir, &["run", "v3a_const.sq"]);
    assert_eq!((r.status, r.stdout.trim()), (0, "5 4 97"), "{}", r.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
