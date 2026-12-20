//! The per-process capability table of the SiqodOS kernel (`os/kernel/src/main.sq`) is sized by four places that must say the same thing:
//! `CS_SLOTS` x `CS_STRIDE` = `PROC_CS_WORDS` words a process, `cspace_pid_offset` (the start of each process in the table), the allocation
//! of the table (`PROC_MAX` x `PROC_CS_WORDS`) and the bound of a slot number in a handle (`slot_u>=` and `dec.0>=`). The H6 driver work
//! grew the table from 10 to 16 slots and forgot the offsets once (the first child exit then cleared the slots of the next process); a number
//! that differs in one of the four is a hole that no QEMU phase may show. This test reads the source text and fails when they disagree.

mod common;

fn main_sq() -> String {
    let p = common::root().join("os/kernel/src/main.sq");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The number after `const NAME:Int=`.
fn konst(src: &str, name: &str) -> i64 {
    let key = format!("const {name}:Int=");
    let at = src.find(&key).unwrap_or_else(|| panic!("const {name} is not in main.sq"));
    let rest = &src[at + key.len()..];
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().unwrap_or_else(|_| panic!("const {name} is not a number"))
}

/// The numbers that follow `needle` in every place it occurs.
fn numbers_after(src: &str, needle: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = src[from..].find(needle) {
        let rest = &src[from + i + needle.len()..];
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end > 0 {
            out.push(rest[..end].parse().unwrap());
        }
        from += i + needle.len();
    }
    out
}

/// `Ok` when the four sizes of the table agree in `src`, else what is wrong.
fn check(src: &str) -> Result<(), String> {
    let slots = konst(src, "CS_SLOTS");
    let stride = konst(src, "CS_STRIDE");
    let procs = konst(src, "PROC_MAX");
    let words = konst(src, "PROC_CS_WORDS");
    if slots * stride != words {
        return Err(format!("PROC_CS_WORDS ({words}) must be CS_SLOTS ({slots}) x CS_STRIDE ({stride})"));
    }
    if slots > 16 {
        return Err(format!("a handle holds a slot number in four bits (`u64_to_cs_slot`): CS_SLOTS is {slots}"));
    }

    // cspace_pid_offset: `if pid==0{0}else if pid==1{W}else if pid==2{2W}...else{(PROC_MAX-1)W}`
    let at = src.find("fn cspace_pid_offset").ok_or("cspace_pid_offset is missing")?;
    let body_start = src[at..].find('\n').unwrap() + at + 1;
    let body_end = src[body_start..].find("\n}").unwrap() + body_start;
    let body = &src[body_start..body_end];
    let mut seen = 0;
    for part in body.split("else if ") {
        let part = part.trim_start_matches("if ");
        if let Some(rest) = part.strip_prefix("pid==") {
            let pid_end = rest.find('{').unwrap();
            let pid: i64 = rest[..pid_end].parse().unwrap();
            let off_end = rest.find('}').unwrap();
            let off: i64 = rest[pid_end + 1..off_end].parse().unwrap();
            if off != pid * words {
                return Err(format!("cspace_pid_offset: process {pid} starts at {off}, expected {}", pid * words));
            }
            seen += 1;
        }
    }
    if seen != procs - 1 {
        return Err(format!("cspace_pid_offset names {seen} processes below the last, expected {}", procs - 1));
    }
    let last = body.rsplit("else{").next().unwrap();
    let last: i64 = last[..last.find('}').unwrap()].parse().unwrap();
    if last != (procs - 1) * words {
        return Err(format!("the last process (pid {}) starts at {last}, expected {}", procs - 1, (procs - 1) * words));
    }

    // The allocation of the table.
    let key = "let proc_cs_tbl:Ptr[U64]=Ptr.alloc(";
    let alloc = src.find(key).ok_or("the allocation of proc_cs_tbl is missing")?;
    let arg_start = alloc + key.len();
    let arg = &src[arg_start..arg_start + src[arg_start..].find(')').unwrap()];
    let size: i64 = if arg == "PROC_MAX*PROC_CS_WORDS" { procs * words } else { arg.parse().map_err(|_| format!("proc_cs_tbl size `{arg}`"))? };
    if size != procs * words {
        return Err(format!("proc_cs_tbl is {size} words, expected PROC_MAX x PROC_CS_WORDS = {}", procs * words));
    }

    // The bound of a slot number in a handle, wherever one is decoded.
    let mut bounds = numbers_after(src, "slot_u>=");
    bounds.extend(numbers_after(src, "dec.0>="));
    if bounds.len() < 2 {
        return Err("the slot bounds of the handle decoders were not found".to_string());
    }
    for b in bounds {
        if b != slots {
            return Err(format!("a handle decoder accepts slots below {b}, the table has {slots}"));
        }
    }
    Ok(())
}

#[test]
fn the_four_sizes_of_the_capability_table_agree() {
    if let Err(e) = check(&main_sq()) {
        panic!("{e}");
    }
}

#[test]
fn the_check_fails_on_each_mistake_it_is_for() {
    let src = main_sq();
    let words = konst(&src, "PROC_CS_WORDS");
    let slots = konst(&src, "CS_SLOTS");
    // A stride left at the old 50 for the later processes (the bug of the first H6 run).
    let wrong = src.replacen(&format!("else if pid==1{{{words}}}"), "else if pid==1{50}", 1);
    assert_ne!(wrong, src, "the offset of process 1 was not found in the form the test expects");
    assert!(check(&wrong).unwrap_err().contains("cspace_pid_offset"));
    // PROC_CS_WORDS that is not CS_SLOTS x CS_STRIDE.
    let wrong = src.replacen(&format!("const PROC_CS_WORDS:Int={words}"), &format!("const PROC_CS_WORDS:Int={}", words - 5), 1);
    assert!(check(&wrong).unwrap_err().contains("must be CS_SLOTS"));
    // A table allocated for fewer words than 16 processes need.
    let wrong = src.replacen("Ptr.alloc(PROC_MAX*PROC_CS_WORDS)", "Ptr.alloc(800)", 1);
    assert_ne!(wrong, src, "the allocation of proc_cs_tbl was not found in the form the test expects");
    assert!(check(&wrong).unwrap_err().contains("proc_cs_tbl"));
    // A handle decoder that still accepts the old number of slots.
    let wrong = src.replacen(&format!("slot_u>={slots}"), "slot_u>=10", 1);
    assert_ne!(wrong, src);
    assert!(check(&wrong).unwrap_err().contains("handle decoder"));
}
