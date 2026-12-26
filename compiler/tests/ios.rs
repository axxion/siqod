//! The iOS targets (`--target ios-arm64` for devices, `ios-sim` for the simulator on Apple Silicon): executables for
//! `xcrun simctl spawn` (the macOS program with the platform of iOS in `LC_BUILD_VERSION`) and app bundles (`NAME.app`:
//! `Info.plist`, the executable, whose output also goes to the unified log, and `_CodeSignature/CodeResources`, which
//! its ad-hoc signature seals). Everything is checked here without a simulator; on a Mac where a simulator device is
//! booted for the tests (`SIQ_IOS_SIMULATOR` names it, by name or UDID, or one named `siq-test`), the programs of the
//! repository also run in it and print what the interpreter prints, and apps are installed, launched and read back
//! from their console and the log. The user's own devices are never touched; without one for the tests, those tests
//! say so and pass. Apps for a device (`--bundle-id`, `--profile`, `--sign`) are checked with a made-up profile for
//! what `siq` writes; on a Mac `codesign` signs one ad hoc with the entitlements. A device runs them only where the
//! environment names it and what signs for it (`SIQ_IOS_DEVICE`, `SIQ_IOS_PROFILE`, `SIQ_IOS_IDENTITY`,
//! `SIQ_IOS_BUNDLE_ID`): a phone, a profile and a key are the user's.

mod common;

use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Output};

const HELLO: &str = "use std.io\npub fn main() !io {\n    io.print(\"hello from {\"Siqod\"}\")\n    io.eprint(\"and its standard error\")\n}\n";

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

/// The examples and the test programs of the repository (with `slow`, the programs too slow for the interpreter,
/// which have `.out` files).
fn programs(slow: bool) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![];
    for dir in ["../examples", "tests/opt", "tests/opt_traps", "tests/heap", "tests/lib", "tests/slow", "tests/comptime"] {
        if dir != "tests/slow" || slow {
            sources(&root.join(dir), &mut files);
        }
    }
    files.retain(|p| !p.ends_with("errors.sq") && !p.ends_with("concurrency.sq"));
    files
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

fn be32_at(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

/// What `check_image` reads from a Mach-O image.
struct Image {
    /// `LC_BUILD_VERSION`: the platform, the minimum version, and where the command is.
    platform: usize,
    minos: usize,
    build_version_at: usize,
    /// Where `LC_UUID` is.
    uuid_at: usize,
    /// Where the signature starts.
    signature_at: usize,
    /// The identifier of the CodeDirectory and its special slots (slot 1 first).
    ident: String,
    specials: Vec<Vec<u8>>,
    /// The requirement set of the signature, when it has one.
    requirements: Option<Vec<u8>>,
}

/// Check the Mach-O header and that the code signature's page hashes are those of the file; read the platform and
/// what the signature binds besides the code.
fn check_image(name: &str, b: &[u8]) -> Image {
    assert_eq!(u32_at(b, 0), 0xFEED_FACF, "{name}: not a 64-bit Mach-O image");
    assert_eq!(u32_at(b, 4), 0x0100_000C, "{name}: not ARM64");
    let (ncmds, mut at) = (u32_at(b, 16), 32);
    let (mut signature, mut build, mut uuid) = (None, None, None);
    for _ in 0..ncmds {
        match u32_at(b, at) {
            0x1D => signature = Some((u32_at(b, at + 8), u32_at(b, at + 12))),
            0x32 => build = Some(at),
            0x1B => uuid = Some(at),
            _ => {}
        }
        at += u32_at(b, at + 4);
    }
    let (off, size) = signature.unwrap_or_else(|| panic!("{name}: no code signature"));
    let build = build.unwrap_or_else(|| panic!("{name}: no LC_BUILD_VERSION"));
    assert_eq!(off + size, b.len(), "{name}: the signature ends the file");
    assert_eq!(be32_at(b, off), 0xFADE_0CC0);
    let (mut cd, mut requirements) = (None, None);
    for k in 0..be32_at(b, off + 8) {
        let (kind, at) = (be32_at(b, off + 12 + 8 * k), off + be32_at(b, off + 16 + 8 * k));
        match kind {
            0 => cd = Some(at),
            2 => requirements = Some(b[at..at + be32_at(b, at + 4)].to_vec()),
            k => panic!("{name}: signature slot {k}"),
        }
    }
    let cd = cd.unwrap_or_else(|| panic!("{name}: no CodeDirectory"));
    assert_eq!(be32_at(b, cd), 0xFADE_0C02);
    let (hashes, specials, slots, limit) = (cd + be32_at(b, cd + 16), be32_at(b, cd + 24), be32_at(b, cd + 28), be32_at(b, cd + 32));
    assert_eq!(limit, off, "{name}: the signature covers everything before it");
    for (i, page) in b[..limit].chunks(0x1000).enumerate() {
        assert!(i < slots);
        assert_eq!(&b[hashes + 32 * i..hashes + 32 * (i + 1)], &common::sha256::sha256(page), "{name}: hash of page {i}");
    }
    let ident_at = cd + be32_at(b, cd + 20);
    let end = ident_at + b[ident_at..].iter().position(|&c| c == 0).unwrap();
    Image {
        platform: u32_at(b, build + 8),
        minos: u32_at(b, build + 12),
        build_version_at: build,
        uuid_at: uuid.unwrap_or_else(|| panic!("{name}: no LC_UUID")),
        signature_at: off,
        ident: String::from_utf8_lossy(&b[ident_at..end]).to_string(),
        specials: (1..=specials).map(|i| b[hashes - 32 * i..hashes - 32 * (i - 1)].to_vec()).collect(),
        requirements,
    }
}

/// Every program that builds for macOS builds for both iOS targets: the same executable but for the platform in
/// `LC_BUILD_VERSION` (iOS 14.0; `PLATFORM_IOSSIMULATOR` or `PLATFORM_IOS`) and the signature over it; a program the
/// macOS backend rejects is rejected with the same errors.
#[test]
fn programs_build_for_ios_where_they_build_for_macos() {
    // The programs are independent: eight at a time.
    let all: Vec<(usize, PathBuf)> = programs(false).into_iter().enumerate().collect();
    let built: usize = common::parallel(&all, |(k, path)| {
        let mut built = 0;
        let text = read(path);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(macos) = common::build_target("t.sq", &text, "macos", false) else { return 0 };
        // The device's executables for some of them only: they differ from the simulator's in one number.
        let targets: &[(&str, usize)] = if k % 8 == 0 { &[("ios-sim", 7), ("ios-arm64", 2)] } else { &[("ios-sim", 7)] };
        for &(target, platform) in targets {
            let ios = common::build_target_with("t.sq", &text, target, &["--exe"]).unwrap();
            match (&macos, ios) {
                (Ok(mac), Ok(image)) => {
                    let (m, i) = (check_image(&name, mac), check_image(&name, &image));
                    assert_eq!((m.platform, i.platform, i.minos), (1, platform, 0x000E_0000), "{name} {target}");
                    assert!(i.specials.is_empty() && i.requirements.is_none() && i.ident == "siqod", "{name} {target}");
                    assert_eq!(mac.len(), image.len(), "{name} {target}");
                    // The platform and the image's UUID (made of the code and the platform), one after the other.
                    let at = i.build_version_at;
                    assert_eq!(i.uuid_at, at + 24, "{name} {target}");
                    assert!(mac[..at] == image[..at] && mac[at + 48..i.signature_at] == image[at + 48..i.signature_at], "{name} {target}: more than the platform differs");
                    assert!(mac[at + 32..at + 48] != image[at + 32..at + 48] && image[at + 38] >> 4 == 4, "{name} {target}: the UUID");
                    built += 1;
                }
                (Err(a), Err(b)) => assert_eq!(a, &b, "{name} {target}: the errors differ"),
                (a, b) => panic!("{name} {target}: macos {:?}, ios {:?}", a.as_ref().err(), b.err()),
            }
        }
        built
    })
    .into_iter()
    .sum();
    assert!(built >= 100, "{built} programs built");
}

/// The empty requirement set an app's signature carries (slot 2).
const NO_REQUIREMENTS: [u8; 12] = [0xFA, 0xDE, 0x0C, 0x01, 0, 0, 0, 12, 0, 0, 0, 0];

/// An app bundle: `NAME.app` next to the program (or `-o`), with only `Info.plist`, the executable `NAME` and
/// `_CodeSignature/CodeResources`; the executable's ad-hoc signature has the bundle's identifier and binds the other
/// two files (special slots 1 and 3) and an empty requirement set; the same program gives the same bundle; on a Mac
/// `codesign --verify --deep --strict` accepts it and `plutil` reads both property lists.
#[test]
fn apps_are_bundles_their_signature_seals() {
    for (target, platform, family) in [("ios-sim", 7, "iPhoneSimulator"), ("ios-arm64", 2, "iPhoneOS")] {
        let mut images = vec![];
        for round in 0..2 {
            let dir = common::program("hello_app.sq", HELLO);
            let mut args = vec!["build", "hello_app.sq", "--target", target];
            if round == 1 {
                args.push("-g");
            }
            let o = common::siq_in(&dir, &args);
            assert_eq!(o.status, 0, "{target}: {}", o.stderr);
            assert_eq!(o.stderr.trim_end(), format!("wrote hello_app.app ({} bytes)", std::fs::metadata(dir.join("hello_app.app/hello_app")).unwrap().len()));
            let app = dir.join("hello_app.app");
            let mut files = vec![];
            sources_all(&app, &app, &mut files);
            files.sort();
            assert_eq!(files, ["Info.plist", "_CodeSignature/CodeResources", "hello_app"], "{target}");
            let info = std::fs::read(app.join("Info.plist")).unwrap();
            let resources = std::fs::read(app.join("_CodeSignature/CodeResources")).unwrap();
            let image = std::fs::read(app.join("hello_app")).unwrap();
            let plist = String::from_utf8_lossy(&info).to_string();
            for want in ["<key>CFBundleIdentifier</key>\n\t<string>dev.siqod.hello-app</string>", "<key>CFBundleExecutable</key>\n\t<string>hello_app</string>", "<key>CFBundlePackageType</key>\n\t<string>APPL</string>", "<key>MinimumOSVersion</key>\n\t<string>14.0</string>", &format!("<array><string>{family}</string></array>")] {
                assert!(plist.contains(want), "{target}: `{want}` in\n{plist}");
            }
            assert!(String::from_utf8_lossy(&resources).contains("<key>files2</key>\n\t<dict/>"), "{target}: no resources are sealed");
            let i = check_image(target, &image);
            assert_eq!((i.platform, i.ident.as_str()), (platform, "dev.siqod.hello-app"), "{target}");
            assert_eq!(i.specials, [common::sha256::sha256(&info).to_vec(), common::sha256::sha256(&NO_REQUIREMENTS).to_vec(), common::sha256::sha256(&resources).to_vec()], "{target}: the special slots");
            assert_eq!(i.requirements.as_deref(), Some(&NO_REQUIREMENTS[..]), "{target}");
            #[cfg(target_os = "macos")]
            {
                let o = Command::new("codesign").args(["--verify", "--deep", "--strict", "-v"]).arg(&app).output().unwrap();
                assert!(o.status.success(), "{target}: {}", common::text(&o.stderr));
                let o = Command::new("plutil").arg("-lint").arg(app.join("Info.plist")).arg(app.join("_CodeSignature/CodeResources")).output().unwrap();
                assert!(o.status.success(), "{target}: {}", common::text(&o.stdout));
            }
            if round == 0 {
                // Built again: the same bytes.
                let o = common::siq_in(&dir, &["build", "hello_app.sq", "--target", target, "-o", "again.app"]);
                assert_eq!(o.status, 0, "{}", o.stderr);
                assert!(std::fs::read(dir.join("again.app/hello_app")).unwrap() == image, "{target}: the same program gives the same app");
            }
            images.push(image);
            let _ = std::fs::remove_dir_all(&dir);
        }
        assert!(images[1].windows(13).any(|w| w == b"__debug_frame"), "{target}: -g adds the DWARF sections");
    }
}

/// The files under `dir`, relative to `base`, with `/`.
fn sources_all(base: &Path, dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources_all(base, &p, out);
        } else {
            out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

/// A package's app goes to its `target` directory under the package's name; `--lib` and `--apk` belong to Android.
#[test]
fn ios_options_are_checked() {
    for flag in ["--lib", "--apk"] {
        let dir = common::program("hello.sq", HELLO);
        let o = common::siq_in(&dir, &["build", "hello.sq", "--target", "ios-sim", flag]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((o.status, o.stderr.trim_end()), (1, format!("error: `{flag}` is for the Android targets; an iOS build writes an app (`NAME.app`) or, with `--exe`, an executable").as_str()));
    }
    let dir = common::scratch("ios-package");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"greeter\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), HELLO).unwrap();
    let o = common::siq_in(&dir, &["build", ".", "--target", "ios-sim"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let image = std::fs::read(dir.join("target/greeter.app/greeter")).unwrap();
    assert_eq!(check_image("package", &image).ident, "dev.siqod.greeter");
    let o = common::siq_in(&dir, &["build", ".", "--target", "ios-arm64", "--exe"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(check_image("package", &std::fs::read(dir.join("target/greeter")).unwrap()).platform, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------ in the simulator

/// `xcrun simctl ARGS`.
#[cfg(target_os = "macos")]
fn simctl(args: &[&str]) -> Output {
    Command::new("xcrun").arg("simctl").args(args).output().unwrap()
}

/// The UDID of the booted simulator device the tests may use: the one `SIQ_IOS_SIMULATOR` names (by name or UDID;
/// `none` keeps the tests out of the simulator), or else one named `siq-test`. The user's own devices are not used:
/// the tests install and remove apps. One test in the simulator at a time.
#[cfg(target_os = "macos")]
fn simulator() -> Option<(std::sync::MutexGuard<'static, ()>, String)> {
    let wanted = std::env::var("SIQ_IOS_SIMULATOR").unwrap_or_else(|_| "siq-test".to_string());
    if wanted == "none" {
        return None;
    }
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let o = Command::new("xcrun").args(["simctl", "list", "devices", "booted"]).output().ok()?;
    // `    NAME (UDID) (Booted) `
    let list = common::text(&o.stdout);
    let udid = list.lines().filter(|l| l.trim_end().ends_with("(Booted)")).find_map(|l| {
        let l = l.trim().trim_end_matches("(Booted)").trim_end();
        let (name, rest) = l.rsplit_once(" (")?;
        let udid = rest.trim_end_matches(')');
        (name == wanted || udid == wanted).then(|| udid.to_string())
    })?;
    Some((one, udid))
}

#[cfg(target_os = "macos")]
fn skipped() {
    eprintln!("skipped: no booted simulator device for the tests (`xcrun simctl create siq-test ...` and boot it, or set SIQ_IOS_SIMULATOR)");
}

/// Every program of the repository built for the simulator (`--exe`, with leak checks) and run by `simctl spawn`
/// prints what the interpreter prints (the `.out` file of programs too slow for it) on standard output, traps where
/// it traps (an `error:` line and the trace, status 101), and ends with status 0 otherwise; programs calling C (the
/// simulator's libSystem and SQLite) end with status 0.
#[cfg(target_os = "macos")]
#[test]
fn programs_run_in_the_simulator_like_on_the_interpreter() {
    let Some((_one, udid)) = simulator() else { return skipped() };
    let dir = common::scratch("ios-sim");
    let mut compared = 0;
    for (k, path) in programs(true).into_iter().enumerate() {
        let text = read(&path);
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // The HTTP server example serves until it is stopped; `ffi_many_args` needs a library of its own, `sqlite`
        // the SQLite library under the name Windows has it by.
        if name == "http_server" || name == "server" || name == "ffi_many_args" || name == "sqlite" {
            continue;
        }
        let Some(Ok(image)) = common::build_target_with(&format!("{name}.sq"), &text, "ios-sim", &["--exe", "--check-leaks"]) else { continue };
        // Names repeat across directories.
        let exe = dir.join(format!("p{k}_{name}"));
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let o = Command::new("xcrun").args(["simctl", "spawn", &udid]).arg(&exe).current_dir(&dir).output().unwrap();
        let (stdout, stderr, status) = (common::text(&o.stdout), common::text(&o.stderr), o.status.code());
        let expected = path.with_extension("out");
        if text.contains("extern \"c\"") {
            assert_eq!(status, Some(0), "{name}: {stderr}");
        } else if expected.exists() {
            assert_eq!(stdout, read(&expected), "{name}: output");
            assert_eq!(status, Some(0), "{name}: {stderr}");
        } else {
            let (out, trap) = common::interp_full(&text, &[]).expect("the interpreter runs it");
            assert_eq!(stdout, out, "{name}: output");
            match trap {
                None => assert_eq!(status, Some(0), "{name}: {stderr}"),
                Some(msg) => {
                    assert_eq!(status, Some(101), "{name}: exit status");
                    let err = stderr.trim_end();
                    // The message, the two sides of a failed contract, then the call trace (as in macos.rs).
                    assert!(err.starts_with("error: ") && err.lines().skip(1).all(|l| ["  in ", "  left: ", "  right: "].iter().any(|p| l.starts_with(p))), "{name}: trap `{err}`, interpreter `{msg}`");
                }
            }
        }
        compared += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(compared >= 100, "{compared} programs compared");
}

/// The crash handler of the macOS runtime works in the simulator: a stack overflow and a wild pointer stop with a
/// message, the trace and status 101, and so does a program that asks for more memory than there is.
#[cfg(target_os = "macos")]
#[test]
fn crashes_in_the_simulator_end_with_a_message_and_a_trace() {
    let Some((_one, udid)) = simulator() else { return skipped() };
    let cases = [
        ("fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n", "error: stack overflow: recursion too deep", "  in depth"),
        ("use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n", "error: invalid memory access", "  in peek"),
        ("use std.io\npub fn main() !io {\n    let xs: List[Int] = List.with_capacity(1 << 45)\n    io.print(\"{xs.len()}\")\n}\n", "error: out of memory", ""),
    ];
    let dir = common::scratch("ios-crash");
    for (i, (text, want, frame)) in cases.iter().enumerate() {
        let image = common::build_target_with("c.sq", text, "ios-sim", &["--exe", "-g"]).unwrap().unwrap();
        let exe = dir.join(format!("c{i}"));
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let o = simctl(&["spawn", &udid, &exe.to_string_lossy()]);
        let err = common::text(&o.stderr);
        assert_eq!(o.status.code(), Some(101), "{want}: {err}");
        assert_eq!(err.lines().next(), Some(*want));
        assert!(err.lines().nth(1).unwrap_or("").starts_with(frame), "{want}: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the unified log of the simulator has of the processes `pids`: (pid, text) per line the processes logged.
#[cfg(target_os = "macos")]
fn logged(udid: &str, pids: &[String]) -> Vec<(String, String)> {
    let predicate = pids.iter().map(|p| format!("processID == {p}")).collect::<Vec<_>>().join(" OR ");
    let o = simctl(&["spawn", udid, "log", "show", "--last", "15m", "--style", "compact", "--predicate", &predicate]);
    // `2026-11-15 11:11:09.262 Df NAME[PID:TID] text`
    common::text(&o.stdout)
        .lines()
        .filter_map(|l| {
            let (head, text) = l.split_once("] ")?;
            let pid = head.rsplit_once('[')?.1.split(':').next()?;
            pids.iter().any(|p| p == pid).then(|| (pid.to_string(), text.to_string()))
        })
        .collect()
}

/// Apps built for the simulator install, launch (`simctl launch --console`, which waits for the program to end) and
/// print what the program prints on their standard output and error; the unified log has the same lines, then
/// `siq-status: exit 0`; a trap logs its message and trace and `exit 101`; a leak found by `--check-leaks` ends with
/// `exit 102`. Tasks, timers, sockets and long lines work there (a line is logged in pieces of 1000 bytes).
#[cfg(target_os = "macos")]
#[test]
fn apps_print_to_their_console_and_the_log() {
    let Some((_one, udid)) = simulator() else { return skipped() };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tasks = read(&root.join("tests/lib/task_select_par.sq"));
    let net = read(&root.join("tests/lib/net_echo.sq"));
    let trap = "use std.io\nfn pick(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\npub fn main() !io {\n    io.print(\"before\")\n    io.print(\"{pick([1, 2], 5)}\")\n}\n";
    let leak = "use std.io\npub fn main() !io !unsafe {\n    unsafe {\n        let _c = \"never freed\".to_c()\n    }\n    io.print(\"done\")\n}\n";
    let long = format!("use std.io\npub fn main() !io {{\n    io.print(\"{}\")\n    io.print(\"a\\nb\")\n    io.print(\"\")\n}}\n", "x".repeat(2500));
    let mut runs = vec![];
    for (name, text, flags, status) in [("hello", HELLO.to_string(), vec![], 0), ("tasks", tasks, vec![], 0), ("net", net, vec![], 0), ("trap", trap.to_string(), vec![], 101), ("leak", leak.to_string(), vec!["--check-leaks"], 102), ("lines", long, vec![], 0)] {
        let app = format!("siqtest_{name}");
        let id = format!("dev.siqod.siqtest-{name}");
        let dir = common::program(&format!("{app}.sq"), &text);
        let mut args = vec!["build", "--target", "ios-sim"];
        args.extend(flags.iter());
        let file = format!("{app}.sq");
        args.push(&file);
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{name}: {}", o.stderr);
        let bundle = dir.join(format!("{app}.app"));
        let o = simctl(&["install", &udid, &bundle.to_string_lossy()]);
        assert!(o.status.success(), "{name}: simctl install: {}", common::text(&o.stderr));
        // A program that is over before `simctl` has its process handle makes the launch fail (`did not return a
        // process handle`), though it ran: launched again then.
        let mut o = simctl(&["launch", "--console", "--terminate-running-process", &udid, &id]);
        for _ in 0..10 {
            if o.status.success() {
                break;
            }
            o = simctl(&["launch", "--console", "--terminate-running-process", &udid, &id]);
        }
        assert!(o.status.success(), "{name}: simctl launch: {}", common::text(&o.stderr));
        let _ = simctl(&["uninstall", &udid, &id]);
        let _ = std::fs::remove_dir_all(&dir);
        // `ID: PID` comes from `simctl` itself.
        let stdout = common::text(&o.stdout);
        let pid = stdout.lines().find_map(|l| l.strip_prefix(&format!("{id}: "))).unwrap_or_else(|| panic!("{name}: no pid in {stdout}")).trim().to_string();
        let out: String = stdout.lines().filter(|l| !l.starts_with(&format!("{id}: "))).map(|l| format!("{l}\n")).collect();
        runs.push((name, text, status, pid, out, common::text(&o.stderr)));
    }
    let pids: Vec<String> = runs.iter().map(|r| r.3.clone()).collect();
    // The log may lag behind the program a little.
    let mut log = logged(&udid, &pids);
    for _ in 0..10 {
        if pids.iter().all(|p| log.iter().any(|(q, t)| q == p && t.starts_with("siq-status: "))) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        log = logged(&udid, &pids);
    }
    for (name, text, status, pid, out, err) in runs {
        let lines: Vec<&str> = log.iter().filter(|(p, _)| *p == pid).map(|(_, t)| t.as_str()).collect();
        assert_eq!(lines.last().copied(), Some(format!("siq-status: exit {status}").as_str()), "{name}: {lines:?}");
        let lines = &lines[..lines.len() - 1];
        match status {
            0 => {
                let (want, trap) = common::interp_full(&text, &[]).unwrap();
                assert_eq!(trap, None);
                assert_eq!(out, want, "{name}: console");
                let mut want_lines: Vec<String> = want.lines().flat_map(|l| if l.is_empty() { vec![String::new()] } else { l.as_bytes().chunks(1000).map(|c| String::from_utf8_lossy(c).to_string()).collect() }).collect();
                if name == "hello" {
                    assert_eq!(err.trim_end(), "and its standard error");
                    want_lines.push("and its standard error".to_string());
                }
                // Empty lines are logged as such; `log show` prints them as empty text.
                let got: Vec<&str> = lines.iter().map(|l| l.trim_end()).collect();
                assert_eq!(got, want_lines.iter().map(|l| l.as_str()).collect::<Vec<_>>(), "{name}: log");
            }
            101 => {
                assert_eq!(out, "before\n");
                assert!(err.starts_with("error: index 5 out of bounds for length 2\n  in "), "{name}: {err}");
                assert_eq!(lines.first().copied(), Some("before"));
                assert_eq!(lines.get(1).copied(), Some("error: index 5 out of bounds for length 2"));
                assert!(lines.len() > 2 && lines[2..].iter().all(|l| l.starts_with("  in ")), "{name}: {lines:?}");
            }
            _ => {
                assert_eq!(out, "done\n");
                assert_eq!(lines, ["done", "error: memory leaked: objects are still alive at exit"], "{name}");
            }
        }
    }
}

/// Base64 with padding.
fn base64(b: &[u8]) -> String {
    let abc = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in b.chunks(3) {
        let w = (c[0] as usize) << 16 | (*c.get(1).unwrap_or(&0) as usize) << 8 | *c.get(2).unwrap_or(&0) as usize;
        for k in 0..4 {
            o.push(if k <= c.len() { abc[w >> (18 - 6 * k) & 63] as char } else { '=' });
        }
    }
    o
}

/// A provisioning profile as far as `siq` reads one: a property list inside other bytes, whose `Entitlements` name
/// the application identifier `app`.
fn profile(app: &str) -> Vec<u8> {
    let mut b = vec![0x30, 0x82, 0x01, 0x00, 0xFF];
    b.extend(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>AppIDName</key>\n\t<string>Test</string>\n\t<key>Entitlements</key>\n\t<dict>\n\t\t<key>application-identifier</key>\n\t\t<string>{app}</string>\n\t\t<key>keychain-access-groups</key>\n\t\t<array>\n\t\t\t<string>TEAM123456.*</string>\n\t\t</array>\n\t\t<key>get-task-allow</key>\n\t\t<true/>\n\t\t<key>com.apple.developer.team-identifier</key>\n\t\t<string>TEAM123456</string>\n\t</dict>\n\t<key>Name</key>\n\t<string>A profile</string>\n</dict>\n</plist>").bytes());
    b.extend([0, 0xA0, 0x82]);
    b
}

/// An app for a device: `--bundle-id` names it (in `Info.plist` and the signature), `--profile` puts the
/// provisioning profile in the bundle as `embedded.mobileprovision`, sealed by `CodeResources` with its SHA-256, and
/// writes next to the bundle the entitlements the profile grants this identifier (`NAME.entitlements`: the
/// application identifier with the team's prefix, the team, `get-task-allow`), with the `codesign` command that
/// makes the device's signature. The bundle as written verifies (ad hoc), and `codesign` signs it again with the
/// entitlements, which are then in the signature. A profile for other identifiers, a file that is no profile, the
/// options on other targets and kinds, and `--sign` where there is no `codesign` (or no such identity) are errors.
#[test]
fn device_apps_embed_the_profile_and_name_their_entitlements() {
    let dir = common::program("hello_dev.sq", HELLO);
    let wild = profile("TEAM123456.io.example.*");
    std::fs::write(dir.join("dev.mobileprovision"), &wild).unwrap();
    std::fs::write(dir.join("other.mobileprovision"), profile("TEAM123456.io.example.other")).unwrap();
    let o = common::siq_in(&dir, &["build", "hello_dev.sq", "--target", "ios-arm64", "--bundle-id", "io.example.hello-dev", "--profile", "dev.mobileprovision"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let size = std::fs::metadata(dir.join("hello_dev.app/hello_dev")).unwrap().len();
    assert_eq!(o.stderr.trim_end(), format!("wrote hello_dev.app ({size} bytes)\nwrote hello_dev.entitlements; to sign for a device: codesign -f -s 'IDENTITY' --entitlements 'hello_dev.entitlements' --generate-entitlement-der 'hello_dev.app'"));
    let app = dir.join("hello_dev.app");
    let mut files = vec![];
    sources_all(&app, &app, &mut files);
    files.sort();
    assert_eq!(files, ["Info.plist", "_CodeSignature/CodeResources", "embedded.mobileprovision", "hello_dev"]);
    assert!(std::fs::read(app.join("embedded.mobileprovision")).unwrap() == wild);
    let info = std::fs::read(app.join("Info.plist")).unwrap();
    let resources = std::fs::read(app.join("_CodeSignature/CodeResources")).unwrap();
    assert!(common::text(&info).contains("<key>CFBundleIdentifier</key>\n\t<string>io.example.hello-dev</string>"));
    let sealed = format!("<key>files2</key>\n\t<dict>\n\t\t<key>embedded.mobileprovision</key>\n\t\t<dict>\n\t\t\t<key>hash2</key>\n\t\t\t<data>\n\t\t\t{}\n\t\t\t</data>\n\t\t</dict>\n\t</dict>", base64(&common::sha256::sha256(&wild)));
    assert!(common::text(&resources).contains(&sealed), "{}", common::text(&resources));
    let i = check_image("ios-arm64", &std::fs::read(app.join("hello_dev")).unwrap());
    assert_eq!((i.platform, i.ident.as_str()), (2, "io.example.hello-dev"));
    assert_eq!(i.specials, [common::sha256::sha256(&info).to_vec(), common::sha256::sha256(&NO_REQUIREMENTS).to_vec(), common::sha256::sha256(&resources).to_vec()]);
    let rights = read(&dir.join("hello_dev.entitlements"));
    assert!(rights.ends_with("<plist version=\"1.0\">\n<dict>\n\t<key>application-identifier</key>\n\t<string>TEAM123456.io.example.hello-dev</string>\n\t<key>com.apple.developer.team-identifier</key>\n\t<string>TEAM123456</string>\n\t<key>get-task-allow</key>\n\t<true/>\n</dict>\n</plist>\n"), "{rights}");
    #[cfg(target_os = "macos")]
    {
        let o = Command::new("codesign").args(["--verify", "--deep", "--strict", "-v"]).arg(&app).output().unwrap();
        assert!(o.status.success(), "{}", common::text(&o.stderr));
        let o = Command::new("plutil").arg("-lint").arg(dir.join("hello_dev.entitlements")).arg(app.join("_CodeSignature/CodeResources")).output().unwrap();
        assert!(o.status.success(), "{}", common::text(&o.stdout));
        // `--sign -`: the signature of `codesign` itself, ad hoc, which needs no key.
        let o = common::siq_in(&dir, &["build", "hello_dev.sq", "--target", "ios-arm64", "--bundle-id", "io.example.hello-dev", "--profile", "dev.mobileprovision", "--sign", "-"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        assert!(o.stderr.trim_end().ends_with("signed hello_dev.app as -"), "{}", o.stderr);
        let o = Command::new("codesign").args(["--verify", "--deep", "--strict", "-v"]).arg(&app).output().unwrap();
        assert!(o.status.success(), "{}", common::text(&o.stderr));
        let o = Command::new("codesign").args(["-d", "--entitlements", "-", "--xml"]).arg(&app).output().unwrap();
        let got = common::text(&o.stdout);
        assert!(got.contains("<key>application-identifier</key><string>TEAM123456.io.example.hello-dev</string>") && got.contains("<key>get-task-allow</key><true/>"), "{got}");
        // A `codesign` that always fails stands in for the system's: the real one may wait for the keychain (and for
        // a person to answer it) when the identity is not there, which a test must not depend on.
        let stub = dir.join("stub");
        std::fs::create_dir_all(&stub).unwrap();
        std::fs::write(stub.join("codesign"), "#!/bin/sh
echo 'no identity found' >&2
exit 1
").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(stub.join("codesign"), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths(std::iter::once(stub.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).unwrap();
        let o = common::siq_in_env(&dir, &["build", "hello_dev.sq", "--target", "ios-arm64", "--bundle-id", "io.example.hello-dev", "--profile", "dev.mobileprovision", "--sign", "No Such Identity of siq's tests"], "PATH", &path);
        assert_eq!(o.status, 1);
        assert!(o.stderr.contains("error: `codesign -f -s 'No Such Identity of siq'\\''s tests' --entitlements 'hello_dev.entitlements' --generate-entitlement-der 'hello_dev.app'` failed"), "{}", o.stderr);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let o = common::siq_in(&dir, &["build", "hello_dev.sq", "--target", "ios-arm64", "--bundle-id", "io.example.hello-dev", "--profile", "dev.mobileprovision", "--sign", "Some One"]);
        assert_eq!(o.status, 1);
        assert!(o.stderr.contains("error: `codesign -f -s 'Some One' --entitlements 'hello_dev.entitlements' --generate-entitlement-der 'hello_dev.app'` failed: a device's signature is made on a Mac, with the identity's key in the keychain"), "{}", o.stderr);
    }
    // The simulator's app takes the identifier too.
    let o = common::siq_in(&dir, &["build", "hello_dev.sq", "--target", "ios-sim", "--bundle-id", "io.example.sim", "-o", "sim.app"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(read(&dir.join("sim.app/Info.plist")).contains("<string>io.example.sim</string>"));
    for (args, want) in [
        (vec!["--target", "ios-arm64", "--bundle-id", "io.sample.hello", "--profile", "dev.mobileprovision"], "error: `dev.mobileprovision`: the profile is for `io.example.*`, not for `io.sample.hello` (`--bundle-id`)"),
        (vec!["--target", "ios-arm64", "--bundle-id", "io.example.hello", "--profile", "other.mobileprovision"], "error: `other.mobileprovision`: the profile is for `io.example.other`, not for `io.example.hello` (`--bundle-id`)"),
        (vec!["--target", "ios-arm64", "--profile", "dev.mobileprovision"], "error: `dev.mobileprovision`: the profile is for `io.example.*`, not for `dev.siqod.hello-dev` (`--bundle-id`)"),
        (vec!["--target", "ios-arm64", "--profile", "hello_dev.sq"], "error: `hello_dev.sq`: no property list in it"),
        (vec!["--target", "ios-arm64", "--profile", "none.mobileprovision"], "error: cannot read `none.mobileprovision`"),
        (vec!["--target", "ios-sim", "--profile", "dev.mobileprovision"], "error: `--profile` is for the apps of `--target ios-arm64`: a provisioning profile is what a device asks for"),
        (vec!["--target", "ios-arm64", "--exe", "--profile", "dev.mobileprovision"], "error: `--profile` is for the apps of `--target ios-arm64`: a provisioning profile is what a device asks for"),
        (vec!["--target", "ios-arm64", "--exe", "--bundle-id", "io.example.hello"], "error: `--bundle-id` is for the apps of the iOS targets"),
        (vec!["--target", "linux", "--bundle-id", "io.example.hello"], "error: `--bundle-id` is for the apps of the iOS targets"),
        (vec!["--target", "ios-sim", "--bundle-id", "io.example_hello"], "error: `io.example_hello` is not a bundle identifier: letters, digits, `-` and `.`"),
        (vec!["--target", "ios-arm64", "--bundle-id", "io..hello"], "error: `io..hello` is not a bundle identifier: letters, digits, `-` and `.`"),
        (vec!["--target", "ios-arm64", "--sign", "Some One"], "error: `--sign` needs `--profile`: a device's signature names the profile's entitlements"),
        (vec!["--target", "ios-arm64", "--profile"], "error: `--profile` needs a value"),
    ] {
        let mut all = vec!["build", "hello_dev.sq"];
        all.extend(args.iter());
        let o = common::siq_in(&dir, &all);
        assert_eq!((o.status, o.stderr.trim_end()), (1, want), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Apps on a device, where the environment gives one: `SIQ_IOS_DEVICE` (the UDID of a connected, unlocked phone in
/// developer mode), `SIQ_IOS_PROFILE` (a provisioning profile that names the phone), `SIQ_IOS_IDENTITY` (the
/// identity of `codesign` whose certificate the profile has) and `SIQ_IOS_BUNDLE_ID` (an identifier the profile is
/// for; the test installs its apps under it, one after the other, and leaves the last one there). Each app is built
/// with `--sign`, installed (`xcrun devicectl device install app`) and launched with its console
/// (`device process launch --console`, which waits for the program to end): the console has what the program
/// prints, lines ending in `\r\n`, and of a trap the message and the trace. `devicectl` says "exit code 0" of every
/// app, also of one that trapped and left with 101 (seen with `lldb` on the device), so the status is not asked of
/// it. Skipped otherwise; `codesign` needs the keychain, which a remote shell does not open.
#[cfg(target_os = "macos")]
#[test]
fn apps_run_on_a_device() {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let (Some(device), Some(profile), Some(identity), Some(id)) = (var("SIQ_IOS_DEVICE"), var("SIQ_IOS_PROFILE"), var("SIQ_IOS_IDENTITY"), var("SIQ_IOS_BUNDLE_ID")) else {
        eprintln!("skipped: no device for the tests (SIQ_IOS_DEVICE, SIQ_IOS_PROFILE, SIQ_IOS_IDENTITY and SIQ_IOS_BUNDLE_ID)");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tasks = read(&root.join("tests/lib/task_select_par.sq"));
    let net = read(&root.join("tests/lib/net_echo.sq"));
    let trap = "use std.io\nfn pick(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\npub fn main() !io {\n    io.print(\"before\")\n    io.print(\"{pick([1, 2], 5)}\")\n}\n";
    // The app that stays on the device comes last.
    for (name, text, status) in [("tasks", tasks, 0), ("net", net, 0), ("trap", trap.to_string(), 101), ("hello", HELLO.to_string(), 0)] {
        let app = format!("siqtest_{name}");
        let file = format!("{app}.sq");
        let dir = common::program(&file, &text);
        let o = common::siq_in(&dir, &["build", &file, "--target", "ios-arm64", "--bundle-id", &id, "--profile", &profile, "--sign", &identity]);
        assert_eq!(o.status, 0, "{name}: {}", o.stderr);
        let bundle = dir.join(format!("{app}.app"));
        let o = Command::new("codesign").args(["--verify", "--deep", "--strict", "-v"]).arg(&bundle).output().unwrap();
        assert!(o.status.success(), "{name}: {}", common::text(&o.stderr));
        let o = Command::new("xcrun").args(["devicectl", "device", "install", "app", "--device", &device]).arg(&bundle).output().unwrap();
        assert!(o.status.success(), "{name}: devicectl install: {}{}", common::text(&o.stdout), common::text(&o.stderr));
        let o = Command::new("xcrun").args(["devicectl", "device", "process", "launch", "--console", "--terminate-existing", "--device", &device, &id]).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
        assert!(o.status.success(), "{name}: devicectl launch: {out}{err}");
        // `devicectl` reports the launch in lines of its own around the program's.
        let all = format!("{out}{err}");
        if status == 0 {
            let (want, _) = common::interp_full(&text, &[]).unwrap();
            for line in want.lines() {
                assert!(all.lines().any(|l| l == line), "{name}: `{line}` in\n{all}");
            }
        } else {
            for line in ["before", "error: index 5 out of bounds for length 2", "  in pick", "  in main"] {
                assert!(all.lines().any(|l| l.starts_with(line)), "{name}: `{line}` in\n{all}");
            }
        }
    }
}
