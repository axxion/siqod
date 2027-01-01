//! The Android targets (`--target android-arm64`, `android-x64`, `android`): executables for `adb shell` (the
//! programs built for Linux, dynamically linked against bionic), the shared objects of apps (`--lib`, the entry
//! `ANativeActivity_onCreate`, output in the system log) and the signed APKs `siq` packages itself. Everything is
//! checked here without a device; where `adb` finds a booted device or emulator, the programs of the repository
//! also run there (in `adb shell`, for every ABI the device runs) and print what the interpreter prints, and apps
//! are installed, started and read back from the log. Without a device those tests say so and pass.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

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

/// The examples and the test programs of the repository.
fn programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![];
    for dir in ["../examples", "tests/opt", "tests/opt_traps", "tests/heap", "tests/lib", "tests/slow", "tests/comptime"] {
        sources(&root.join(dir), &mut files);
    }
    files.retain(|p| !p.ends_with("errors.sq") && !p.ends_with("concurrency.sq"));
    files
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// The debug key of the tests (kept in the repository, so that an app the tests installed can be replaced).
fn test_key() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/android/debug-key")
}

/// `siq build NAME --target TARGET FLAGS -o image.out` with the tests' debug key: the image, the errors (one line
/// each), or `None` for a program that does not check or has no `main`.
fn build(name: &str, text: &str, target: &str, flags: &[&str]) -> Option<Result<Vec<u8>, Vec<String>>> {
    let dir = common::program(name, text);
    let mut args = vec!["build", name, "--target", target, "-o", "image.out"];
    args.extend_from_slice(flags);
    let o = Command::new(common::siq()).current_dir(&dir).args(&args).env("SIQ_ANDROID_KEY", test_key()).output().unwrap();
    let bytes = std::fs::read(dir.join("image.out"));
    let _ = std::fs::remove_dir_all(&dir);
    if o.status.success() {
        return Some(Ok(bytes.unwrap()));
    }
    let stderr = common::text(&o.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    let errors: Vec<String> = lines.iter().filter(|l| l.starts_with("error")).map(|l| l.to_string()).collect();
    let placed = lines.windows(2).any(|w| w[0].starts_with("error") && w[1].starts_with("  --> "));
    if placed || errors.is_empty() || errors.iter().any(|e| e.contains("has no `fn main`")) {
        return None;
    }
    Some(Err(errors.into_iter().map(|e| e.strip_prefix("error: ").map(str::to_string).unwrap_or(e)).collect()))
}

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

fn u64_at(b: &[u8], at: usize) -> usize {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize
}

fn cstr(b: &[u8], at: usize) -> String {
    let end = at + b[at..].iter().position(|&c| c == 0).unwrap();
    String::from_utf8_lossy(&b[at..end]).to_string()
}

/// What `check_image` reads from an Android image.
struct Image {
    interpreter: Option<String>,
    needed: Vec<String>,
    soname: Option<String>,
    /// Defined dynamic symbols (name, value).
    exports: Vec<(String, usize)>,
    sections: Vec<String>,
}

/// Check the headers of an Android image (`aarch64` or x86-64) and read its dynamic linking: position-independent,
/// segments on pages of 16 KiB (64 KiB on AArch64) at offsets congruent to their addresses, section headers with a
/// `.dynamic` whose offset and size are the dynamic segment's and whose link is a string table, as bionic wants.
fn check_image(name: &str, b: &[u8], arm: bool) -> Image {
    assert_eq!(&b[..4], b"\x7fELF", "{name}: not ELF");
    assert_eq!(u16_at(b, 16), 3, "{name}: not position-independent");
    assert_eq!(u16_at(b, 18), if arm { 183 } else { 62 }, "{name}: machine");
    let page = if arm { 0x1_0000 } else { 0x4000 };
    let (phoff, phnum) = (u64_at(b, 32), u16_at(b, 56));
    let mut interpreter = None;
    let mut dynamic = None;
    for k in 0..phnum {
        let at = phoff + 56 * k;
        let (kind, off, vaddr, filesz) = (u32_at(b, at), u64_at(b, at + 8), u64_at(b, at + 16), u64_at(b, at + 32));
        if kind == 1 {
            assert_eq!(u64_at(b, at + 48), page, "{name}: segment {k} alignment");
            assert_eq!(off % page, vaddr % page, "{name}: segment {k} offset");
        } else if kind == 3 {
            interpreter = Some(cstr(b, off));
        } else if kind == 2 {
            dynamic = Some((off, filesz));
        }
    }
    let (dyn_off, dyn_size) = dynamic.unwrap_or_else(|| panic!("{name}: no dynamic segment"));
    let (shoff, shnum, shstrndx) = (u64_at(b, 40), u16_at(b, 60), u16_at(b, 62));
    assert_eq!(u16_at(b, 58), 64, "{name}: section header size");
    assert!(shnum > 0 && shstrndx < shnum, "{name}: section headers");
    let sh = |k: usize, f: usize| u64_at(b, shoff + 64 * k + f);
    let sh32 = |k: usize, f: usize| u32_at(b, shoff + 64 * k + f);
    let strtab = sh(shstrndx, 24);
    let sections: Vec<String> = (0..shnum).map(|k| cstr(b, strtab + sh32(k, 0))).collect();
    let d = sections.iter().position(|s| s == ".dynamic").unwrap_or_else(|| panic!("{name}: no .dynamic in {sections:?}"));
    assert_eq!(sh32(d, 4), 6, "{name}: .dynamic type");
    assert_eq!((sh(d, 24), sh(d, 32)), (dyn_off, dyn_size), "{name}: .dynamic is not the dynamic segment");
    assert_eq!(sh32(sh32(d, 40), 4), 3, "{name}: .dynamic links no string table");
    // The dynamic section: strings, symbols, needed libraries, the name.
    let mut tags = vec![];
    let mut at = dyn_off;
    loop {
        let (tag, val) = (u64_at(b, at), u64_at(b, at + 8));
        if tag == 0 {
            break;
        }
        tags.push((tag, val));
        at += 16;
    }
    let get = |t: usize| tags.iter().find(|x| x.0 == t).map(|x| x.1);
    let (strs, syms, hash) = (get(5).unwrap(), get(6).unwrap(), get(4).expect("DT_HASH"));
    let needed = tags.iter().filter(|x| x.0 == 1).map(|x| cstr(b, strs + x.1)).collect();
    let soname = get(14).map(|v| cstr(b, strs + v));
    let nsym = u32_at(b, hash + 4);
    let mut exports = vec![];
    for k in 1..nsym {
        let s = syms + 24 * k;
        if u16_at(b, s + 6) != 0 {
            exports.push((cstr(b, strs + u32_at(b, s)), u64_at(b, s + 8)));
        }
    }
    Image { interpreter, needed, soname, exports, sections }
}

/// Every program that builds for Linux builds for Android: executables for both architectures (bionic's loader,
/// `libc.so`), and app libraries that export the entry `NativeActivity` calls; a program the Linux backend
/// rejects is rejected with the same errors.
#[test]
fn programs_build_for_android_where_they_build_for_linux() {
    // The programs are independent: eight at a time (a serial pass was 125 s).
    let built: usize = common::parallel(&programs(), |path| {
        let text = read(path);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(linux) = build("t.sq", &text, "linux", &[]) else { return 0 };
        for (target, arm) in [("android-x64", false), ("android-arm64", true)] {
            let exe = build("t.sq", &text, target, &["--exe"]).unwrap();
            match (&linux, exe) {
                (Ok(_), Ok(image)) => {
                    let i = check_image(&name, &image, arm);
                    assert_eq!(i.interpreter.as_deref(), Some("/system/bin/linker64"), "{name}");
                    assert_eq!(i.needed.first().map(String::as_str), Some("libc.so"), "{name}");
                    assert!(i.needed.iter().all(|n| !n.contains(".so.")), "{name}: glibc names {:?}", i.needed);
                }
                (Err(a), Err(b)) => assert_eq!(a, &b, "{name}: the errors differ"),
                (a, b) => panic!("{name}: linux {:?}, {target} {:?}", a.as_ref().err(), b.err()),
            }
        }
        if linux.is_ok() {
            let image = match build("t.sq", &text, "android-arm64", &["--lib"]).unwrap() {
                Ok(image) => image,
                // A library of its own, which an app cannot load.
                Err(e) => {
                    assert!(text.contains("@link") && e.len() == 1 && e[0].starts_with("error[E0218]: "), "{name}: {e:?}");
                    return 0;
                }
            };
            let i = check_image(&name, &image, true);
            assert_eq!(i.interpreter, None, "{name}");
            assert_eq!(i.soname.as_deref(), Some("libt.so"), "{name}");
            assert!(i.needed.contains(&"liblog.so".to_string()) && i.needed.contains(&"libandroid.so".to_string()), "{name}: {:?}", i.needed);
            assert!(i.exports.iter().any(|e| e.0 == "ANativeActivity_onCreate"), "{name}: exports {:?}", i.exports);
            for s in [".dynsym", ".dynstr", ".text", ".dynamic"] {
                assert!(i.sections.iter().any(|x| x == s), "{name}: {s} in {:?}", i.sections);
            }
            return 1;
        }
        0
    })
    .into_iter()
    .sum();
    assert!(built >= 100, "{built} programs built");
}

/// The files of a zip archive: (name, data offset, data), checking that each is stored (not compressed), with its
/// CRC-32, and that the central directory agrees with the local headers. Also the offset of the directory.
fn unzip(apk: &[u8]) -> (Vec<(String, usize, Vec<u8>)>, usize, usize) {
    let eocd = (0..apk.len() - 21).rev().find(|&k| u32_at(apk, k) == 0x0605_4b50).expect("no end of central directory");
    let (count, dir_at) = (u16_at(apk, eocd + 10), u32_at(apk, eocd + 16));
    let mut files = vec![];
    let mut at = dir_at;
    for _ in 0..count {
        assert_eq!(u32_at(apk, at), 0x0201_4b50, "central directory entry");
        let (method, crc, size, name_len, extra_len, comment_len, local) =
            (u16_at(apk, at + 10), u32_at(apk, at + 16), u32_at(apk, at + 20), u16_at(apk, at + 28), u16_at(apk, at + 30), u16_at(apk, at + 32), u32_at(apk, at + 42));
        let name = String::from_utf8_lossy(&apk[at + 46..at + 46 + name_len]).to_string();
        assert_eq!(method, 0, "{name}: compressed");
        assert_eq!(u32_at(apk, local), 0x0403_4b50, "{name}: local header");
        let data_at = local + 30 + u16_at(apk, local + 26) + u16_at(apk, local + 28);
        let data = apk[data_at..data_at + size].to_vec();
        assert_eq!(crc32(&data), crc, "{name}: CRC-32");
        files.push((name, data_at, data));
        at += 46 + name_len + extra_len + comment_len;
    }
    (files, dir_at, eocd)
}

fn crc32(data: &[u8]) -> usize {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    (crc ^ 0xFFFF_FFFF) as usize
}

/// The values of a sequence of length-prefixed (32-bit) parts.
fn parts(mut b: &[u8]) -> Vec<&[u8]> {
    let mut out = vec![];
    while !b.is_empty() {
        let n = u32_at(b, 0);
        out.push(&b[4..4 + n]);
        b = &b[4 + n..];
    }
    out
}

/// The v2 content digest of the three sections of an APK.
fn content_digest(sections: &[&[u8]]) -> Vec<u8> {
    let mut chunks = vec![0x5a];
    let n: usize = sections.iter().map(|s| s.len().div_ceil(1 << 20)).sum();
    chunks.extend_from_slice(&(n as u32).to_le_bytes());
    for s in sections {
        for c in s.chunks(1 << 20) {
            let mut m = vec![0xa5];
            m.extend_from_slice(&(c.len() as u32).to_le_bytes());
            m.extend_from_slice(c);
            chunks.extend_from_slice(&common::sha256::sha256(&m));
        }
    }
    common::sha256::sha256(&chunks).to_vec()
}

/// The SDK, when there is one: `ANDROID_HOME`, `ANDROID_SDK_ROOT`, or where Android Studio puts it.
fn sdk() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        places.push(Path::new(&local).join("Android/Sdk"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        places.push(Path::new(&home).join("Android/Sdk"));
        places.push(Path::new(&home).join("Library/Android/sdk"));
    }
    places.into_iter().find(|p| p.is_dir())
}

/// A tool of the newest build tools of the SDK (`apksigner`, `aapt`), when they are there.
fn build_tool(name: &str) -> Option<PathBuf> {
    let dir = sdk()?.join("build-tools");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.map(|e| e.unwrap().path()).collect();
    versions.sort();
    let suffix = if cfg!(windows) { if name == "apksigner" { ".bat" } else { ".exe" } } else { "" };
    versions.into_iter().rev().map(|v| v.join(format!("{name}{suffix}"))).find(|p| p.exists())
}

fn run_tool(tool: &Path, args: &[&str]) -> Output {
    if cfg!(windows) && tool.extension().is_some_and(|e| e == "bat") {
        Command::new("cmd").arg("/c").arg(tool).args(args).output().unwrap()
    } else {
        Command::new(tool).args(args).output().unwrap()
    }
}

const HELLO: &str = "use std.io\npub fn main() !io {\n    io.print(\"hello from {\"Siqod\"}\")\n    io.eprint(\"and its standard error\")\n}\n";

/// The APK: stored entries (the manifest, a shared object per ABI on a 16 KiB page), the manifest in binary XML,
/// and an APK Signature Scheme v2 block whose content digest is the archive's and whose signer's key is the one of
/// its certificate; the same program gives the same bytes. Where the SDK's build tools are, `apksigner verify`
/// accepts it and `aapt` reads the package, the activity and the native code.
/// A debug key file whose number is no P-256 private key (0, or the order of the curve or more) is an error of the build, not a panic.
#[test]
fn a_debug_key_out_of_range_is_an_error() {
    let dir = common::program("hello.sq", HELLO);
    let key = dir.join("debug-key");
    for digits in ["0".repeat(64), "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551".to_string(), "f".repeat(64)] {
        std::fs::write(&key, digits).unwrap();
        let args = ["build", "hello.sq", "--target", "android", "-o", "image.out"];
        let o = Command::new(common::siq()).current_dir(&dir).args(args).env("SIQ_ANDROID_KEY", &key).output().unwrap();
        let stderr = common::text(&o.stderr);
        assert!(!o.status.success() && stderr.contains("does not hold a debug key (0, or not below the order of P-256)"), "{stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apks_are_signed_zip_archives() {
    let apk = build("hello.sq", HELLO, "android", &[]).unwrap().unwrap();
    assert_eq!(build("hello.sq", HELLO, "android", &[]).unwrap().unwrap(), apk, "not reproducible");
    let (files, dir_at, eocd) = unzip(&apk);
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["AndroidManifest.xml", "lib/arm64-v8a/libhello.so", "lib/x86_64/libhello.so"]);
    for (name, at, data) in &files {
        if name.ends_with(".so") {
            assert_eq!(at % 16384, 0, "{name} is not on a page");
            check_image(name, data, name.contains("arm64"));
        }
    }
    let manifest = &files[0].2;
    assert_eq!((u16_at(manifest, 0), u32_at(manifest, 4)), (3, manifest.len()), "binary XML header");
    let utf16: Vec<u8> = "dev.siqod.hello".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    assert!(manifest.windows(utf16.len()).any(|w| w == utf16), "no package name in the manifest");
    // The signing block just before the central directory.
    assert_eq!(&apk[dir_at - 16..dir_at], b"APK Sig Block 42");
    let size = u64_at(&apk, dir_at - 24);
    let start = dir_at - size - 8;
    assert_eq!(u64_at(&apk, start), size);
    let (len, id) = (u64_at(&apk, start + 8), u32_at(&apk, start + 16));
    assert_eq!(id, 0x7109_871a, "no v2 block");
    let value = &apk[start + 20..start + 16 + len];
    let signers = parts(parts(value)[0]);
    assert_eq!(signers.len(), 1);
    let signer = parts(signers[0]);
    let (signed, signatures, public) = (signer[0], parts(signer[1]), signer[2]);
    let signed = parts(signed);
    assert_eq!(u32_at(parts(signed[0])[0], 0), 0x0201, "ECDSA with SHA-256");
    let mut end = apk[eocd..].to_vec();
    end[16..20].copy_from_slice(&(start as u32).to_le_bytes());
    let d = &parts(signed[0])[0][4..];
    assert_eq!(&parts(d)[0], &content_digest(&[&apk[..start], &apk[dir_at..eocd], &end]).as_slice(), "content digest");
    assert_eq!(u32_at(signatures[0], 0), 0x0201);
    let cert = parts(signed[1])[0];
    assert!(cert.windows(public.len()).any(|w| w == public), "the signer's key is not the certificate's");
    let Some(apksigner) = build_tool("apksigner") else {
        eprintln!("skipped `apksigner verify`: no Android SDK build tools");
        return;
    };
    let dir = common::scratch("apk");
    let file = dir.join("hello.apk");
    std::fs::write(&file, &apk).unwrap();
    let f = file.to_string_lossy().to_string();
    let v = run_tool(&apksigner, &["verify", "-v", &f]);
    let said = common::text(&v.stdout) + &common::text(&v.stderr);
    if said.contains("JAVA_HOME") || said.contains("java") && !v.status.success() && !said.contains("DOES NOT VERIFY") {
        eprintln!("skipped `apksigner verify`: no Java ({said})");
    } else {
        assert!(v.status.success() && said.contains("Verified using v2 scheme (APK Signature Scheme v2): true"), "{said}");
    }
    if let Some(aapt) = build_tool("aapt") {
        let b = common::text(&run_tool(&aapt, &["dump", "badging", &f]).stdout);
        for want in ["package: name='dev.siqod.hello'", "launchable-activity: name='android.app.NativeActivity'", "native-code: 'arm64-v8a' 'x86_64'", "sdkVersion:'24'"] {
            assert!(b.contains(want), "{want} in {b}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--exe` and `--apk` belong to the Android and iOS targets (`--lib` also writes a shared library on Windows, Linux and macOS: `tests/dll.rs`); `--target android` makes only APKs; an app may call C
/// functions of the system's libraries only (E0218).
#[test]
fn android_options_are_checked() {
    for (args, want) in [
        (vec!["--target", "linux", "--exe"], "error: `--exe` and `--apk` are for the Android and iOS targets"),
        (vec!["--target", "android", "--lib"], "error: `--target android` builds an APK for both architectures; `--exe` and `--lib` need `android-arm64` or `android-x64`"),
    ] {
        let dir = common::program("hello.sq", HELLO);
        let mut all = vec!["build", "hello.sq"];
        all.extend(args.iter());
        let o = common::siq_in(&dir, &all);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((o.status, o.stderr.trim_end()), (1, want), "{args:?}");
    }
    let sqlite = "@link(\"sqlite3\")\nextern \"c\" {\n    fn sqlite3_libversion_number() -> I32\n}\npub fn main() !ffi !unsafe {\n    let _v = unsafe { sqlite3_libversion_number() }\n}\n";
    for flags in [vec!["--lib"], vec!["--apk"]] {
        let e = build("s.sq", sqlite, "android-arm64", &flags).unwrap().unwrap_err();
        assert!(e.len() == 1 && e[0].starts_with("error[E0218]: `sqlite3_libversion_number` comes from `sqlite3`"), "{e:?}");
    }
    let exe = build("s.sq", sqlite, "android-arm64", &["--exe"]).unwrap().unwrap();
    assert!(check_image("sqlite", &exe, true).needed.contains(&"libsqlite3.so".to_string()));
    let libm = "extern \"c\" {\n    fn cos(x: Float) -> Float\n}\npub fn main() !ffi !unsafe {\n    let _v = unsafe { cos(0.0) }\n}\n";
    let lib = build("m.sq", libm, "android-x64", &["--lib"]).unwrap().unwrap();
    assert!(check_image("libm", &lib, false).needed.contains(&"libm.so".to_string()));
}

/// `-g`: the DWARF sections and a symbol table of the functions after the image, whose loaded part is the image
/// without `-g`.
#[test]
fn debug_information_follows_android_images() {
    for (target, flags) in [("android-arm64", "--exe"), ("android-x64", "--lib")] {
        let plain = build("hello.sq", HELLO, target, &[flags]).unwrap().unwrap();
        let image = build("hello.sq", HELLO, target, &[flags, "-g"]).unwrap().unwrap();
        let i = check_image("debug", &image, target.ends_with("arm64"));
        for n in [".text", ".debug_info", ".debug_line", ".symtab", ".dynamic"] {
            assert!(i.sections.iter().any(|x| x == n), "{n} in {:?}", i.sections);
        }
        let loaded = (0..u16_at(&plain, 56)).map(|k| 64 + 56 * k).filter(|&at| u32_at(&plain, at) == 1).map(|at| u64_at(&plain, at + 8) + u64_at(&plain, at + 32)).max().unwrap();
        assert!(image[64..loaded] == plain[64..loaded], "{target}: the image itself is the same");
    }
}

// ------------------------------------------------------------ on a device

/// `adb`, from the SDK or the path.
fn adb_path() -> PathBuf {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    sdk().map(|s| s.join("platform-tools").join(exe)).filter(|p| p.exists()).unwrap_or_else(|| PathBuf::from(exe))
}

fn adb(args: &[&str]) -> Output {
    Command::new(adb_path()).args(args).output().unwrap()
}

/// The ABIs of the booted device or emulator `adb` talks to (`ANDROID_SERIAL` chooses one of several) that the
/// targets cover, or `None` when there is none (or `SIQ_ANDROID_DEVICE=none` keeps the tests off the device).
fn device_abis() -> Option<(std::sync::MutexGuard<'static, ()>, Vec<&'static str>)> {
    if std::env::var("SIQ_ANDROID_DEVICE").is_ok_and(|v| v == "none") {
        return None;
    }
    // One test on the device at a time: under the load of several, the log dropped lines.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let o = Command::new(adb_path()).args(["shell", "getprop", "sys.boot_completed"]).output().ok()?;
    if !o.status.success() || common::text(&o.stdout).trim() != "1" {
        return None;
    }
    let list = common::text(&adb(&["shell", "getprop", "ro.product.cpu.abilist"]).stdout);
    let abis: Vec<&'static str> = ["x86_64", "arm64-v8a"].into_iter().filter(|a| list.trim().split(',').any(|x| x == *a)).collect();
    if abis.is_empty() { None } else { Some((one, abis)) }
}

fn target_of(abi: &str) -> &'static str {
    if abi == "x86_64" { "android-x64" } else { "android-arm64" }
}

/// Every program of the repository built for the device's ABIs (`--exe`, with leak checks) and run in `adb shell`
/// prints what the interpreter prints (the `.out` file of programs too slow for it) on standard output, traps where
/// it traps (an `error:` line and the trace, status 101), and ends with status 0 otherwise; programs calling C
/// (through bionic) end with status 0.
#[test]
fn programs_run_on_android_like_on_the_interpreter() {
    let Some((_one, abis)) = device_abis() else {
        eprintln!("skipped: no booted Android device or emulator (adb)");
        return;
    };
    let remote = format!("/data/local/tmp/siqod-test-{}", std::process::id());
    for abi in abis {
        let dir = common::scratch(&format!("android-{abi}"));
        let mut cases = vec![];
        for (k, path) in programs().into_iter().enumerate() {
            let text = read(&path);
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            // The HTTP server example serves until it is stopped; `ffi_many_args` needs a library of its own,
            // `sqlite` the SQLite library.
            if name == "http_server" || name == "server" || name == "ffi_many_args" || name == "sqlite" {
                continue;
            }
            let Some(Ok(image)) = build(&format!("{name}.sq"), &text, target_of(abi), &["--exe", "--check-leaks"]) else { continue };
            // Names repeat across directories.
            let file = format!("p{k}_{name}");
            std::fs::write(dir.join(&file), image).unwrap();
            cases.push((path, name, file, text));
        }
        let o = adb(&["push", &dir.to_string_lossy(), &remote]);
        assert!(o.status.success(), "adb push: {}", common::text(&o.stderr));
        let _ = adb(&["shell", &format!("chmod 755 {remote}/*")]);
        let mut compared = 0;
        for (path, name, file, text) in &cases {
            let o = adb(&["shell", &format!("cd {remote} && ./{file}")]);
            let (stdout, stderr) = (common::text(&o.stdout), common::text(&o.stderr));
            let status = o.status.code();
            let expected = path.with_extension("out");
            if text.contains("extern \"c\"") {
                assert_eq!(status, Some(0), "{abi} {name}: {stderr}");
            } else if expected.exists() {
                assert_eq!(stdout, read(&expected), "{abi} {name}: output");
                assert_eq!(status, Some(0), "{abi} {name}: {stderr}");
            } else {
                let (out, trap) = common::interp_full(text, &[]).expect("the interpreter runs it");
                assert_eq!(stdout, out, "{abi} {name}: output");
                match trap {
                    None => assert_eq!(status, Some(0), "{abi} {name}: {stderr}"),
                    Some(msg) => {
                        assert_eq!(status, Some(101), "{abi} {name}: exit status");
                        let err = stderr.trim_end();
                        // The message, the two sides of a failed contract, then the call trace (as in macos.rs).
                        assert!(err.starts_with("error: ") && err.lines().skip(1).all(|l| ["  in ", "  left: ", "  right: "].iter().any(|p| l.starts_with(p))), "{abi} {name}: trap `{err}`, interpreter `{msg}`");
                    }
                }
            }
            compared += 1;
        }
        let _ = adb(&["shell", &format!("rm -rf {remote}")]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(compared >= 100, "{abi}: {compared} programs compared");
    }
}

/// Callbacks (5.6c4) on the device: `qsort` and `bsearch` of bionic call comparisons written in Siqod, function pointers
/// are called (the output of `tests/standalone/callbacks_qsort.out`), and a callback on a thread of the C library
/// ends the program with its message and status 101.
#[test]
fn c_callbacks_run_on_android() {
    let Some((_one, abis)) = device_abis() else {
        eprintln!("skipped: no booted Android device or emulator (adb)");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/standalone");
    let remote = format!("/data/local/tmp/siqod-callbacks-{}", std::process::id());
    for abi in abis {
        let dir = common::scratch(&format!("android-callbacks-{abi}"));
        for name in ["callbacks_qsort", "callbacks_thread_posix"] {
            let text = read(&root.join(format!("{name}.sq")));
            let image = build(&format!("{name}.sq"), &text, target_of(abi), &["--exe", "--check-leaks"]).unwrap().unwrap();
            std::fs::write(dir.join(name), image).unwrap();
        }
        let o = adb(&["push", &dir.to_string_lossy(), &remote]);
        assert!(o.status.success(), "adb push: {}", common::text(&o.stderr));
        let _ = adb(&["shell", &format!("chmod 755 {remote}/*")]);
        let o = adb(&["shell", &format!("cd {remote} && ./callbacks_qsort")]);
        assert_eq!(o.status.code(), Some(0), "{abi}: {}", common::text(&o.stderr));
        assert_eq!(common::text(&o.stdout), read(&root.join("callbacks_qsort.out")), "{abi}");
        let o = adb(&["shell", &format!("cd {remote} && ./callbacks_thread_posix")]);
        assert_eq!(o.status.code(), Some(101), "{abi}");
        assert!(common::text(&o.stderr).contains("error: a C callback arrived on a thread that Siqod did not start"), "{abi}: {}", common::text(&o.stderr));
        let _ = adb(&["shell", &format!("rm -rf {remote}")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The lines the app `id` logged under the tag `siq` (`I` for standard output, `E` for standard error) until it
/// logged its status under `siq-status`, and that status: started with `am start` after the log was cleared.
fn run_app(id: &str) -> (Vec<String>, Vec<String>, String) {
    let _ = adb(&["logcat", "-c"]);
    let o = adb(&["shell", "am", "start", "-W", "-n", &format!("{id}/android.app.NativeActivity")]);
    assert!(o.status.success() && !common::text(&o.stdout).contains("Error"), "am start: {}{}", common::text(&o.stdout), common::text(&o.stderr));
    let started = Instant::now();
    loop {
        let log = common::text(&adb(&["logcat", "-d", "-v", "brief", "-s", "siq:*", "siq-status:*"]).stdout);
        let lines: Vec<&str> = log.lines().collect();
        if let Some(end) = lines.iter().position(|l| l.starts_with("I/siq-status")) {
            // `I/siq     (  pid): text`
            let text = |l: &&str| l.split_once("): ").map_or(String::new(), |x| x.1.to_string());
            let out = lines[..end].iter().filter(|l| l.starts_with("I/siq ")).map(text).collect();
            let err = lines[..end].iter().filter(|l| l.starts_with("E/siq ")).map(text).collect();
            return (out, err, text(&lines[end]));
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{id} logged no status:\n{log}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Apps built for each ABI of the device install, start from the launcher's intent and log what the program
/// prints, line by line, then `exit 0`; a trap logs its message and trace and `exit 101`, and the app is not started
/// again; a leak found by `--check-leaks` ends with `exit 102`. Tasks, timers and the standard library work there.
#[test]
fn apps_log_what_programs_print() {
    let Some((_one, abis)) = device_abis() else {
        eprintln!("skipped: no booted Android device or emulator (adb)");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tasks = read(&root.join("tests/lib/task_select_par.sq"));
    let net = read(&root.join("tests/lib/net_echo.sq"));
    let trap = "use std.io\nfn pick(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\npub fn main() !io {\n    io.print(\"before\")\n    io.print(\"{pick([1, 2], 5)}\")\n}\n";
    let leak = "use std.io\npub fn main() !io !unsafe {\n    unsafe {\n        let _c = \"never freed\".to_c()\n    }\n    io.print(\"done\")\n}\n";
    let long = format!("use std.io\npub fn main() !io {{\n    io.print(\"{}\")\n    io.print(\"a\\nb\")\n    io.print(\"\")\n}}\n", "x".repeat(2500));
    for abi in abis {
        for (name, text, flags, status) in [("hello", HELLO.to_string(), vec![], "exit 0"), ("tasks", tasks.clone(), vec![], "exit 0"), ("net", net.clone(), vec![], "exit 0"), ("trap", trap.to_string(), vec![], "exit 101"), ("leak", leak.to_string(), vec!["--check-leaks"], "exit 102"), ("lines", long.clone(), vec![], "exit 0")] {
            let app = format!("siqtest_{name}");
            let id = format!("dev.siqod.{app}");
            let mut f = vec!["--apk"];
            f.extend(flags.iter());
            let apk = build(&format!("{app}.sq"), &text, target_of(abi), &f).unwrap().unwrap();
            let dir = common::scratch("android-app");
            let file = dir.join(format!("{app}.apk"));
            std::fs::write(&file, apk).unwrap();
            let _ = adb(&["uninstall", &id]);
            let o = adb(&["install", &file.to_string_lossy()]);
            assert!(o.status.success(), "{abi} {name}: adb install: {}{}", common::text(&o.stdout), common::text(&o.stderr));
            let (out, err, got) = run_app(&id);
            assert_eq!(got, status, "{abi} {name}: {out:?} {err:?}");
            if status == "exit 0" {
                let (want, trap) = common::interp_full(&text, &[]).unwrap();
                assert_eq!(trap, None);
                let want: Vec<String> = want.lines().flat_map(|l| if l.is_empty() { vec![String::new()] } else { l.as_bytes().chunks(1000).map(|c| String::from_utf8_lossy(c).to_string()).collect() }).collect();
                assert_eq!(out, want, "{abi} {name}: output");
                assert!(err.is_empty() || name == "hello", "{abi} {name}: {err:?}");
                if name == "hello" {
                    assert_eq!(err, ["and its standard error"]);
                }
            } else if status == "exit 101" {
                assert_eq!(out, ["before"]);
                assert_eq!(err.first().map(String::as_str), Some("error: index 5 out of bounds for length 2"), "{abi} {name}: {err:?}");
                assert!(err.len() > 1 && err[1..].iter().all(|l| l.starts_with("  in ")), "{abi} {name}: {err:?}");
            } else {
                assert_eq!(err.first().map(String::as_str), Some("error: memory leaked: objects are still alive at exit"), "{abi} {name}: {err:?}");
            }
            // Not started again after the program ended.
            std::thread::sleep(Duration::from_secs(1));
            let again = common::text(&adb(&["logcat", "-d", "-s", "siq-status:*"]).stdout);
            assert_eq!(again.lines().filter(|l| l.contains("exit ")).count(), 1, "{abi} {name}: {again}");
            let _ = adb(&["uninstall", &id]);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// In `adb shell` the crash handler of the Linux runtime works: a stack overflow and a wild pointer stop with a
/// message, the trace and status 101, and so does a program that asks for more memory than there is.
#[test]
fn crashes_on_android_end_with_a_message_and_a_trace() {
    let Some((_one, abis)) = device_abis() else {
        eprintln!("skipped: no booted Android device or emulator (adb)");
        return;
    };
    let cases = [
        ("fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n", "error: stack overflow: recursion too deep", "  in depth"),
        ("use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n", "error: invalid memory access", "  in peek"),
        ("use std.io\npub fn main() !io {\n    let xs: List[Int] = List.with_capacity(1 << 45)\n    io.print(\"{xs.len()}\")\n}\n", "error: out of memory", ""),
    ];
    let remote = format!("/data/local/tmp/siqod-crash-{}", std::process::id());
    let _ = adb(&["shell", &format!("mkdir -p {remote}")]);
    for abi in abis {
        for (i, (text, want, frame)) in cases.iter().enumerate() {
            let image = build("c.sq", text, target_of(abi), &["--exe", "-g"]).unwrap().unwrap();
            let dir = common::scratch("android-crash");
            let file = dir.join(format!("c{i}"));
            std::fs::write(&file, image).unwrap();
            let _ = adb(&["push", &file.to_string_lossy(), &format!("{remote}/c{i}")]);
            let o = adb(&["shell", &format!("chmod 755 {remote}/c{i} && {remote}/c{i}")]);
            let err = common::text(&o.stderr);
            assert_eq!(o.status.code(), Some(101), "{abi} {want}: {err}");
            assert_eq!(err.lines().next(), Some(*want), "{abi}");
            assert!(err.lines().nth(1).unwrap_or("").starts_with(frame), "{abi} {want}: {err}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    let _ = adb(&["shell", &format!("rm -rf {remote}")]);
}

/// The Siqod compiler built for Android (an executable that calls C through bionic) compiles itself on the device
/// into the bytes the compiler under test makes of it for the same target.
#[test]
fn the_siqod_compiler_compiles_itself_on_android() {
    let Some((_one, abis)) = device_abis() else {
        eprintln!("skipped: no booted Android device or emulator (adb)");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let remote = format!("/data/local/tmp/siqod-self-{}", std::process::id());
    let dir = common::scratch("android-self");
    let pkg = dir.join("selfhost");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::copy(root.join("siq.toml"), pkg.join("siq.toml")).unwrap();
    for e in std::fs::read_dir(root.join("src")).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, pkg.join("src").join(p.file_name().unwrap())).unwrap();
    }
    let o = adb(&["push", &pkg.to_string_lossy(), &format!("{remote}/selfhost")]);
    assert!(o.status.success(), "adb push: {}", common::text(&o.stderr));
    // The architecture the device runs natively (the first of its list) only: a translated one takes long.
    let abi = abis[0];
    let target = target_of(abi);
    let reference = dir.join("siq");
    let o = Command::new(common::siq()).current_dir(&root).args(["build", "--target", target, "--exe", "-o"]).arg(&reference).output().unwrap();
    assert!(o.status.success(), "{}", common::text(&o.stderr));
    let _ = adb(&["push", &reference.to_string_lossy(), &format!("{remote}/siq")]);
    let o = adb(&["shell", &format!("cd {remote} && chmod 755 siq && ./siq build selfhost --target {target} --exe -o ours")]);
    assert!(o.status.success(), "{abi}: {}{}", common::text(&o.stdout), common::text(&o.stderr));
    let ours = dir.join("ours");
    let _ = adb(&["pull", &format!("{remote}/ours"), &ours.to_string_lossy()]);
    let (want, got) = (std::fs::read(&reference).unwrap(), std::fs::read(&ours).unwrap());
    let _ = adb(&["shell", &format!("rm -rf {remote}")]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(want == got, "{abi}: the Siqod compiler on Android wrote another executable (lengths {} and {})", want.len(), got.len());
}