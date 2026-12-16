//! `std.x86` (9.580) on a processor: images that use the instructions run under QEMU with OVMF (`tests/uefi/run_qemu.sh`, with the
//! `isa-debug-exit` device so that an image can end the machine with a status of its own: `out8(0xF4, v)` gives QEMU's status `2v+1`) and print
//! what the instructions gave. What the byte tests of `tests/x86_encoding.rs` cannot show is here: the processor accepts the encodings and
//! the values are the machine's. Skipped, with a line saying so, where `qemu-system-x86_64` or OVMF is not installed (the script exits 77); on
//! Windows through the WSL distribution `SIQ_QEMU_WSL` names. A host that shares its emulator sets `SIQ_QEMU_LOCK` (a lock file inside the
//! distribution) and `SIQ_QEMU_LOCK_WAIT` (seconds): a run that cannot get the lock in time is skipped too.
//! An instruction that QEMU has no behaviour to observe for (`wbinvd`, `swapgs` with no user mode, `ltr` before a TSS, `syscall` without
//! `IA32_STAR`) is tested by its bytes only, and says so in the Log of item 9.580.

mod common;

use std::path::Path;
use std::process::Command;

/// The variables of the environment that the script reads, passed through to the distribution.
const FORWARDED: [&str; 6] = ["SIQ_QEMU_LOCK", "SIQ_QEMU_LOCK_WAIT", "SIQ_OVMF_CODE", "SIQ_OVMF_VARS", "SIQ_QEMU", "SIQ_QEMU_EXIT_DEVICE"];

/// Run `image` under the script with the exit device: `None` when the machine is not there, else (script status, standard output, standard error).
fn run_qemu(image: &Path) -> Option<(i32, String, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/uefi/run_qemu.sh");
    let mut vars: Vec<(String, String)> = vec![("SIQ_QEMU_EXIT_DEVICE".into(), "1".into())];
    for k in FORWARDED {
        if k != "SIQ_QEMU_EXIT_DEVICE" {
            if let Ok(v) = std::env::var(k) {
                if !v.is_empty() {
                    vars.push((k.into(), v));
                }
            }
        }
    }
    let o = if cfg!(windows) {
        let distro = std::env::var("SIQ_QEMU_WSL").ok().filter(|d| !d.is_empty())?;
        // `E:\x\y` is `/mnt/e/x/y` inside WSL.
        let wsl_path = |p: &Path| {
            let s = p.to_string_lossy().replace('\\', "/");
            let s = s.trim_start_matches("//?/").to_string();
            match s.split_once(':') {
                Some((d, rest)) => format!("/mnt/{}{}", d.to_lowercase(), rest),
                None => s,
            }
        };
        let mut args: Vec<String> = vec!["-d".into(), distro, "--".into(), "env".into()];
        for (k, v) in &vars {
            args.push(format!("{k}={v}"));
        }
        args.extend(["bash".into(), wsl_path(&script), wsl_path(image)]);
        Command::new("wsl").args(args).output().ok()?
    } else {
        let mut c = Command::new("bash");
        c.arg(&script).arg(image);
        for (k, v) in &vars {
            c.env(k, v);
        }
        c.output().ok()?
    };
    let code = o.status.code().unwrap_or(-1);
    if code == 77 {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    Some((code, String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))
}

/// Build `src` for `uefi-x86_64`, run it, and give (the text it printed, the status QEMU ended with); `None` where the machine is not there.
fn run_image(name: &str, src: &str) -> Option<(String, i32)> {
    let bytes = common::build_target("t.sq", src, "uefi-x86_64", false).expect("the program checks").expect("the program builds");
    let dir = std::env::temp_dir().join(format!("siq-x86-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.efi");
    std::fs::write(&path, bytes).unwrap();
    let r = run_qemu(&path);
    let _ = std::fs::remove_dir_all(&dir);
    let (code, out, err) = r?;
    assert_eq!(code, 0, "{name}: {err}");
    let (text, last) = out.trim_end().rsplit_once('\n').expect("a text and a status");
    let status = last.strip_prefix("qemu-exit: ").unwrap_or_else(|| panic!("{name}: no exit status in {out:?}")).parse().unwrap();
    Some((format!("{text}\n"), status))
}

/// Group (a): the serial line status through `in8`, a byte written to the serial port with `out8`, the time-stamp counter, `cli` and `sti`, the
/// exit device. The line status of the 16550 has bit 5 (transmit holding register empty) and bit 6 (transmitter empty) set when idle.
#[test]
fn group_a_runs_under_qemu() {
    let src = "use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet lsr = x86.in8(0x3FD)\nio.print(\"lsr thr-empty {lsr & 32 == 32}\")\nlet a = x86.rdtsc()\nx86.pause()\nlet b = x86.rdtsc()\nio.print(\"tsc moved {b > a}\")\nx86.cli()\nx86.sti()\nio.print(\"cli sti done\")\nx86.out8(0x3F8, 81)\nx86.out8(0x3F8, 10)\nx86.out8(0xF4, 21)\n}\n}\n";
    let Some((text, status)) = run_image("group-a", src) else { return };
    assert_eq!(status, 43, "isa-debug-exit: 2 * 21 + 1");
    assert!(text.contains("lsr thr-empty true\n"), "{text}");
    assert!(text.contains("tsc moved true\n"), "{text}");
    assert!(text.contains("cli sti done\n"), "{text}");
    // The byte written to port 0x3F8 is on the serial line, after the line printed before it.
    assert!(text.contains("cli sti done\nQ\n"), "{text}");
}
