//! Tests for `SIQ_SPLIT=1` (pressure-reducing intra-block scheduling, float rematerialization,
//! direct memory operands, and `List.put2u` row-pointer reuse), its independent verification in `regcheck.sq`
//! (`check_split_plan` and `check_schedule`), and the `LocNone` elided-value guard in `codegen.sq`.

mod common;

const MARK: &str = "internal error: register allocation";
const CG_MARK: &str = "internal error: codegen:";

/// Program with >=16 instructions, >=13 F64 defs, a re-linkable `List.put2u` chain,
/// and a write-then-read of the same cell so that `--disable-pass=cell_fwd` exercises
/// the scheduler's RAW (write-before-read) memory dependence edge.
const RAW_PROG: &str = r#"
fn step(mut b:List[List[Float]],mut c:List[List[Float]],n:Int,q:Float)->Float{
var acc=q
for _t in 0..n{
let x0=b[0][0]
let x1=b[0][1]
let x2=b[0][2]
let x3=b[1][0]
let x4=b[1][1]
let x5=b[1][2]
let a0=x0*1.5+x1
let a1=x1*2.5-x2
let a2=x2*0.5+x3
let a3=x3*1.25-x4
let a4=x4*0.75+x5
let a5=x5*1.75-x0
let s0=(a0+a1)*(a2+a3)+(a4+a5)
b[0][0]=s0+0.25
b[0][1]=a0-a1+0.5
b[0][2]=a2+a3-0.5
b[1][0]=a4*a5+1.0
let r0=c[0][0]
let r1=c[0][1]
acc=acc+r0*0.5+r1*0.25+a5
}
acc
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
var w=[[2.25,1.5,-0.75],[-1.5,3.0,2.5]]
let z=step(mut m,mut w,arg(0).int_or(5),0.125)
print("{z.bits()}")
for row in m{
var s=""
for x in row{s+="{x.bits()} "}
print(s)
}
"#;

/// Program with >=16 instructions, >=13 F64 defs, a `List.put2u` chain, and an explicit
/// barrier (a helper call) in the middle of the block to test barrier ordering in `check_schedule`.
const BARRIER_PROG: &str = r#"
fn bump(x:Float)->Float{
var y=x
for _i in 0..4{
y=y*1.125+0.25
}
y
}
fn work(mut b:List[List[Float]],n:Int,q:Float)->Float{
var acc=q
for _t in 0..n{
let x0=b[0][0]
let x1=b[0][1]
let x2=b[0][2]
let x3=b[1][0]
let x4=b[1][1]
let x5=b[1][2]
let a0=x0*1.5+x1
let a1=x1*2.5-x2
let a2=x2*0.5+x3
let a3=x3*1.25-x4
let a4=x4*0.75+x5
let a5=x5*1.75-x0
let c0=a0+a1
let c1=a2+a3
let c2=a4+a5
let mid=bump(c0+c1)
b[0][0]=c0+mid
b[0][1]=c1-mid
b[0][2]=c2+mid
b[1][0]=a0-a3+mid
acc=acc+mid+c2
}
acc
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
let z=work(mut m,arg(0).int_or(5),0.5)
print("{z.bits()}")
"#;

/// Program that reads `b[0][0]`, then overwrites `b[0][0]` via `List.put2u`, then uses the old read `x0`
/// in an F64 arithmetic op, so Mutant 4 (skipping the intervening clobber check in `analyze_remat`)
/// actually rematerializes `x0` across the clobbering store, changing generated machine code and output.
const CLOBBER_PROG: &str = r#"
fn clob(mut b:List[List[Float]],n:Int,q:Float)->Float{
var acc=q
for _t in 0..n{
let x0=b[0][0]
b[0][0]=b[0][1]+2.5
let y=x0*3.0+b[0][1]
acc=acc+y
}
acc
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
let z=clob(mut m,arg(0).int_or(5),0.5)
print("{z.bits()}")
"#;

/// Program with high GP integer register pressure between reading `b[0][0]` and writing `b[0][0]`,
/// so Mutant 6 (omitting `extra` liveness for `put2u_row`) actually changes register allocation and machine code.
const GP_PRESSURE_PROG: &str = r#"
fn gpp(mut b:List[List[Float]],n:Int)->(Float,Int){
var acc=0.0
var isum=0
for i in 0..n{
let x0=b[0][0]
let k0=n.wrap_add(i)
let k1=k0.wrap_mul(3).wrap_add(1)
let k2=k1.wrap_mul(5).wrap_add(2)
let k3=k2.wrap_mul(7).wrap_add(3)
let k4=k3.wrap_mul(11).wrap_add(4)
let k5=k4.wrap_mul(13).wrap_add(5)
let k6=k5.wrap_mul(17).wrap_add(6)
let k7=k6.wrap_mul(19).wrap_add(7)
let k8=k7.wrap_mul(23).wrap_add(8)
let k9=k8.wrap_mul(29).wrap_add(9)
let k10=k9.wrap_mul(31).wrap_add(10)
b[0][0]=x0+1.5
isum=isum.wrap_add(k0).wrap_add(k1).wrap_add(k2).wrap_add(k3).wrap_add(k4).wrap_add(k5).wrap_add(k6).wrap_add(k7).wrap_add(k8).wrap_add(k9).wrap_add(k10)
acc=acc+x0
}
(acc,isum)
}
var m=[[1.25,2.5],[3.5,4.5]]
let r=gpp(mut m,arg(0).int_or(5))
print("{r.0.bits()} {r.1}")
"#;

/// Program that exercises `x op 0.0` and `x op const` (with `RematConst` on RHS of `fbin`)
/// to verify the `LocNone` guard catches Mutant 9 even without `--verify-regs`.
const CONST_RHS_PROG: &str = r#"
fn calc(x:Float,y:Float)->Float{
let a=x*0.0
let b=y+0.0
let c=x-0.0
let d=y*1.5
a+b+c+d
}
let r=calc(-1.5,2.25)
print("{r.bits()}")
"#;

/// `SIQ_SPLIT=1` produces bit-identical output on `bench/ai-written/nbody.sq`, passes `--verify-regs`
/// on x86-64, AArch64 (`linux-arm64`), and RISC-V (`linux-riscv64`), and strictly shrinks the compiled image
/// compared to default (`SIQ_SPLIT` off), so reverting the optimization fails this test.
#[test]
fn split_nbody_correct_verified_and_smaller() {
    let nbody = common::root().join("bench/ai-written/nbody.sq");
    let work = common::scratch("split-nbody");
    let base_exe = work.join("nbody_base.exe");
    let split_exe = work.join("nbody_split.exe");

    let o_base = common::siq_in_env(
        nbody.parent().unwrap(),
        &["build", "nbody.sq", "--verify-regs", "-o", base_exe.to_str().unwrap()],
        "SIQ_SPLIT",
        "".as_ref(),
    );
    assert_eq!(o_base.status, 0, "base build failed: {}{}", o_base.stdout, o_base.stderr);

    let o_split = common::siq_in_env(
        nbody.parent().unwrap(),
        &["build", "nbody.sq", "--verify-regs", "-o", split_exe.to_str().unwrap()],
        "SIQ_SPLIT",
        "1".as_ref(),
    );
    assert_eq!(o_split.status, 0, "split build failed: {}{}", o_split.stdout, o_split.stderr);
    assert!(!o_split.stderr.contains(MARK), "regcheck finding: {}", o_split.stderr);

    // Output must be bit-identical at 1000 steps.
    let out_base = common::run_exe(&base_exe, &["1000"]);
    let out_split = common::run_exe(&split_exe, &["1000"]);
    assert_eq!(out_base.status.code(), Some(0));
    assert_eq!(out_split.status.code(), Some(0));
    assert_eq!(out_base.stdout, out_split.stdout, "nbody output differs under SIQ_SPLIT=1");

    // Cross-target --verify-regs: Linux x86-64, AArch64, RISC-V.
    for target in ["linux", "linux-arm64", "linux-riscv64"] {
        let elf = work.join(format!("nbody_{target}.elf"));
        let o = common::siq_in_env(
            nbody.parent().unwrap(),
            &["build", "nbody.sq", "--target", target, "--verify-regs", "-o", elf.to_str().unwrap()],
            "SIQ_SPLIT",
            "1".as_ref(),
        );
        assert_eq!(o.status, 0, "target {target} failed: {}{}", o.stdout, o.stderr);
        assert!(!o.stderr.contains(MARK), "target {target} finding: {}", o.stderr);
    }

    // With SIQ_SPLIT=1, the Linux x86-64 image of nbody shrinks due to eliminated spills and row loads
    // (fails if SIQ_SPLIT=1 is a no-op / reverted).
    let base_elf = work.join("nbody_base_lin.elf");
    let o_bl = common::siq_in_env(
        nbody.parent().unwrap(),
        &["build", "nbody.sq", "--target", "linux", "-o", base_elf.to_str().unwrap()],
        "SIQ_SPLIT",
        "".as_ref(),
    );
    assert_eq!(o_bl.status, 0);
    let base_len = std::fs::metadata(&base_elf).unwrap().len();
    let split_len = std::fs::metadata(work.join("nbody_linux.elf")).unwrap().len();
    assert!(
        split_len < base_len,
        "expected SIQ_SPLIT=1 Linux ELF ({split_len} B) to be smaller than baseline ({base_len} B)"
    );

    let _ = std::fs::remove_dir_all(&work);
}

/// With `--disable-pass=cell_fwd`, the scheduler's RAW memory edge must preserve write-then-read
/// semantics and pass `check_schedule` (`--verify-regs`).
#[test]
fn split_scheduler_raw_without_cell_fwd() {
    let work = common::scratch("split-raw-nocf");
    let src = work.join("raw.sq");
    std::fs::write(&src, RAW_PROG).unwrap();
    let exe0 = work.join("raw0.exe");
    let exe1 = work.join("raw1.exe");

    let o0 = common::siq_in_env(
        &work,
        &["build", "raw.sq", "--disable-pass=cell_fwd,cell_promote", "--verify-regs", "-o", exe0.to_str().unwrap()],
        "SIQ_SPLIT",
        "".as_ref(),
    );
    assert_eq!(o0.status, 0, "base nocf build failed: {}{}", o0.stdout, o0.stderr);

    let o1 = common::siq_in_env(
        &work,
        &["build", "raw.sq", "--disable-pass=cell_fwd,cell_promote", "--verify-regs", "-o", exe1.to_str().unwrap()],
        "SIQ_SPLIT",
        "1".as_ref(),
    );
    assert_eq!(o1.status, 0, "split nocf build failed: {}{}", o1.stdout, o1.stderr);

    let r0 = common::run_exe(&exe0, &[]);
    let r1 = common::run_exe(&exe1, &[]);
    assert_eq!(r0.status.code(), Some(0));
    assert_eq!(r1.status.code(), Some(0));
    assert_eq!(r0.stdout, r1.stdout, "output differs without cell_fwd under SIQ_SPLIT=1");

    let _ = std::fs::remove_dir_all(&work);
}

/// All 10 real code-mutating cases (`SIQ_SPLIT_MUTANT=1..10`) must be caught by their respective checks
/// (`regcheck.check_split_plan`, `regcheck.check_schedule`, or the `LocNone` codegen guard),
/// and every mutant must alter the generated binary (not merely the checker table).
#[test]
fn regcheck_catches_all_split_mutants() {
    let nbody = common::root().join("bench/ai-written/nbody.sq");
    let work = common::scratch("split-mutants");

    // Baseline SIQ_SPLIT=1 binary of nbody (without --verify-regs) to prove mutants 1..6, 8 change generated code.
    let base_nbody = work.join("nbody_clean.exe");
    let clean = common::siq_in_env(
        nbody.parent().unwrap(),
        &["build", "nbody.sq", "-o", base_nbody.to_str().unwrap()],
        "SIQ_SPLIT",
        "1".as_ref(),
    );
    assert_eq!(clean.status, 0, "clean nbody build failed: {}{}", clean.stdout, clean.stderr);
    let clean_bytes = std::fs::read(&base_nbody).unwrap();

    // Mutants 1, 2, 3, 5, 8 on nbody.sq: must change machine code AND be caught.
    for m in [1, 2, 3, 5, 8] {
        let out_nov = work.join(format!("mut_{m}_nov.exe"));
        let r_nov = std::process::Command::new(common::siq())
            .current_dir(nbody.parent().unwrap())
            .args(["build", "nbody.sq", "-o", out_nov.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", m.to_string())
            .output()
            .expect("failed to invoke siq");
        if r_nov.status.success() {
            let mut_bytes = std::fs::read(&out_nov).unwrap();
            assert!(
                mut_bytes != clean_bytes,
                "mutant {m} did NOT change generated machine code!"
            );
        }

        let out = work.join(format!("mut_{m}.exe"));
        let r = std::process::Command::new(common::siq())
            .current_dir(nbody.parent().unwrap())
            .args(["build", "nbody.sq", "--verify-regs", "-o", out.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", m.to_string())
            .output()
            .expect("failed to invoke siq");
        let text = format!("{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
        let caught = if m == 5 {
            text.contains(CG_MARK) || text.contains(MARK)
        } else {
            text.contains(MARK)
        };
        assert!(
            !r.status.success() && caught,
            "mutant {m} was NOT caught! status={:?}, output={text}",
            r.status.code()
        );
    }

    // Mutants 4 and 6 need more pressure than these programs make on a machine with 32 float registers: there they change no code.
    if cfg!(target_arch = "x86_64") {
        // Mutant 4 (remat_row ignores intervening clobbering List.put2u) on CLOBBER_PROG.
        let clob_sq = work.join("clob.sq");
        std::fs::write(&clob_sq, CLOBBER_PROG).unwrap();
        let clob_clean = work.join("clob_clean.exe");
        let cc = common::siq_in_env(
            &work,
            &["build", "clob.sq", "--disable-pass=cell_promote", "-o", clob_clean.to_str().unwrap()],
            "SIQ_SPLIT",
            "1".as_ref(),
        );
        assert_eq!(cc.status, 0);
        let clob_clean_bytes = std::fs::read(&clob_clean).unwrap();

        let clob_m4_nov = work.join("clob_m4_nov.exe");
        let r4_nov = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(["build", "clob.sq", "--disable-pass=cell_promote", "-o", clob_m4_nov.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", "4")
            .output()
            .expect("failed to invoke siq");
        assert!(r4_nov.status.success());
        assert!(
            std::fs::read(&clob_m4_nov).unwrap() != clob_clean_bytes,
            "mutant 4 did NOT change generated machine code!"
        );

        let clob_m4 = work.join("clob_m4.exe");
        let r4 = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(["build", "clob.sq", "--disable-pass=cell_promote", "--verify-regs", "-o", clob_m4.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", "4")
            .output()
            .expect("failed to invoke siq");
        let text4 = format!("{}{}", String::from_utf8_lossy(&r4.stdout), String::from_utf8_lossy(&r4.stderr));
        assert!(
            !r4.status.success() && text4.contains(MARK) && text4.contains("invalidated by intervening"),
            "mutant 4 was NOT caught by regcheck! status={:?}, output={text4}",
            r4.status.code()
        );

        // Mutant 6 (put2u_row omits extra liveness for cached row) on GP_PRESSURE_PROG.
        let gpp_sq = work.join("gpp.sq");
        std::fs::write(&gpp_sq, GP_PRESSURE_PROG).unwrap();
        let gpp_clean = work.join("gpp_clean.exe");
        let gc = common::siq_in_env(
            &work,
            &["build", "gpp.sq", "--disable-pass=cell_promote", "-o", gpp_clean.to_str().unwrap()],
            "SIQ_SPLIT",
            "1".as_ref(),
        );
        assert_eq!(gc.status, 0);
        let gpp_clean_bytes = std::fs::read(&gpp_clean).unwrap();

        let gpp_m6_nov = work.join("gpp_m6_nov.exe");
        let r6_nov = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(["build", "gpp.sq", "--disable-pass=cell_promote", "-o", gpp_m6_nov.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", "6")
            .output()
            .expect("failed to invoke siq");
        assert!(r6_nov.status.success());
        assert!(
            std::fs::read(&gpp_m6_nov).unwrap() != gpp_clean_bytes,
            "mutant 6 did NOT change generated machine code!"
        );

        let gpp_m6 = work.join("gpp_m6.exe");
        let r6 = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(["build", "gpp.sq", "--disable-pass=cell_promote", "--verify-regs", "-o", gpp_m6.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", "6")
            .output()
            .expect("failed to invoke siq");
        let text6 = format!("{}{}", String::from_utf8_lossy(&r6.stdout), String::from_utf8_lossy(&r6.stderr));
        assert!(
            !r6.status.success() && text6.contains(MARK) && text6.contains("put2u_row"),
            "mutant 6 was NOT caught by regcheck! status={:?}, output={text6}",
            r6.status.code()
        );
    }

    // Mutant 7 (omitted RAW memory edge in schedule_blocks) on RAW_PROG with --disable-pass=cell_fwd,cell_promote.
    let raw_sq = work.join("raw.sq");
    std::fs::write(&raw_sq, RAW_PROG).unwrap();
    let raw_clean = work.join("raw_clean.exe");
    let rc = common::siq_in_env(
        &work,
        &["build", "raw.sq", "--disable-pass=cell_fwd,cell_promote", "-o", raw_clean.to_str().unwrap()],
        "SIQ_SPLIT",
        "1".as_ref(),
    );
    assert_eq!(rc.status, 0);
    let raw_clean_bytes = std::fs::read(&raw_clean).unwrap();

    let raw_m7_nov = work.join("raw_m7_nov.exe");
    let r7_nov = std::process::Command::new(common::siq())
        .current_dir(&work)
        .args(["build", "raw.sq", "--disable-pass=cell_fwd,cell_promote", "-o", raw_m7_nov.to_str().unwrap()])
        .env("SIQ_SPLIT", "1")
        .env("SIQ_SPLIT_MUTANT", "7")
        .output()
        .expect("failed to invoke siq");
    assert!(r7_nov.status.success());
    assert!(
        std::fs::read(&raw_m7_nov).unwrap() != raw_clean_bytes,
        "mutant 7 did NOT change generated machine code!"
    );

    let raw_m7 = work.join("raw_m7.exe");
    let r7 = std::process::Command::new(common::siq())
        .current_dir(&work)
        .args(["build", "raw.sq", "--disable-pass=cell_fwd,cell_promote", "--verify-regs", "-o", raw_m7.to_str().unwrap()])
        .env("SIQ_SPLIT", "1")
        .env("SIQ_SPLIT_MUTANT", "7")
        .output()
        .expect("failed to invoke siq");
    let text7 = format!("{}{}", String::from_utf8_lossy(&r7.stdout), String::from_utf8_lossy(&r7.stderr));
    assert!(
        !r7.status.success() && text7.contains(MARK) && text7.contains("schedule"),
        "mutant 7 was NOT caught by check_schedule! status={:?}, output={text7}",
        r7.status.code()
    );

    // Mutant 9 breaks a path that only the x86-64 code generator has.
    if cfg!(target_arch = "x86_64") {
        // Mutant 9 (fbin skips RematConst on RHS and reads self.loc[y]): caught by LocNone guard even WITHOUT --verify-regs.
        let cr_sq = work.join("const_rhs.sq");
        std::fs::write(&cr_sq, CONST_RHS_PROG).unwrap();
        let cr_m9 = work.join("const_rhs_m9.exe");
        let r9 = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(["build", "const_rhs.sq", "-o", cr_m9.to_str().unwrap()])
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", "9")
            .output()
            .expect("failed to invoke siq");
        let text9 = format!("{}{}", String::from_utf8_lossy(&r9.stdout), String::from_utf8_lossy(&r9.stderr));
        assert!(
            !r9.status.success() && text9.contains(CG_MARK),
            "mutant 9 was NOT caught by LocNone guard! status={:?}, output={text9}",
            r9.status.code()
        );
    }

    // Mutant 10 (schedule_blocks drops barrier edges): caught by check_schedule.
    let bar_sq = work.join("barrier.sq");
    std::fs::write(&bar_sq, BARRIER_PROG).unwrap();
    let bar_clean = work.join("bar_clean.exe");
    let bc = common::siq_in_env(
        &work,
        &["build", "barrier.sq", "--disable-pass=cell_promote", "-o", bar_clean.to_str().unwrap()],
        "SIQ_SPLIT",
        "1".as_ref(),
    );
    assert_eq!(bc.status, 0);
    let bar_clean_bytes = std::fs::read(&bar_clean).unwrap();

    let bar_m10_nov = work.join("bar_m10_nov.exe");
    let r10_nov = std::process::Command::new(common::siq())
        .current_dir(&work)
        .args(["build", "barrier.sq", "--disable-pass=cell_promote", "-o", bar_m10_nov.to_str().unwrap()])
        .env("SIQ_SPLIT", "1")
        .env("SIQ_SPLIT_MUTANT", "10")
        .output()
        .expect("failed to invoke siq");
    assert!(r10_nov.status.success());
    assert!(
        std::fs::read(&bar_m10_nov).unwrap() != bar_clean_bytes,
        "mutant 10 did NOT change generated machine code!"
    );

    let bar_m10 = work.join("bar_m10.exe");
    let r10 = std::process::Command::new(common::siq())
        .current_dir(&work)
        .args(["build", "barrier.sq", "--disable-pass=cell_promote", "--verify-regs", "-o", bar_m10.to_str().unwrap()])
        .env("SIQ_SPLIT", "1")
        .env("SIQ_SPLIT_MUTANT", "10")
        .output()
        .expect("failed to invoke siq");
    let text10 = format!("{}{}", String::from_utf8_lossy(&r10.stdout), String::from_utf8_lossy(&r10.stderr));
    assert!(
        !r10.status.success() && text10.contains(MARK) && text10.contains("schedule"),
        "mutant 10 was NOT caught by check_schedule! status={:?}, output={text10}",
        r10.status.code()
    );

    let _ = std::fs::remove_dir_all(&work);
}

// Deterministic PRNG (xorshift64) for permanent fixed-seed differential fuzz test (<60s).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
    fn pick<'a, T>(&mut self, s: &'a [T]) -> &'a T {
        &s[self.range(s.len())]
    }
}

fn gen_diff_program(seed: u64) -> String {
    const CF: &[&str] = &[
        "0.0", "-0.0", "1.0", "0.01", "-3.5", "1e308", "5e-324",
        "2.5", "1e-300", "(0.0/0.0)", "(1.0/0.0)", "(-1.0/0.0)", "7.25", "0.1",
    ];
    const CI: &[&str] = &[
        "0", "1", "-1", "7", "-42", "1024",
        "9223372036854775807", "(-9223372036854775807-1)",
    ];
    const CF32: &[&str] = &[
        "0.0.to[F32]()", "(-0.0).to[F32]()", "1.0.to[F32]()", "(-3.5).to[F32]()",
        "(0.0/0.0).to[F32]()", "(1.0/0.0).to[F32]()", "0.25.to[F32]()",
    ];
    const FOPS: &[&str] = &["+", "+", "-", "-", "*", "*", "/"];
    const IOPS: &[&str] = &["wrap_add", "wrap_sub", "wrap_mul"];
    const CMPOPS: &[&str] = &["<", "<=", ">", ">=", "==", "!="];

    let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
    let rows = 2 + r.range(3);
    let cols = 2 + r.range(5);
    let mut out = String::new();
    out.push_str(
        "fn mix_h(a:Float,b:Int,c:F32)->Float{\n\
         let x=a+0.0\n\
         let y=c.to[Float]()\n\
         let z=(b&255).to[Float]()*0.01\n\
         if x==x{(x+y)*0.5+z}else{y-z}\n\
         }\n",
    );

    let two_lists = r.range(2) == 1;
    out.push_str("fn kern(mut b:List[List[Float]]");
    if two_lists {
        out.push_str(",mut c:List[List[Float]]");
    }
    out.push_str(",mut ivs:List[Int],mut f32s:List[F32],q:Float,qi:Int,qf:F32)->(Float,Int,F32){\n");
    out.push_str("var acc=q\nvar iacc=qi\nvar facc=qf\n");

    let mut fvars: Vec<String> = vec!["acc".into(), "q".into()];
    let mut ivars: Vec<String> = vec!["iacc".into(), "qi".into()];
    let mut s32vars: Vec<String> = vec!["facc".into(), "qf".into()];

    let pick_cell = |r: &mut Rng, iv: Option<(&str, &str)>| -> String {
        let lst = if two_lists && r.range(2) == 1 { "c" } else { "b" };
        if let Some((i, k)) = iv {
            if r.range(10) < 7 {
                return format!("{lst}[{i}][{k}]");
            }
        }
        format!("{lst}[{}][{}]", r.range(rows), r.range(cols))
    };

    fn ex_f(
        r: &mut Rng,
        dep: usize,
        iv: Option<(&str, &str)>,
        two_lists: bool,
        rows: usize,
        cols: usize,
        fvars: &[String],
        s32vars: &[String],
    ) -> String {
        let x = r.range(100);
        if dep == 0 || x < 18 {
            let y = r.range(100);
            if y < 55 {
                let lst = if two_lists && r.range(2) == 1 { "c" } else { "b" };
                if let Some((i, k)) = iv {
                    if r.range(10) < 7 {
                        return format!("{lst}[{i}][{k}]");
                    }
                }
                return format!("{lst}[{}][{}]", r.range(rows), r.range(cols));
            }
            if y < 80 {
                return r.pick(fvars).clone();
            }
            return (*r.pick(CF)).to_string();
        }
        if x < 26 {
            let a = ex_f(r, dep - 1, iv, two_lists, rows, cols, fvars, s32vars);
            return format!("math.sqrt({a})");
        }
        if x < 33 {
            let a = ex_f(r, dep - 1, iv, two_lists, rows, cols, fvars, s32vars);
            return format!("(-{a})");
        }
        if x < 40 {
            return format!("{}.to[Float]()", r.pick(s32vars));
        }
        let a = ex_f(r, dep - 1, iv, two_lists, rows, cols, fvars, s32vars);
        let b = ex_f(r, dep - 1, iv, two_lists, rows, cols, fvars, s32vars);
        format!("({a}{}{b})", r.pick(FOPS))
    }

    // Straight-line block (exercises scheduler, remat, put2u_row)
    for k in 0..(14 + r.range(12)) {
        let kind = r.range(100);
        if kind < 35 {
            let v = format!("t{k}");
            let dep = 1 + r.range(2);
            let e = ex_f(&mut r, dep, None, two_lists, rows, cols, &fvars, &s32vars);
            out.push_str(&format!("let {v}={e}\n"));
            fvars.push(v);
        } else if kind < 72 {
            let c = pick_cell(&mut r, None);
            let dep = 1 + r.range(2);
            let e = ex_f(&mut r, dep, None, two_lists, rows, cols, &fvars, &s32vars);
            let op = *r.pick(&["=", "=", "+=", "-=", "*="]);
            out.push_str(&format!("{c}{op}{e}\n"));
        } else if kind < 84 {
            let v = format!("ti{k}");
            let a = r.pick(&ivars).clone();
            let b = *r.pick(CI);
            let op = *r.pick(IOPS);
            out.push_str(&format!("let {v}=({a}).{op}({b})\nivs[{}]={v}\n", r.range(cols)));
            ivars.push(v);
        } else if kind < 94 {
            let v = format!("tf{k}");
            let a = r.pick(&s32vars).clone();
            let b = *r.pick(CF32);
            let op = *r.pick(&["+", "-", "*", "/"]);
            out.push_str(&format!("let {v}=({a}{op}{b})\nf32s[{}]={v}\n", r.range(cols)));
            s32vars.push(v);
        } else {
            let iv = r.pick(&ivars).clone();
            let fv = r.pick(&s32vars).clone();
            out.push_str(&format!("acc=mix_h(acc,{iv},{fv})\n"));
        }
    }

    // Loop block
    out.push_str(&format!("for i in 0..{rows}{{\nfor k in 0..{cols}{{\n"));
    for _ in 0..3 {
        let c = pick_cell(&mut r, Some(("i", "k")));
        let e = ex_f(&mut r, 1, Some(("i", "k")), two_lists, rows, cols, &fvars, &s32vars);
        out.push_str(&format!("{c}={e}\n"));
    }
    out.push_str("}\n}\n");

    // Conditional branch with float comparison
    let cmp = *r.pick(CMPOPS);
    let lhs = ex_f(&mut r, 1, None, two_lists, rows, cols, &fvars, &s32vars);
    let rhs = *r.pick(CF);
    out.push_str(&format!("if {lhs}{cmp}{rhs}{{\nacc=acc+{}\n}}\n", r.pick(CF)));

    for v in fvars.iter().skip(2).rev().take(10) {
        out.push_str(&format!("acc=acc+{v}*0.5\n"));
    }
    for v in ivars.iter().skip(2).rev().take(5) {
        out.push_str(&format!("iacc=iacc.wrap_add({v})\n"));
    }
    for v in s32vars.iter().skip(2).rev().take(5) {
        out.push_str(&format!("facc=facc+{v}*0.5.to[F32]()\n"));
    }
    out.push_str("(acc,iacc,facc)\n}\n");

    // Matrix builder + main driver
    let make_mat = |r: &mut Rng| -> String {
        let mut s = String::from("[");
        for i in 0..rows {
            if i > 0 { s.push(','); }
            s.push('[');
            for j in 0..cols {
                if j > 0 { s.push(','); }
                if r.range(4) == 0 {
                    s.push_str(r.pick(CF));
                } else {
                    let v = ((r.next() % 18000) as f64 / 1000.0) - 9.0;
                    s.push_str(&format!("{v:.3}"));
                }
            }
            s.push(']');
        }
        s.push(']');
        s
    };

    let m0 = make_mat(&mut r);
    let w0 = make_mat(&mut r);
    out.push_str(&format!("var m={m0}\nvar w={w0}\n"));
    if r.range(3) == 0 {
        out.push_str("m[1]=m[0]\n");
    }
    let mut il = String::from("[");
    let mut fl = String::from("[");
    for j in 0..cols {
        if j > 0 { il.push(','); fl.push(','); }
        il.push_str(r.pick(CI));
        fl.push_str(r.pick(CF32));
    }
    il.push(']');
    fl.push(']');
    out.push_str(&format!("var il={il}\nvar fl={fl}\n"));
    out.push_str("for _n in 0..2{\nlet z=kern(mut m");
    if two_lists {
        out.push_str(",mut w");
    }
    out.push_str(&format!(",mut il,mut fl,{},{},{})\n", r.pick(CF), r.pick(CI), r.pick(CF32)));
    out.push_str(
        "let zf=z.0\n\
         let z3=z.2.to[Float]()\n\
         print((if zf!=zf{\"nan\"}else{\"{zf.bits()}\"})+\" {z.1} \"+(if z3!=z3{\"nan\"}else{\"{z3.bits()}\"}))\n\
         }\n\
         for row in m{\nvar s=\"\"\nfor x in row{s+=(if x!=x{\"nan\"}else{\"{x.bits()}\"})+\" \"}\nprint(s)\n}\n\
         var si=\"\"\nfor x in il{si+=\"{x} \"}\nprint(si)\n\
         var sf=\"\"\nfor x in fl{let d=x.to[Float]()\nsf+=(if d!=d{\"nan\"}else{\"{d.bits()}\"})+\" \"}\nprint(sf)\n",
    );
    out
}

/// Permanent fixed-seed differential fuzz test (<60s): compiles and runs 16 deterministic random programs
/// covering Float edge cases (0.0, -0.0, NaN, +-Inf, subnormals), Int (MIN/MAX), F32, loops, calls,
/// multiple lists, shared rows, and `--disable-pass=cell_fwd`, comparing SIQ_SPLIT off vs SIQ_SPLIT=1 + --verify-regs.
#[test]
fn split_differential_fuzz_fixed_seed() {
    let seeds: Vec<u64> = (1..=16).collect();
    let results = common::parallel(&seeds, |&seed| {
        let work = common::scratch(&format!("split-fuzz-{seed}"));
        let sq = work.join("p.sq");
        std::fs::write(&sq, gen_diff_program(seed)).unwrap();
        let exe0 = work.join("p0.exe");
        let exe1 = work.join("p1.exe");

        let mut args0 = vec!["build", "p.sq", "--verify-regs", "-o", exe0.to_str().unwrap()];
        let mut args1 = vec!["build", "p.sq", "--verify-regs", "-o", exe1.to_str().unwrap()];
        if seed % 4 == 0 {
            args0.push("--disable-pass=cell_fwd");
            args1.push("--disable-pass=cell_fwd");
        }

        let o0 = common::siq_in_env(&work, &args0, "SIQ_SPLIT", "".as_ref());
        if o0.status != 0 {
            let _ = std::fs::remove_dir_all(&work);
            return Err(format!("seed {seed}: base build failed: {}{}", o0.stdout, o0.stderr));
        }
        let o1 = common::siq_in_env(&work, &args1, "SIQ_SPLIT", "1".as_ref());
        if o1.status != 0 {
            let _ = std::fs::remove_dir_all(&work);
            return Err(format!("seed {seed}: split build failed: {}{}", o1.stdout, o1.stderr));
        }

        let r0 = common::run_exe(&exe0, &[]);
        let r1 = common::run_exe(&exe1, &[]);
        let _ = std::fs::remove_dir_all(&work);
        if r0.status.code() != r1.status.code() || r0.stdout != r1.stdout || r0.stderr != r1.stderr {
            return Err(format!(
                "seed {seed}: output mismatch! status={:?}/{:?}",
                r0.status.code(),
                r1.status.code()
            ));
        }
        Ok(())
    });
    let errs: Vec<String> = results.into_iter().filter_map(|r| r.err()).collect();
    assert!(errs.is_empty(), "{}", errs.join("\n"));
}

const PAIRED_WAR_PROG: &str = r#"
fn step(mut b:List[List[Float]],n:Int,q:Float)->Float{
var acc=q
for _t in 0..n{
let x0=b[0][0]
let x2=b[0][2]
let x3=b[1][0]
let x4=b[1][1]
let x5=b[1][2]
let a0=x0*1.5+x2
let a1=x2*2.5-x3
let a2=x3*0.5+x4
let a3=x4*1.25-x5
let a4=x5*0.75+x0
let a5=a0+a1+a2+a3+a4
let x1=b[0][1]
b[0][0]=a0+0.25
b[0][1]=a5+1.5
b[0][2]=a1-0.5
b[1][0]=a2+a3
acc=acc+x1*2.0+a4
}
acc
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
let z=step(mut m,arg(0).int_or(5),0.125)
print("{z.bits()} {m[0][1].bits()}")
"#;

const PAIRED_WAW_PROG: &str = r#"
fn step(mut b:List[List[Float]],mut c:List[List[Float]],n:Int,q:Float)->Float{
var acc=q
for _t in 0..n{
let x0=b[0][0]
let x1=b[0][1]
let x2=b[0][2]
let x3=b[1][0]
let x4=b[1][1]
let x5=b[1][2]
let a0=x0*1.5+x1
let a1=x1*2.5-x2
let a2=x2*0.5+x3
let a3=x3*1.25-x4
let a4=x4*0.75+x5
let a5=a0*a1+a2*a3+a4
let c0=q+1.25
let c1=q-0.75
b[0][0]=a5+0.25
b[0][1]=a0+a1
b[0][2]=a2+a3
c[0][0]=c0
c[0][1]=c1
acc=acc+a4
}
acc
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
var w=[[2.25,1.5,-0.75],[-1.5,3.0,2.5]]
let z=step(mut m,mut w,arg(0).int_or(5),0.125)
print("{z.bits()} {m[0][0].bits()} {w[0][0].bits()}")
"#;

const PAIRED_MISCLASS_PROG: &str = r#"
fn step(mut b:List[List[Float]],n:Int,q:Float)->(Float,Int){
var acc=q
var isum=0
for i in 0..n{
let x0=b[0][0]
let x1=b[0][1]
let x2=b[0][2]
let x3=b[1][0]
let x4=b[1][1]
let x5=b[1][2]
let a0=x0*1.5+x1
let a1=x1*2.5-x2
let a2=x2*0.5+x3
let a3=x3*1.25-x4
let a4=x4*0.75+x5
let a5=a0+a1+a2+a3+a4
b[0][0]=a0+0.25
b[0][1]=a1-0.5
let chk=isum+i+1
b[0][2]=a2+a3
b[1][0]=a4+a5
isum=chk
acc=acc+a5
}
(acc,isum)
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
let z=step(mut m,arg(0).int_or(5),0.125)
print("{z.0.bits()} {z.1}")
"#;

/// Decisive independence test (Task B): inject the exact same bug into BOTH `schedule_blocks_ex`
/// and the legacy rule-copying checker (`SIQ_SPLIT_OLD_CHECK=1`) for 4 distinct bug classes
/// (11=WAR, 12=RAW, 13=WAW, 14=misclassification). Every bug must change generated machine code,
/// at least one must change program output, the legacy checker must stay SILENT, and the new
/// independent concrete-memory checker must CATCH every single one.
#[test]
fn independent_schedule_verifier_catches_paired_bugs() {
    let work = common::scratch("split-paired-mutants");
    let cases: &[(u32, &str, &str, &[&str], bool)] = &[
        (11, "war", PAIRED_WAR_PROG, &["--disable-pass=cell_fwd,cell_promote"], true),
        (12, "raw", RAW_PROG, &["--disable-pass=cell_fwd,cell_promote"], false),
        (13, "waw", PAIRED_WAW_PROG, &["--disable-pass=cell_promote"], false),
        (14, "misclass", PAIRED_MISCLASS_PROG, &["--disable-pass=cell_promote"], false),
    ];
    let mut any_output_changed = false;
    for &(mut_id, label, src, extra_flags, expect_output_change) in cases {
        let sq = work.join(format!("{label}.sq"));
        std::fs::write(&sq, src).unwrap();

        // 1. Clean build (no mutant, no verify-regs)
        let clean_exe = work.join(format!("{label}_clean.exe"));
        let mut args_clean = vec!["build", sq.to_str().unwrap()];
        args_clean.extend_from_slice(extra_flags);
        args_clean.extend_from_slice(&["-o", clean_exe.to_str().unwrap()]);
        let rc = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(&args_clean)
            .env("SIQ_SPLIT", "1")
            .output()
            .expect("failed to invoke siq");
        assert!(rc.status.success(), "{label}: clean build failed: {}", String::from_utf8_lossy(&rc.stderr));
        let clean_bytes = std::fs::read(&clean_exe).unwrap();
        let clean_out = common::run_exe(&clean_exe, &[]);

        // 2. Mutated build (no verify-regs): MUST change machine code!
        let mut_exe = work.join(format!("{label}_mut.exe"));
        let mut args_mut = vec!["build", sq.to_str().unwrap()];
        args_mut.extend_from_slice(extra_flags);
        args_mut.extend_from_slice(&["-o", mut_exe.to_str().unwrap()]);
        let rm = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(&args_mut)
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", mut_id.to_string())
            .output()
            .expect("failed to invoke siq");
        assert!(rm.status.success(), "{label}: mutated build failed: {}", String::from_utf8_lossy(&rm.stderr));
        let mut_bytes = std::fs::read(&mut_exe).unwrap();
        assert!(mut_bytes != clean_bytes, "paired mutant {mut_id} ({label}) did NOT change generated machine code!");
        let mut_out = common::run_exe(&mut_exe, &[]);
        if mut_out.stdout != clean_out.stdout || mut_out.status.code() != clean_out.status.code() {
            any_output_changed = true;
        }
        if expect_output_change {
            assert!(
                mut_out.stdout != clean_out.stdout,
                "paired mutant {mut_id} ({label}) was expected to change program output, but output stayed identical: {}",
                String::from_utf8_lossy(&clean_out.stdout)
            );
        }

        // 3. Legacy rule-copying checker with the SAME bug: MUST STAY SILENT!
        let old_exe = work.join(format!("{label}_old.exe"));
        let mut args_old = vec!["build", sq.to_str().unwrap(), "--verify-regs"];
        args_old.extend_from_slice(extra_flags);
        args_old.extend_from_slice(&["-o", old_exe.to_str().unwrap()]);
        let ro = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(&args_old)
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", mut_id.to_string())
            .env("SIQ_SPLIT_OLD_CHECK", "1")
            .output()
            .expect("failed to invoke siq");
        assert!(
            ro.status.success(),
            "legacy checker should have been SILENT on paired mutant {mut_id} ({label}), but failed: {}{}",
            String::from_utf8_lossy(&ro.stdout),
            String::from_utf8_lossy(&ro.stderr)
        );

        // 4. New independent concrete-memory checker: MUST CATCH IT!
        let new_exe = work.join(format!("{label}_new.exe"));
        let mut args_new = vec!["build", sq.to_str().unwrap(), "--verify-regs"];
        args_new.extend_from_slice(extra_flags);
        args_new.extend_from_slice(&["-o", new_exe.to_str().unwrap()]);
        let rn = std::process::Command::new(common::siq())
            .current_dir(&work)
            .args(&args_new)
            .env("SIQ_SPLIT", "1")
            .env("SIQ_SPLIT_MUTANT", mut_id.to_string())
            .output()
            .expect("failed to invoke siq");
        let text = format!("{}{}", String::from_utf8_lossy(&rn.stdout), String::from_utf8_lossy(&rn.stderr));
        assert!(
            !rn.status.success() && text.contains(MARK) && text.contains("concrete check failed"),
            "new independent verifier did NOT catch paired mutant {mut_id} ({label})! status={:?}, output={text}",
            rn.status.code()
        );
    }
    assert!(any_output_changed, "at least one paired mutant must change program output");
    let _ = std::fs::remove_dir_all(&work);
}

const HIGH_INDEX_PROG: &str = r#"
fn step(mut b:List[List[Float]],n:Int,q:Float)->Float{
var acc=q
for _t in 0..n{
let x0=b[0][0]
let x2=b[0][2]
let x3=b[1][0]
let x4=b[1][1]
let x5=b[1][IDX]
let a0=x0*1.5+x2
let a1=x2*2.5-x3
let a2=x3*0.5+x4
let a3=x4*1.25-x5
let a4=x5*0.75+x0
let a5=a0+a1+a2+a3+a4
let x1=b[0][1]
b[0][0]=a0+0.25
b[0][1]=a5+1.5
b[0][2]=a1-0.5
b[1][0]=a2+a3
acc=acc+x1*2.0+a4
}
acc
}
var m=[[1.25,-2.5,3.75],[0.5,4.0,-1.5]]
for i in 0..600{
m[1].push(i.to[Float]()*0.01)
}
let z=step(mut m,arg(0).int_or(5),0.125)
print("{z.bits()} {m[0][1].bits()}")
"#;

/// The lists that `check_schedule` invents hold every constant index of the block. They ended at 64 elements once: a block that reads a
/// larger index stopped both runs at that read, nothing was compared, and a wrong schedule passed.
#[test]
fn schedule_check_sees_blocks_with_large_indexes() {
    let work = common::scratch("split-high-index");
    for idx in [2, 64, 66, 100, 511] {
        let sq = work.join(format!("high{idx}.sq"));
        std::fs::write(&sq, HIGH_INDEX_PROG.replace("IDX", &idx.to_string())).unwrap();
        let build = |mutant: &str| {
            let exe = work.join(format!("high{idx}_{mutant}.exe"));
            let r = std::process::Command::new(common::siq())
                .current_dir(&work)
                .args(["build", sq.to_str().unwrap(), "--verify-regs", "--disable-pass=cell_fwd,cell_promote", "-o", exe.to_str().unwrap()])
                .env("SIQ_SPLIT", "1")
                .env("SIQ_SPLIT_MUTANT", mutant)
                .output()
                .expect("failed to invoke siq");
            (r.status.success(), format!("{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr)))
        };
        let (ok, text) = build("0");
        assert!(ok && !text.contains(MARK), "index {idx}: the correct schedule is refused: {text}");
        let (ok, text) = build("11");
        assert!(!ok && text.contains("concrete check failed"), "index {idx}: the wrong schedule passed: {text}");
    }
    let _ = std::fs::remove_dir_all(&work);
}
