//! The Windows executables carry an application manifest (`.rsrc`, resource type 24) that asks for `asInvoker`, so
//! Windows does not take a program named `setup` or `update` for an installer and ask for elevation. The image is
//! built for the target `windows` on every host; on Windows it must still run, and every build gives the same bytes.

mod common;

use common::build_target;

const SRC: &str = "use std.io\npub fn main() !io {\n    io.print(\"manifest ok\")\n}\n";

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// The bytes of the resource of type `kind` in the image, found by walking the resource directory
/// (type, name, language, data entry), with every range checked against the file.
fn resource(img: &[u8], kind: usize) -> Option<Vec<u8>> {
    let pe = u32_at(img, 60);
    assert_eq!(&img[pe..pe + 4], b"PE\0\0");
    let nsec = u16_at(img, pe + 6);
    let opt = pe + 24;
    let dir = opt + 112 + 2 * 8; // data directory 2: resources
    let (rva, size) = (u32_at(img, dir), u32_at(img, dir + 4));
    if rva == 0 || size == 0 {
        return None;
    }
    let sec = opt + u16_at(img, pe + 20);
    let to_file = |r: usize| -> usize {
        for k in 0..nsec {
            let s = sec + 40 * k;
            let (va, raw, ptr) = (u32_at(img, s + 12), u32_at(img, s + 16), u32_at(img, s + 20));
            if r >= va && r < va + raw {
                return ptr + (r - va);
            }
        }
        panic!("rva {r:#x} is in no section");
    };
    let base = to_file(rva);
    let mut at = base;
    for level in 0..3 {
        assert_eq!(u16_at(img, at + 12), 0, "no named entries");
        assert_eq!(u16_at(img, at + 14), 1, "one entry per level");
        let (id, off) = (u32_at(img, at + 16), u32_at(img, at + 20));
        if level == 0 && id != kind {
            return None;
        }
        if level < 2 {
            assert!(off & 0x8000_0000 != 0, "level {level} points at a directory");
        }
        at = base + (off & 0x7FFF_FFFF);
    }
    let (data_rva, len) = (u32_at(img, at), u32_at(img, at + 4));
    let from = to_file(data_rva);
    Some(img[from..from + len].to_vec())
}

fn build(name: &str) -> Vec<u8> {
    build_target(name, SRC, "windows", false).expect("the program builds").unwrap_or_else(|e| panic!("{e:?}"))
}

#[test]
fn the_windows_image_has_an_as_invoker_manifest() {
    let img = build("manifest.sq");
    assert_eq!(&img[..2], b"MZ");
    let m = String::from_utf8(resource(&img, 24).expect("an RT_MANIFEST resource")).unwrap();
    assert!(m.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<assembly "), "{m}");
    assert!(m.contains("<requestedExecutionLevel level=\"asInvoker\" uiAccess=\"false\"/>"), "{m}");
    assert!(m.contains("<supportedOS Id=\"{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}\"/>"), "{m}");
    assert!(m.ends_with("</assembly>\n"));
}

#[test]
fn the_image_with_the_manifest_is_the_same_bytes_every_time() {
    assert!(build("manifest.sq") == build("manifest.sq"));
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn the_image_with_the_manifest_runs() {
    let path = common::build_exe("manifest_run", SRC, &[]).unwrap_or_else(|e| panic!("{e}"));
    let img = std::fs::read(&path).unwrap();
    assert!(resource(&img, 24).is_some());
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "manifest ok\n");
}
