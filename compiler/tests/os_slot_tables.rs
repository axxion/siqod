//! Features of the SiqodOS kernel that were written apart (the preload table of the ESP programs, the words of the global-state block, the
//! doorbell operation numbers and the capability kinds) each claim numbers out of a shared space, and two claims of the same number are a
//! silent fault: the second feature reads or overwrites the first one's data and no QEMU phase may show it. The wave of eight outside
//! features (H1 to H7, I1, I3, I6) collided on the ESP slot, the global-state words 440 and 441 and the capability kinds 15 and 16, and the
//! collisions were found by reading. This test reads the source text and fails when two claims meet or a table is smaller than its highest
//! user.

mod common;

use std::collections::BTreeMap;

fn read(rel: &str) -> String {
    let p = common::root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn kernel_sources() -> Vec<(String, String)> {
    let dir = common::root().join("os/kernel/src");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "sq") {
            out.push((p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(&p).unwrap()));
        }
    }
    out.sort();
    out
}

/// The number after `const NAME:TYPE=`.
fn konst(src: &str, name: &str) -> i64 {
    for key in [format!("const {name}:Int="), format!("const {name}:U64=")] {
        if let Some(at) = src.find(&key) {
            let rest = &src[at + key.len()..];
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            return rest[..end].parse().unwrap_or_else(|_| panic!("const {name} is not a number"));
        }
    }
    panic!("const {name} is not in the source");
}

/// The body of `fn name(`: from the line after the signature to the `}` line that ends the function.
fn body<'a>(src: &'a str, name: &str) -> &'a str {
    let at = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name} is missing"));
    let start = src[at..].find('\n').unwrap() + at + 1;
    // the source is not indented, so the end of the function is the first `}` line that a new item follows
    let mut from = start;
    loop {
        let close = src[from..].find("\n}\n").map(|i| i + from).unwrap_or_else(|| panic!("fn {name} has no end"));
        let next = &src[close + 3..];
        if ["pub fn ", "fn ", "///", "test", "const ", "pub const ", "@"].iter().any(|p| next.starts_with(p)) || next.is_empty() {
            return &src[start..close];
        }
        from = close + 3;
    }
}

/// The pairs `(name, slot)` of `esp_slot_for`: `name=="X"{N}`.
fn slot_for(src: &str) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    for part in body(src, "esp_slot_for").split("name==\"").skip(1) {
        let q = part.find('"').unwrap();
        let name = part[..q].to_string();
        let rest = &part[q + 1..];
        let open = rest.find('{').unwrap();
        let close = rest.find('}').unwrap();
        out.push((name, rest[open + 1..close].parse().unwrap()));
    }
    out
}

/// The pairs `(name, slot)` of `esp_name_for`: `slot==N{"X"}`.
fn name_for(src: &str) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    for part in body(src, "esp_name_for").split("slot==").skip(1) {
        let open = part.find('{').unwrap();
        let slot: i64 = part[..open].parse().unwrap();
        let rest = &part[open + 1..];
        if let Some(q1) = rest.find('"') {
            let q2 = rest[q1 + 1..].find('"').unwrap() + q1 + 1;
            if q2 > q1 + 1 {
                out.push((rest[q1 + 1..q2].to_string(), slot));
            }
        }
    }
    out
}

/// `Ok` when the preload table is consistent, else what is wrong.
fn check_esp(src: &str) -> Result<(), String> {
    let slots = konst(src, "ESP_SLOTS");
    let by_name = slot_for(src);
    let by_slot = name_for(src);
    let mut seen: BTreeMap<i64, &str> = BTreeMap::new();
    for (n, s) in &by_name {
        if *s < 0 || *s >= slots {
            return Err(format!("program `{n}` has ESP slot {s}, the table has {slots} slots"));
        }
        if let Some(other) = seen.insert(*s, n) {
            return Err(format!("programs `{other}` and `{n}` both claim ESP slot {s}"));
        }
    }
    let mut a = by_name.clone();
    let mut b = by_slot.clone();
    a.sort();
    b.sort();
    if a != b {
        return Err("esp_slot_for and esp_name_for disagree".to_string());
    }
    for extra in ["ESP_SLOT_TESTCA", "ESP_SLOT_RECOVERY"] {
        let s = konst(src, extra);
        if s >= slots {
            return Err(format!("{extra} is {s}, the table has {slots} slots"));
        }
        if extra == "ESP_SLOT_TESTCA" {
            if let Some(n) = seen.get(&s) {
                return Err(format!("{extra} ({s}) is also the slot of `{n}`"));
            }
        } else if seen.get(&s) != Some(&"recovery") {
            return Err(format!("{extra} ({s}) is not the slot of `recovery`"));
        }
    }
    if !src.contains("Ptr.alloc(ESP_SLOTS*3)") {
        return Err("preload_esp_elfs does not allocate ESP_SLOTS x 3 words".to_string());
    }
    if !src.contains("while esp_i<ESP_SLOTS{") || !src.contains("while idx<ESP_SLOTS{") {
        return Err("a loop over the preload table does not stop at ESP_SLOTS".to_string());
    }
    Ok(())
}

/// The words of the global-state block from 400 up: `(name, word, file)`. Two names for one word are allowed only when they are the same
/// word on purpose (the TSS page, which `drv_live` names for itself).
fn gs_words() -> Vec<(String, i64, String)> {
    let mut out = Vec::new();
    for (file, src) in kernel_sources() {
        for line in src.lines() {
            let l = line.trim_start();
            let l = l.strip_prefix("pub ").unwrap_or(l);
            if let Some(rest) = l.strip_prefix("const GS_") {
                if let Some((name, tail)) = rest.split_once(':') {
                    if let Some((_, num)) = tail.split_once('=') {
                        let end = num.find(|c: char| !c.is_ascii_digit()).unwrap_or(num.len());
                        if let Ok(n) = num[..end].parse::<i64>() {
                            if n >= 400 {
                                out.push((format!("GS_{name}"), n, file.clone()));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn check_gs(words: &[(String, i64, String)]) -> Result<(), String> {
    let mut seen: BTreeMap<i64, &str> = BTreeMap::new();
    for (name, n, file) in words {
        if *n >= 512 {
            return Err(format!("{name} ({file}) is word {n}, the block has 512 words"));
        }
        if let Some(other) = seen.insert(*n, name) {
            let alias = matches!((other, name.as_str()), ("GS_TSS_PA", "GS_TSS_PA_OFF") | ("GS_TSS_PA_OFF", "GS_TSS_PA"));
            if !alias {
                return Err(format!("{other} and {name} both claim global-state word {n}"));
            }
        }
    }
    Ok(())
}

/// The numbers each `if` of `op_required` claims: `op==N`, `op>=A and op<=B`, joined by `or`.
fn op_claims(cspace: &str) -> Vec<(String, Vec<i64>)> {
    let mut out = Vec::new();
    for line in body(cspace, "op_required").lines() {
        let l = line.trim();
        let Some(cond) = l.strip_prefix("if ").and_then(|c| c.strip_suffix('{')) else { continue };
        if !cond.contains("op") {
            continue;
        }
        let mut nums = Vec::new();
        for alt in cond.split(" or ") {
            if let Some((lo, hi)) = alt.split_once(" and ") {
                let lo: i64 = lo.trim().trim_start_matches("op>=").parse().unwrap();
                let hi: i64 = hi.trim().trim_start_matches("op<=").parse().unwrap();
                nums.extend(lo..=hi);
            } else if let Some(n) = alt.trim().strip_prefix("op==") {
                nums.push(n.parse().unwrap());
            }
        }
        out.push((cond.to_string(), nums));
    }
    out
}

fn check_ops(cspace: &str) -> Result<(), String> {
    let claims = op_claims(cspace);
    if claims.len() < 20 {
        return Err(format!("only {} claims were found in op_required", claims.len()));
    }
    let mut seen: BTreeMap<i64, String> = BTreeMap::new();
    for (cond, nums) in claims {
        for n in nums {
            if let Some(other) = seen.insert(n, cond.clone()) {
                return Err(format!("doorbell op {n} is claimed by `{other}` and by `{cond}`"));
            }
        }
    }
    Ok(())
}

/// The capability kinds: unique, and the loops of the policy tests reach the highest one.
fn check_kinds(cspace: &str, policy: &str) -> Result<(), String> {
    let mut seen: BTreeMap<i64, String> = BTreeMap::new();
    for line in cspace.lines() {
        if let Some(rest) = line.strip_prefix("pub const KIND_") {
            if let Some((name, tail)) = rest.split_once(":U64=") {
                let n: i64 = tail.trim().parse().unwrap();
                if let Some(other) = seen.insert(n, name.to_string()) {
                    return Err(format!("capability kinds {other} and {name} are both {n}"));
                }
            }
        }
    }
    let top = *seen.keys().max().unwrap();
    for line in policy.lines() {
        if let Some(b) = line.strip_prefix("while k<=") {
            let b: i64 = b.trim_end_matches('{').parse().unwrap();
            if b < top {
                return Err(format!("a policy test loop stops at kind {b}, the highest kind is {top}"));
            }
        }
    }
    Ok(())
}

#[test]
fn the_esp_preload_table_has_one_owner_per_slot_and_is_big_enough() {
    if let Err(e) = check_esp(&read("os/kernel/src/main.sq")) {
        panic!("{e}");
    }
}

#[test]
fn no_two_features_claim_the_same_global_state_word() {
    let words = gs_words();
    assert!(words.len() > 25, "only {} words from 400 up were found", words.len());
    if let Err(e) = check_gs(&words) {
        panic!("{e}");
    }
}

#[test]
fn no_two_features_claim_the_same_doorbell_op_or_capability_kind() {
    let cspace = read("os/libs/cap/src/cspace.sq");
    if let Err(e) = check_ops(&cspace) {
        panic!("{e}");
    }
    if let Err(e) = check_kinds(&cspace, &read("os/libs/cap/src/policy.sq")) {
        panic!("{e}");
    }
}

#[test]
fn the_checks_fail_on_each_collision_they_are_for() {
    let main = read("os/kernel/src/main.sq");
    // Two programs in one slot.
    let wrong = main.replacen("name==\"audio_demo\"{29}", "name==\"audio_demo\"{2}", 1);
    assert_ne!(wrong, main, "the slot of audio_demo was not found in the form the test expects");
    assert!(check_esp(&wrong).unwrap_err().contains("claim ESP slot"));
    // A slot beyond the table.
    let slots = konst(&main, "ESP_SLOTS");
    let wrong = main.replacen("const ESP_SLOTS:Int=", &format!("const ESP_SLOTS:Int={}//", slots - 10), 1);
    assert!(check_esp(&wrong).is_err());
    // The two name tables out of step.
    let wrong = main.replacen("slot==29{\"audio_demo\"}", "slot==28{\"audio_demo\"}", 1);
    assert_ne!(wrong, main);
    assert!(check_esp(&wrong).unwrap_err().contains("disagree"));
    // Two words of the global-state block alike (the clone of H7 used 440 and 441, which are the words of the Ring 3 driver).
    let mut words = gs_words();
    let first = words.iter().find(|w| w.0 == "GS_PERSIST_KLOG_PA").expect("GS_PERSIST_KLOG_PA").clone();
    words.push(("GS_DRV_CALLER_RSP_TWIN".to_string(), 440, "x.sq".to_string()));
    words.push(("GS_PERSIST_KLOG_PA_TWIN".to_string(), first.1, "x.sq".to_string()));
    assert!(check_gs(&words).unwrap_err().contains("both claim"));
    // Two ops and two kinds alike.
    let cspace = read("os/libs/cap/src/cspace.sq");
    let wrong = cspace.replacen("if op==59{", "if op==60{", 1);
    assert_ne!(wrong, cspace);
    assert!(check_ops(&wrong).unwrap_err().contains("doorbell op 60"));
    let wrong = cspace.replacen("pub const KIND_AUDIO:U64=19", "pub const KIND_AUDIO:U64=18", 1);
    assert_ne!(wrong, cspace);
    assert!(check_kinds(&wrong, &read("os/libs/cap/src/policy.sq")).unwrap_err().contains("are both 18"));
}
