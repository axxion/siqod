//! The stack check of the x86-64 images without an operating system where a machine is needed: interrupts (`codegen.emit_interrupt_stub`). `freestanding` images run in ring 0 under
//! QEMU with OVMF, loaded one after the other by `tests/x86_stack/loader.sq` (a UEFI application written for this test), each with a handler that calls itself: on the interrupted
//! stack, on a stack of the interrupt stack table that is below the image's own or above it, as deep as it may and too deep, with small frames and with frames larger than a page.
//! Too deep is the trap `stack overflow` with status 101, and nothing under the stack was written (canaries that the loader fills and counts). The recursion of a program
//! itself is tested without a machine (`freestanding.rs`, `uefi_std.rs`) and in ring 3 (`x86_none.rs`). Skipped where QEMU or OVMF is not installed; on Windows the
//! distribution is the one `SIQ_QEMU_WSL` names.

mod common;

use std::path::Path;
use std::process::Command;

const FORWARDED: [&str; 5] = ["SIQ_QEMU_LOCK", "SIQ_QEMU_LOCK_WAIT", "SIQ_OVMF_CODE", "SIQ_OVMF_VARS", "SIQ_QEMU"];

fn wsl_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_start_matches("//?/").to_string();
    match s.split_once(':') {
        Some((d, rest)) => format!("/mnt/{}{}", d.to_lowercase(), rest),
        None => s,
    }
}

/// Run `image` under `tests/uefi/run_qemu.sh` with the exit device: `None` where the machine is not there, else what it wrote.
fn run_qemu(image: &Path) -> Option<String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/uefi/run_qemu.sh");
    let mut vars = vec!["SIQ_QEMU_EXIT_DEVICE=1".to_string()];
    vars.extend(FORWARDED.iter().filter_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()).map(|v| format!("{k}={v}"))));
    let o = if cfg!(windows) {
        let distro = std::env::var("SIQ_QEMU_WSL").ok().filter(|d| !d.is_empty())?;
        Command::new("wsl").args(["-d", &distro, "--", "env"]).args(&vars).arg("bash").arg(wsl_path(&script)).arg(wsl_path(image)).output().ok()?
    } else {
        Command::new("env").args(&vars).arg("bash").arg(&script).arg(image).output().ok()?
    };
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    if o.status.code() == Some(77) {
        eprintln!("skipped: {}", err.trim());
        return None;
    }
    assert_eq!(o.status.code(), Some(0), "{err}");
    Some(String::from_utf8_lossy(&o.stdout).into_owned())
}

struct Case {
    name: &'static str,
    /// 0 the interrupted stack, 6 an interrupt stack below the image's own, 7 one above it, 1 one that begins where the interrupted code's stack pointer is; its bytes.
    area: u64,
    size: u64,
    depth: u64,
    call: &'static str,
    setup: &'static str,
    /// The line of an image that ends well, or `None` for the trap.
    ends: Option<&'static str>,
}

const SAME: &str = "handled true limit back true same inside true off inside false\n";
const OWN: &str = "handled true limit back true same inside false off inside false\n";
const OFF: &str = "handled true limit back true same inside true off inside true\n";
const OVERFLOW: &str = "error: stack overflow: recursion too deep for the stack of the image\n";

#[test]
fn a_handler_that_goes_too_deep_traps_on_every_stack_under_qemu() {
    let case = |name, area, size, depth, call, setup, ends| Case { name, area, size, depth, call, setup, ends };
    let endless = 1 << 40;
    let cases = [
        case("the interrupted stack", 0, 0, 1000, "down", "", Some(SAME)),
        case("the interrupted stack, without end", 0, 0, endless, "down", "", None),
        case("the interrupted stack, large frames without end", 0, 0, endless, "wide", "", None),
        // A page is what an interrupt stack has when the program does not say. A stack below the image's is no overflow, and one above it is checked too.
        case("a page below", 6, 4096, 20, "down", "", Some(OWN)),
        case("a page above", 7, 4096, 20, "down", "", Some(OWN)),
        case("a page below, without end", 6, 4096, endless, "down", "", None),
        case("a page above, without end", 7, 4096, endless, "down", "", None),
        case("a page above, one frame larger than it", 7, 4096, 0, "wide", "", None),
        case("32 KiB above, not said", 7, 32768, 500, "down", "", None),
        case("32 KiB above, said", 7, 32768, 500, "down", "x86.set_interrupt_stack(32768)", Some(OWN)),
        case("32 KiB below, two large frames", 6, 32768, 1, "wide", "x86.set_interrupt_stack(32768)", Some(OWN)),
        case("32 KiB below, large frames without end", 6, 32768, endless, "wide", "x86.set_interrupt_stack(32768)", None),
        // An interrupt stack is one wherever it begins.
        case("a page from the stack pointer on", 1, 4096, 20, "down", "", Some(OWN)),
        case("a page from the stack pointer on, without end", 1, 4096, endless, "down", "", None),
        case("32 KiB from the stack pointer on, not said", 1, 32768, 500, "down", "", None),
        case("32 KiB from the stack pointer on, said", 1, 32768, 500, "down", "x86.set_interrupt_stack(32768)", Some(OWN)),
        // Off is off in the handler too; a size no stack has turns the check off for the handler only.
        case("the check off", 6, 4096, 20, "down", "x86.set_stack_limit(0)", Some(OFF)),
        case("the check off for handlers", 6, 4096, 20, "down", "x86.set_interrupt_stack(0xFFFFFFFFFFFFFFFF)", Some("handled true limit back true same inside false off inside true\n")),
    ];
    let wide: String = (0..700).map(|k| format!("  let a{k} = unsafe {{ x86.gs_read(112) }}\n")).collect::<String>()
        + "  let r = if n == 0 {\n    7\n  } else {\n    wide(n.wrap_sub(1)).wrap_mul(3)\n  }\n  var s = r\n"
        + &(0..700).map(|k| format!("  s = s.wrap_add(a{k})\n")).collect::<String>()
        + "  s\n";
    let dir = common::scratch("x86-stack");
    let read = |f: &str| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/x86_stack").join(f)).unwrap().replace("\r\n", "\n");
    let handler = read("handler.sq");
    let mut images = format!("const COUNT: Int = {}\n\nfn image(k: Int) -> Bytes {{\n", cases.len() + 1);
    let with_wide = |src: String| src.replace("wide(n: U64) -> U64 ", "wide(n: U64) -> U64 !ring0 !unsafe ").replace("WIDE_\n", &wide);
    let mut add = |k: usize, name: &str, src: String| {
        let elf = common::build_target("t.sq", &with_wide(src), "freestanding", false).expect("the image checks").unwrap_or_else(|e| panic!("{name}: {e:?}"));
        std::fs::write(dir.join(format!("{k}.elf")), elf).unwrap();
        images += &format!("  if k == {k} {{\n    return comptime embed(\"{k}.elf\")\n  }}\n");
    };
    for (k, c) in cases.iter().enumerate() {
        let src = handler
            .replace("DEPTH_", &c.depth.to_string())
            .replace("AREA_", &c.area.to_string())
            .replace("SIZE_", &c.size.to_string())
            .replace("SETUP_", c.setup)
            .replace("CALL_", c.call);
        add(k, c.name, src);
    }
    add(cases.len(), "every instruction", read("step.sq"));
    images += "  panic(\"no image\")\n}\n";
    std::fs::write(dir.join("loader.sq"), read("loader.sq").replace("IMAGES\n", &images)).unwrap();
    let o = common::siq_in(&dir, &["build", "loader.sq", "--target", "uefi-x86_64", "-o", "loader.efi"]);
    assert_eq!(o.status, 0, "the loader does not build: {}", o.stderr);
    let out = run_qemu(&dir.join("loader.efi"));
    let _ = std::fs::remove_dir_all(&dir);
    let Some(out) = out else { return };
    assert!(out.ends_with("all done\nqemu-exit: 43\n"), "{out}");
    for (k, c) in cases.iter().enumerate() {
        let from = out.split_once(&format!("image {k}\n")).unwrap_or_else(|| panic!("{}: not run: {out}", c.name)).1;
        let text = from.split(&format!("image {}\n", k + 1)).next().unwrap();
        let text = text.trim_end_matches("all done\nqemu-exit: 43\n");
        let below = match c.area {
            0 | 1 => "",
            6 => "stack below the image's true\n",
            _ => "stack below the image's false\n",
        };
        let rest = text.strip_prefix(below).unwrap_or_else(|| panic!("{}: {text}", c.name));
        match c.ends {
            Some(line) => assert_eq!(rest, format!("{line}status 0\nchanged 0\n"), "{}", c.name),
            None => {
                assert!(rest.starts_with(OVERFLOW) && rest.ends_with("status 101\nchanged 0\n"), "{}: {text}", c.name);
                // On the stack of the image the trace names the handler's functions; on another one there is none to read.
                assert!(c.area != 0 || rest.contains(&format!("  in {} at t.sq:", c.call)), "{}: {text}", c.name);
            }
        }
    }
    // An interrupt between any two instructions of the check and of the report changes nothing of what is reported.
    let text = out.split_once(&format!("image {}\n", cases.len())).unwrap().1;
    assert!(text.starts_with(&format!("stepping true\n{OVERFLOW}  in wide at t.sq:")) && text.contains("  in main at t.sq:") && !text.contains("on_step"), "{text}");
    assert!(text.ends_with("status 101\nchanged 0\nall done\nqemu-exit: 43\n"), "{text}");
}
