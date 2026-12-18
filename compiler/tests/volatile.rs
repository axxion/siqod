//! 9.584: `Ptr.read_volatile` and `Ptr.write_volatile`, the accesses to memory-mapped registers that the optimizer must not drop, repeat, merge,
//! hoist or reorder. Audit of the day the pair was added: no pass of `selfhost/src/opt.sq` knows a `Ptr` access (the lists that decide what may be
//! removed, merged or hoisted, `pure_builtins`, `hoistable`, `cse`, name only `len`, `index` and arithmetic), so a plain `read` and `write` were
//! already left alone; the pair is the promise that stays true when a pass for plain accesses is added, and the code generator emits exactly one
//! access of the width of the type for each. Tested here: (1) a loop whose condition is a volatile read of an address that its own body changes
//! through a second pointer ends, on the interpreter and as a native program, with the same output; (2) in an image, two stores to one address are
//! two stores in the order written, on both sides of an instruction; the loads of a loop stay in the loop; (3) a type that is not one access
//! (a struct, a float) is refused.

mod common;

const ALIAS: &str = "fn main() !unsafe {\nunsafe {\nlet p:Ptr[U32] = Ptr.alloc(1)\nlet q:Ptr[U32] = Ptr.from_addr(p.addr())\nvar n = 0\nwhile p.read_volatile() == 0 {\nn += 1\nif n == 3 {\nq.write_volatile(1)\n}\n}\nio.print(\"left the loop after {n}\")\nq.write_volatile(7)\nq.write_volatile(9)\nio.print(\"{p.read_volatile()} {p.read_volatile() + 1}\")\nlet b:Ptr[U8] = Ptr.alloc(1)\nb.write_volatile(200)\nio.print(\"{b.read_volatile()}\")\np.free()\nb.free()\n}\n}\n";

const WANT: &str = "left the loop after 3\n9 10\n200\n";

#[test]
fn a_loop_over_a_volatile_read_is_not_hoisted() {
    // The interpreter reads where it is told.
    assert_eq!(common::interp(ALIAS).unwrap(), WANT);
    // The native program: a hoisted read would never see the store through `q` and the loop would not end (the test harness stops it).
    let exe = common::build_exe("alias.sq", ALIAS, &[]).expect("builds");
    let o = common::run_exe(&exe, &[]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), WANT);
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() || needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

/// Where a `mov r32, imm32` of `imm` (B8 to BF) starts in `hay` at or after `from`: the register is the allocator's choice.
fn find_mov_imm(hay: &[u8], imm: u32, from: usize) -> Option<usize> {
    let le = imm.to_le_bytes();
    (from..hay.len().saturating_sub(4)).find(|&i| (0xB8..=0xBF).contains(&hay[i]) && hay[i + 1..i + 5] == le)
}

#[test]
fn two_stores_to_one_address_are_two_stores() {
    // `mov eax, 0x5A5A` and `mov eax, 0xA5A5` for the two values, each followed by the store of 4 bytes through the pointer, with `cli` between
    // them and `hlt` after; the same value stored twice stays twice.
    let src = "use std.x86\n\nfn f(p:Ptr[U32]) !ring0 !unsafe {\nunsafe {\np.write_volatile(23130)\np.write_volatile(42405)\nx86.cli()\np.write_volatile(42405)\nlet v = p.read_volatile()\nlet w = p.read_volatile()\nx86.out32(0x380, v + w)\n}\n}\n\nfn main() !ring0 !unsafe {\nunsafe {\nf(Ptr.from_addr(4096))\n}\n}\n";
    for target in ["freestanding", "uefi-x86_64"] {
        let img = match common::build_target("t.sq", src, target, false) {
            Some(Ok(b)) => b,
            other => panic!("not built for {target}: {:?}", other.map(|r| r.err())),
        };
        let a = find_mov_imm(&img, 0x5A5A, 0).expect("the first store's value");
        let b = find_mov_imm(&img, 0xA5A5, a + 5).expect("the second store's value");
        let c = find(&img, &[0xFA], b).expect("cli");
        let d = find_mov_imm(&img, 0xA5A5, c).expect("the store after cli");
        assert!(d > c && c > b && b > a);
        // Two loads of the same address are two loads: `mov eax, [rcx]` (8B 01) twice after the last store.
        let load = [0x8B, 0x01];
        let l1 = find(&img, &load, d).expect("the first load");
        let l2 = find(&img, &load, l1 + 2).expect("the second load");
        assert!(l2 > l1, "{target}");
    }
}

#[test]
fn a_type_that_is_not_one_access_is_refused() {
    for ty in ["Float", "(Int, Int)"] {
        let src = format!("fn main() !unsafe {{\nunsafe {{\nlet p:Ptr[{ty}] = Ptr.null()\nlet _x = p.read_volatile()\n}}\n}}\n");
        match common::build_target("t.sq", &src, "freestanding", false) {
            Some(Err(errs)) => assert!(errs.iter().any(|e| e.contains("read_volatile") || e.contains("E0481")), "{ty}: {errs:?}"),
            Some(Ok(_)) => panic!("{ty}: built"),
            None => {}
        }
    }
}

#[test]
fn volatile_accesses_are_unsafe_effects() {
    let (ok, err) = common::check("pub fn f(p:Ptr[U32]) -> U32 {\np.read_volatile()\n}\n");
    assert!(!ok && err.contains("E0440") && err.contains("!unsafe"), "{err}");
    let (ok, err) = common::check("pub fn f(p:Ptr[U32]) !unsafe {\nunsafe {\np.write_volatile(1)\n}\n}\n");
    assert!(ok, "{err}");
}
