//! The `uefi-x86_64` images run by a real firmware: QEMU with OVMF (`tests/uefi/run_qemu.sh`). Skipped, with a line saying so, where
//! `qemu-system-x86_64` or OVMF is not installed (the script exits 77). On Windows the script runs in the WSL distribution that `SIQ_QEMU_WSL`
//! names (for example `Ubuntu`); without it the test is skipped there. What the in-process tests of `tests/uefi.rs` cannot show is here: the
//! firmware's loader accepts the image, the offsets in the system table are the real ones, the shell sees the status.

mod common;

use std::path::Path;
use std::process::Command;

/// Run `image` under the script: `None` when the machine is not there, else (script status, standard output, standard error).
fn run_qemu(image: &Path) -> Option<(i32, String, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/uefi/run_qemu.sh");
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
        Command::new("wsl").args(["-d", &distro, "--", "bash", &wsl_path(&script), &wsl_path(image)]).output().ok()?
    } else {
        Command::new("bash").arg(&script).arg(image).output().ok()?
    };
    let code = o.status.code().unwrap_or(-1);
    if code == 77 {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    Some((code, String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))
}

fn image(name: &str, src: &str) -> std::path::PathBuf {
    let bytes = common::build_target("t.sq", src, "uefi-x86_64", false).expect("the program checks").expect("the program builds");
    let dir = std::env::temp_dir().join(format!("siq-uefi-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.efi");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn firmware_runs_the_image_and_shows_its_text_and_status() {
    let cases = [
        ("hello", "fn main(){\nio.print(\"Hello from UEFI\")\nio.print(\"h\u{e9}llo \u{2713}\")\nio.write(\"a|\")\nio.print(\"b\\nc\")\n}\n", "Hello from UEFI\nh\u{e9}llo \u{2713}\na|b\nc\nuefi-status: 0x0\n"),
        ("exit", "use std.proc\nfn main(){\nio.print(\"before\")\nproc.exit(3)\n}\n", "before\nuefi-status: 0x3\n"),
        ("trap", "fn main(){\nlet xs=[1,2,3]\nlet n=xs.len()+4\nio.print(\"{xs[n]}\")\n}\n", "error: index 7 out of bounds for length 3\n  in main at t.sq:4\nuefi-status: 0x65\n"),
    ];
    for (name, src, want) in cases {
        let img = image(name, src);
        let Some((code, out, err)) = run_qemu(&img) else {
            let _ = std::fs::remove_dir_all(img.parent().unwrap());
            return;
        };
        let _ = std::fs::remove_dir_all(img.parent().unwrap());
        assert_eq!(code, 0, "{name}: {err}");
        assert_eq!(out, want, "{name}");
    }
}
