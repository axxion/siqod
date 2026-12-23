//! `siq art` (5.11k, A11 of `docs/art-design.md`): the tools for a model working on code-made art, each run headless.
//!
//! - `siq art shot` builds `examples/art/shot_scene` natively and runs it with the fixed settings of `art.Shot`; the PNGs are the goldens
//!   `tests/art/golden/shot_*.png` byte for byte (whatever the number of threads, with the cache or without it).
//! - the content-hashed cache of baked containers (`asset_fs.Cache`): a second shot reads the file, a damaged file is baked again, a change of the
//!   source, of the options or of the library (its hash is the salt `siq art` passes) is a miss; `siq art cache` counts and clears.
//! - `siq art diff` and `siq art hash` on synthetic pictures made here: the counts, the box, the SSIM (computed again below), the heat map (its
//!   frame hash), the tolerance and the exit codes.
//! - `siq art bench` builds `bench/art/stages.sq` and runs it: one line for each stage.

mod common;

use std::path::{Path, PathBuf};

// ---- a PNG writer (stored zlib blocks) for the synthetic pictures of the diff tests

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    crc ^ 0xFFFF_FFFF
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

/// An RGBA PNG of `w` by `h` pixels (`rgba` has four bytes each).
fn png(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let mut raw = vec![];
    for y in 0..h {
        raw.push(0);
        raw.extend(&rgba[y * w * 4..(y + 1) * w * 4]);
    }
    assert!(raw.len() < 65535);
    let mut z = vec![0x78, 0x01, 1];
    z.extend((raw.len() as u16).to_le_bytes());
    z.extend((!(raw.len() as u16)).to_le_bytes());
    z.extend(&raw);
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut head = vec![];
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The picture a test starts from: a gradient with a diagonal.
fn base_pixels(w: usize, h: usize) -> Vec<u8> {
    let mut v = vec![];
    for y in 0..h {
        for x in 0..w {
            v.extend([(x * 16 % 256) as u8, (y * 15 % 256) as u8, ((x + y) * 7 % 256) as u8, 255]);
        }
    }
    v
}

/// The frame hash `siq art hash` prints: SHA-256 of `WxH:` and the RGBA bytes.
fn frame_hash(w: usize, h: usize, rgba: &[u8]) -> String {
    let mut data = format!("{w}x{h}:").into_bytes();
    data.extend(rgba);
    common::sha256::hex(&common::sha256::sha256(&data))
}

/// The structural similarity as `siq art diff` defines it (a transcription: 8 by 8 blocks of the premultiplied luminance).
fn ssim(a: &[u8], b: &[u8], w: usize, h: usize) -> f64 {
    let luma = |p: &[u8]| -> Vec<f64> {
        (0..w * h)
            .map(|i| {
                let al = p[i * 4 + 3] as f64 / 255.0;
                (0.299 * p[i * 4] as f64 + 0.587 * p[i * 4 + 1] as f64 + 0.114 * p[i * 4 + 2] as f64) * al
            })
            .collect()
    };
    let (la, lb) = (luma(a), luma(b));
    let (c1, c2) = (6.5025f64, 58.5225f64);
    let (mut total, mut blocks) = (0.0f64, 0usize);
    let mut y0 = 0;
    while y0 < h {
        let y1 = (y0 + 8).min(h);
        let mut x0 = 0;
        while x0 < w {
            let x1 = (x0 + 8).min(w);
            let n = ((y1 - y0) * (x1 - x0)) as f64;
            let (mut sa, mut sb) = (0.0f64, 0.0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    sa += la[y * w + x];
                    sb += lb[y * w + x];
                }
            }
            let (ma, mb) = (sa / n, sb / n);
            let (mut va, mut vb, mut cv) = (0.0f64, 0.0f64, 0.0f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (da, db) = (la[y * w + x] - ma, lb[y * w + x] - mb);
                    va += da * da;
                    vb += db * db;
                    cv += da * db;
                }
            }
            let (va, vb, cv) = (va / n, vb / n, cv / n);
            total += ((2.0 * ma * mb + c1) * (2.0 * cv + c2)) / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            blocks += 1;
            x0 += 8;
        }
        y0 += 8;
    }
    total / blocks as f64
}

/// The heat map as `siq art diff` draws it.
fn heat(a: &[u8], b: &[u8], w: usize, h: usize, tol: i64) -> Vec<u8> {
    let mut out = vec![];
    for i in 0..w * h {
        let d = (0..4).map(|c| (a[i * 4 + c] as i64 - b[i * 4 + c] as i64).abs()).max().unwrap();
        let al = b[i * 4 + 3] as f64 / 255.0;
        let gray = ((0.299 * b[i * 4] as f64 + 0.587 * b[i * 4 + 1] as f64 + 0.114 * b[i * 4 + 2] as f64) * al) as i64;
        let (r, g, bl) = if d == 0 {
            (gray / 4, gray / 4, gray / 4)
        } else if d <= tol {
            (30, 60, 150)
        } else {
            (255, (d * 2).min(255), if d > 128 { (d - 128) * 2 } else { 0 })
        };
        out.extend([r as u8, g as u8, bl as u8, 255]);
    }
    out
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

fn line<'a>(out: &'a str, start: &str) -> &'a str {
    out.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no line `{start}` in:\n{out}"))
}

#[test]
fn art_diff_counts_the_pixels_and_draws_the_heat_map() {
    let dir = common::scratch("art-diff");
    let (w, h) = (16usize, 16usize);
    let a = base_pixels(w, h);
    let mut b = a.clone();
    b[(3 * w + 2) * 4] = b[(3 * w + 2) * 4].wrapping_add(40);
    b[(11 * w + 10) * 4 + 1] = b[(11 * w + 10) * 4 + 1].wrapping_add(5);
    b[(15) * 4 + 3] = 155;
    let pa = write(&dir, "a.png", &png(w, h, &a));
    let pb = write(&dir, "b.png", &png(w, h, &b));
    let (sa, sb) = (pa.to_str().unwrap(), pb.to_str().unwrap());

    // the same picture: status 0, SSIM 1
    let same = common::siq_in(&dir, &["art", "diff", sa, sa]);
    assert_eq!(same.status, 0, "{}{}", same.stdout, same.stderr);
    assert!(same.stdout.contains("0 of 256 differ by more than 0 (0.00%); 0 differ at all"), "{}", same.stdout);
    assert!(same.stdout.contains("ssim: 1.000000") && same.stdout.trim_end().ends_with("result: same"), "{}", same.stdout);
    assert!(line(&same.stdout, "a: ").starts_with(&format!("a: {} 16x16 ", frame_hash(w, h, &a))), "{}", same.stdout);

    // three pixels differ (40 in red, 5 in green, 100 in alpha): the counts, the box, the SSIM and the heat map
    let heat_path = dir.join("heat.png");
    let o = common::siq_in(&dir, &["art", "diff", sa, sb, "--heat", heat_path.to_str().unwrap()]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("pixels: 3 of 256 differ by more than 0 (1.17%); 3 differ at all"), "{}", o.stdout);
    assert!(o.stdout.contains("largest step: 100 at 15,0; mean step: 0.5664"), "{}", o.stdout);
    assert!(o.stdout.contains("box: 2,0 to 15,11"), "{}", o.stdout);
    assert!(o.stdout.contains(&format!("ssim: {:.6}", ssim(&a, &b, w, h))), "{} (want {:.6})", o.stdout, ssim(&a, &b, w, h));
    assert!(o.stdout.trim_end().ends_with("result: different"), "{}", o.stdout);
    let hp = common::siq_in(&dir, &["art", "hash", heat_path.to_str().unwrap()]);
    assert!(hp.stdout.starts_with(&format!("{} 16x16 ", frame_hash(w, h, &heat(&a, &b, w, h, 0)))), "the heat map is not the one drawn here: {}", hp.stdout);

    // a tolerance of 5 leaves the green step out (it is blue on the map); the status is still 1 for the other two
    let heat5 = dir.join("heat5.png");
    let t = common::siq_in(&dir, &["art", "diff", sa, sb, "--tol", "5", "--heat", heat5.to_str().unwrap()]);
    assert_eq!(t.status, 1, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains("pixels: 2 of 256 differ by more than 5 (0.78%); 3 differ at all") && t.stdout.contains("box: 2,0 to 15,3"), "{}", t.stdout);
    let hp5 = common::siq_in(&dir, &["art", "hash", heat5.to_str().unwrap()]);
    assert!(hp5.stdout.starts_with(&format!("{} ", frame_hash(w, h, &heat(&a, &b, w, h, 5)))), "{}", hp5.stdout);

    // within the tolerance everywhere: status 0, "similar"; the SSIM can still refuse it
    let ok = common::siq_in(&dir, &["art", "diff", sa, sb, "--tol", "100"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    assert!(ok.stdout.trim_end().ends_with("result: similar (within the tolerance)"), "{}", ok.stdout);
    let s = ssim(&a, &b, w, h);
    let strict = common::siq_in(&dir, &["art", "diff", sa, sb, "--tol", "100", "--min-ssim", &format!("{:.6}", s + 0.0001)]);
    assert_eq!(strict.status, 1, "{}", strict.stdout);
    let lax = common::siq_in(&dir, &["art", "diff", sa, sb, "--tol", "100", "--min-ssim", &format!("{:.6}", s - 0.0001)]);
    assert_eq!(lax.status, 0, "{}", lax.stdout);

    // frame hashes in place of pictures
    let hash_a = frame_hash(w, h, &a);
    let hash_b = frame_hash(w, h, &b);
    let hh = common::siq_in(&dir, &["art", "diff", &hash_a, sa]);
    assert_eq!(hh.status, 0, "{}", hh.stdout);
    assert!(hh.stdout.contains("result: same (equal frame hashes)"), "{}", hh.stdout);
    let hd = common::siq_in(&dir, &["art", "diff", &hash_a, &hash_b]);
    assert_eq!(hd.status, 1, "{}", hd.stdout);
    assert!(hd.stdout.contains("result: different (the frame hashes differ"), "{}", hd.stdout);

    // sizes, unreadable files, bad options
    let small = write(&dir, "small.png", &png(16, 8, &base_pixels(16, 8)));
    let sz = common::siq_in(&dir, &["art", "diff", sa, small.to_str().unwrap()]);
    assert_eq!(sz.status, 1, "{}", sz.stdout);
    assert!(sz.stdout.contains("result: different (sizes 16x16 and 16x8)"), "{}", sz.stdout);
    let missing = common::siq_in(&dir, &["art", "diff", sa, "nowhere.png"]);
    assert_eq!(missing.status, 2);
    assert!(missing.stderr.contains("cannot read `nowhere.png`"), "{}", missing.stderr);
    let notpng = write(&dir, "bad.png", b"not a picture");
    let np = common::siq_in(&dir, &["art", "diff", sa, notpng.to_str().unwrap()]);
    assert_eq!(np.status, 2, "{}{}", np.stdout, np.stderr);
    let bad = common::siq_in(&dir, &["art", "diff", sa, sb, "--tol", "300"]);
    assert_eq!(bad.status, 2);
    assert!(bad.stderr.contains("`--tol` is a number from 0 to 255"), "{}", bad.stderr);
    let one = common::siq_in(&dir, &["art", "diff", sa]);
    assert_eq!(one.status, 2);
    let unknown = common::siq_in(&dir, &["art", "wobble"]);
    assert_eq!(unknown.status, 2);
    assert!(unknown.stderr.contains("`siq art` has the commands `shot`, `diff`, `hash`, `bench` and `cache`"), "{}", unknown.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The frame hash is of the pixels: a picture written by this file's stored-block encoder and the same pixels compressed by the library hash alike.
#[test]
fn art_hash_is_of_the_pixels_not_of_the_file() {
    let dir = common::scratch("art-hash");
    let a = base_pixels(16, 16);
    let p = write(&dir, "a.png", &png(16, 16, &a));
    let o = common::siq_in(&dir, &["art", "hash", p.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with(&format!("{} 16x16 ", frame_hash(16, 16, &a))), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- the cache of baked containers, on the interpreter

const CACHE_PROGRAM: &str = r#"use std.io
use std.fs
use std.asset
use std.asset_fs
use std.plane
fn made(tag: Int) -> asset.Writer {
    var p: plane.Plane[U8] = plane.Plane.new(8, 8, 4)
    p.seti(1, 1, 0, tag)
    var w = asset.Writer.new()
    let _id = w.add("p", p)
    w
}
fn show(label: Str, r: Res[(asset.Asset, Bool), asset.Err]) !io {
    match r {
        ok(got) => io.print("{label}: hit={got.1} red={got.0.plane_u8(0).unwrap().at(1, 1, 0)}")
        err(e) => io.print("{label}: error {e}")
    }
}
pub fn main() !io !fs {
    let dir = "cache_dir"
    let c = asset_fs.Cache.new(dir, "lib-1")
    let _gone = c.clear()
    show("first", c.fetch(["anvil", "0"], asset.Opts.new(), || made(10)))
    show("second", c.fetch(["anvil", "0"], asset.Opts.new(), || made(99)))
    show("other part", c.fetch(["anvil", "1"], asset.Opts.new(), || made(11)))
    show("other salt", asset_fs.Cache.new(dir, "lib-2").fetch(["anvil", "0"], asset.Opts.new(), || made(12)))
    show("parts are not joined", c.fetch(["anvil0"], asset.Opts.new(), || made(13)))
    let path = c.path(["anvil", "0"])
    let want = made(10).write(asset.Opts.new()).unwrap()
    io.print("file is the container: {fs.read_bytes(path).unwrap() == want}")
    io.print("entries: {c.entries().len()}")
    var bad = fs.read_bytes(path).unwrap().to_buf()
    let at = bad.len() / 2
    bad[at] = (bad[at].to[Int]() ^ 1).to[U8]()
    fs.write_bytes(path, bad.to_bytes()).unwrap()
    show("damaged", c.fetch(["anvil", "0"], asset.Opts.new(), || made(10)))
    show("mended", c.fetch(["anvil", "0"], asset.Opts.new(), || made(77)))
    show("off", asset_fs.Cache.new("", "lib-1").fetch(["anvil", "0"], asset.Opts.new(), || made(14)))
    io.print("entries: {c.entries().len()}, key length {c.key(["a"]).byte_len()}, keys differ {c.key(["a", "b"]) != c.key(["ab"])}")
    io.print("cleared {c.clear()}, left {c.entries().len()}")
}
"#;

#[test]
fn the_cache_reads_what_was_baked_and_bakes_again_when_it_must() {
    let dir = common::scratch("art-cache-api");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"cachetest\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\"]\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), CACHE_PROGRAM).unwrap();
    let o = common::siq_in(&dir, &["run"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let want = "first: hit=false red=10\n\
second: hit=true red=10\n\
other part: hit=false red=11\n\
other salt: hit=false red=12\n\
parts are not joined: hit=false red=13\n\
file is the container: true\n\
entries: 4\n\
damaged: hit=false red=10\n\
mended: hit=true red=10\n\
off: hit=false red=14\n\
entries: 4, key length 64, keys differ true\n\
cleared 4, left 0\n";
    assert_eq!(o.stdout, want);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `siq art shot`, `siq art cache` and `siq art bench`, natively

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn golden(name: &str) -> Vec<u8> {
    std::fs::read(common::root().join("compiler/tests/art/golden").join(name)).unwrap()
}

fn shot(dir: &Path, args: &[&str], threads: &str) -> common::Out {
    let mut a = vec!["art", "shot", "src/shot_scene.sq"];
    a.extend(args);
    common::siq_in_env(dir, &a, "SIQ_THREADS", std::ffi::OsStr::new(threads))
}

#[test]
fn the_shot_example_has_the_forge_of_the_tests() {
    let a = std::fs::read(common::root().join("compiler/tests/art/src/forge.sq")).unwrap();
    let b = std::fs::read(common::root().join("examples/art/shot_scene/src/forge.sq")).unwrap();
    let c = std::fs::read(common::root().join("examples/art/bake_sheet/src/forge.sq")).unwrap();
    assert!(a == b && b == c, "examples/art/shot_scene/src/forge.sq is not compiler/tests/art/src/forge.sq: copy it");
}

/// `siq art shot` renders one object headless: the pictures are the golden PNGs byte for byte, from the cache as from the bake, on one thread and on eight;
/// the second shot of an object (another direction) reads the container; every change that matters is a miss.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn art_shot_renders_the_golden_pictures_and_caches_the_bake() {
    let dir = common::scratch("art-shot");
    copy(&common::root().join("examples/art/shot_scene"), &dir);
    let cache = dir.join("target/art-cache");
    let count = |d: &Path| std::fs::read_dir(d).map(|r| r.filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "sqa")).count()).unwrap_or(0);

    let a = shot(&dir, &["--object", "anvil", "--dir", "2", "--level", "0", "--look", "pixel", "--zoom", "2", "--out", "anvil_d2.png"], "1");
    assert_eq!(a.status, 0, "{}{}", a.stdout, a.stderr);
    assert!(a.stdout.starts_with("shot anvil dir 2 level 0 pixel ") && a.stdout.contains("(baked) -> anvil_d2.png"), "{}", a.stdout);
    assert!(std::fs::read(dir.join("anvil_d2.png")).unwrap() == golden("shot_anvil_pixel_d2.png"), "anvil_d2.png is not the golden PNG");
    assert_eq!(count(&cache), 1);
    assert!(!dir.join("target/siq-art-shot.exe").exists() && !dir.join("target/siq-art-shot").exists(), "the executable is left behind");

    // another direction of the same object: the container is read (and the 8 directions are in it)
    let b = shot(&dir, &["--object", "anvil", "--dir", "5", "--level", "0", "--zoom", "2", "--out", "anvil_d5.png"], "8");
    assert!(b.stdout.contains("(cache hit)"), "{}{}", b.stdout, b.stderr);
    assert_eq!(count(&cache), 1);
    // the same direction again from the cache, on eight threads, and with no cache at all on four: the same bytes
    let c = shot(&dir, &["--object", "anvil", "--dir", "2", "--zoom", "2", "--out", "anvil_c.png"], "8");
    assert!(c.stdout.contains("(cache hit)"), "{}", c.stdout);
    let d = shot(&dir, &["--object", "anvil", "--dir", "2", "--zoom", "2", "--no-cache", "--out", "anvil_n.png"], "4");
    assert!(d.stdout.contains("(baked)"), "{}", d.stdout);
    for f in ["anvil_c.png", "anvil_n.png"] {
        assert!(std::fs::read(dir.join(f)).unwrap() == golden("shot_anvil_pixel_d2.png"), "{f} is not the golden PNG");
    }
    assert_eq!(count(&cache), 1);
    let diff = common::siq_in(&dir, &["art", "diff", "anvil_d2.png", "anvil_d5.png"]);
    assert_eq!(diff.status, 1, "two directions of an object differ: {}", diff.stdout);

    // the gouache look of another object, a size of its own
    let e = shot(&dir, &["--object", "hearth", "--dir", "1", "--level", "0", "--look", "gouache", "--size", "40x36", "--zoom", "3", "--out", "hearth.png"], "1");
    assert_eq!(e.status, 0, "{}{}", e.stdout, e.stderr);
    assert!(e.stdout.contains("gouache 40x36 (baked)"), "{}", e.stdout);
    assert!(std::fs::read(dir.join("hearth.png")).unwrap() == golden("shot_hearth_gouache_d1.png"), "hearth.png is not the golden PNG");
    assert_eq!(count(&cache), 2);

    // `siq art cache`
    let stats = common::siq_in(&dir, &["art", "cache"]);
    assert!(stats.stdout.starts_with("2 containers, ") && stats.stdout.contains("target/art-cache"), "{}", stats.stdout);

    // a damaged container is baked again and replaced
    let mut files: Vec<PathBuf> = std::fs::read_dir(&cache).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let victim = &files[0];
    let mut bytes = std::fs::read(victim).unwrap();
    let n = bytes.len() / 2;
    bytes[n] ^= 0x10;
    std::fs::write(victim, &bytes).unwrap();
    let before = bytes;
    let f1 = shot(&dir, &["--object", "anvil", "--dir", "2", "--zoom", "2", "--out", "anvil_f1.png"], "8");
    let f2 = shot(&dir, &["--object", "hearth", "--dir", "1", "--look", "gouache", "--size", "40x36", "--zoom", "3", "--out", "hearth_f.png"], "8");
    let baked = [f1.stdout.contains("(baked)"), f2.stdout.contains("(baked)")];
    assert!(baked.iter().filter(|b| **b).count() == 1, "exactly the object of the damaged file is baked again: {}{}", f1.stdout, f2.stdout);
    assert!(std::fs::read(victim).unwrap() != before, "the damaged file was not replaced");
    assert!(std::fs::read(dir.join("anvil_f1.png")).unwrap() == golden("shot_anvil_pixel_d2.png"));
    assert!(std::fs::read(dir.join("hearth_f.png")).unwrap() == golden("shot_hearth_gouache_d1.png"));
    assert_eq!(count(&cache), 2);

    // what changes the key: another level, another salt, the source of the object, the library
    let lv = shot(&dir, &["--object", "anvil", "--level", "1", "--out", "l1.png"], "8");
    assert!(lv.stdout.contains("(baked)"), "{}", lv.stdout);
    assert_eq!(count(&cache), 3);
    let again = shot(&dir, &["--object", "anvil", "--level", "1", "--out", "l1.png"], "8");
    assert!(again.stdout.contains("(cache hit)"), "{}", again.stdout);
    let salt = shot(&dir, &["--object", "anvil", "--salt", "another library", "--out", "s.png"], "8");
    assert!(salt.stdout.contains("(baked)"), "{}", salt.stdout);
    assert_eq!(count(&cache), 4);
    let forge = dir.join("src/forge.sq");
    let mut src = std::fs::read(&forge).unwrap();
    src.extend(b"// a change of the source\n");
    std::fs::write(&forge, &src).unwrap();
    let edited = shot(&dir, &["--object", "anvil", "--out", "e.png"], "8");
    assert!(edited.stdout.contains("(baked)"), "a change of the source is a miss: {}", edited.stdout);
    assert_eq!(count(&cache), 5);
    // the program's own source counts too (its materials, camera and levels are not in the parts of the key)
    let prog = dir.join("src/shot_scene.sq");
    let mut psrc = std::fs::read(&prog).unwrap();
    psrc.extend(b"// a change of the program
");
    std::fs::write(&prog, &psrc).unwrap();
    let edited_prog = shot(&dir, &["--object", "anvil", "--out", "p.png"], "8");
    assert!(edited_prog.stdout.contains("(baked)"), "a change of the program is a miss: {}", edited_prog.stdout);
    assert_eq!(count(&cache), 6);
    let same_prog = shot(&dir, &["--object", "anvil", "--out", "p.png"], "8");
    assert!(same_prog.stdout.contains("(cache hit)"), "{}", same_prog.stdout);
    let std_dir = dir.join("std");
    copy(&common::root().join("compiler/std"), &std_dir);
    let art_sq = std_dir.join("art.sq");
    let mut lib = std::fs::read(&art_sq).unwrap();
    lib.extend(b"\n// a change of the library\n");
    std::fs::write(&art_sq, &lib).unwrap();
    let newlib = shot(&dir, &["--object", "anvil", "--std", std_dir.to_str().unwrap(), "--out", "w.png"], "8");
    assert_eq!(newlib.status, 0, "{}{}", newlib.stdout, newlib.stderr);
    assert!(newlib.stdout.contains("(baked)"), "a change of the library is a miss: {}", newlib.stdout);
    assert_eq!(count(&cache), 7);
    assert!(std::fs::read(dir.join("w.png")).unwrap() == std::fs::read(dir.join("e.png")).unwrap(), "the same bake with another library hash is another file but the same picture");

    let clear = common::siq_in(&dir, &["art", "cache", "clear"]);
    assert!(clear.stdout.starts_with("removed 7 of 7 containers"), "{}", clear.stdout);
    assert_eq!(count(&cache), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn art_shot_refuses_what_it_cannot_render() {
    let dir = common::scratch("art-shot-bad");
    copy(&common::root().join("examples/art/shot_scene"), &dir);
    let look = shot(&dir, &["--look", "neon"], "1");
    assert_eq!(look.status, 2, "{}{}", look.stdout, look.stderr);
    assert!(look.stderr.contains("`--look` is pixel, gouache or flat, not `neon`"), "{}", look.stderr);
    let size = shot(&dir, &["--size", "40"], "1");
    assert_eq!(size.status, 2);
    assert!(size.stderr.contains("`--size` is WIDTHxHEIGHT in art pixels, not `40`"), "{}", size.stderr);
    let object = shot(&dir, &["--object", "dragon"], "1");
    assert_eq!(object.status, 2);
    assert!(object.stderr.contains("no object `dragon`; the objects are yurt anvil"), "{}", object.stderr);
    let dir7 = shot(&dir, &["--dir", "9"], "1");
    assert_eq!(dir7.status, 2);
    assert!(dir7.stderr.contains("`--dir` is a number (0 to 7), not `9`"), "{}", dir7.stderr);
    let unknown = common::siq_in(&dir, &["art", "shot", "src/shot_scene.sq", "--frobnicate"]);
    assert_eq!(unknown.status, 2);
    assert!(unknown.stderr.contains("unknown option `--frobnicate`"), "{}", unknown.stderr);
    assert!(!dir.join("target/art-cache").exists(), "nothing is baked for a bad command");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq art bench` builds the stage program natively and runs it: a line for each stage, in the report of `siq bench`.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn art_bench_times_the_stages() {
    let dir = common::scratch("art-bench");
    std::fs::create_dir_all(dir.join("bench/art")).unwrap();
    std::fs::copy(common::root().join("bench/art/stages.sq"), dir.join("bench/art/stages.sq")).unwrap();
    let list = common::siq_in(&dir, &["art", "bench", "bench/art/stages.sq", "--list"]);
    assert_eq!(list.status, 0, "{}{}", list.stdout, list.stderr);
    let names: Vec<&str> = list.stdout.lines().collect();
    assert_eq!(names.len(), 10, "{names:?}");
    for stage in ["field", "surfels", "light bake (1 thread)", "raster", "look: pixel", "look: gouache", "sprite", "light pass"] {
        assert!(names.iter().any(|n| n.starts_with(stage)), "no stage `{stage}`: {names:?}");
    }
    let o = common::siq_in(&dir, &["art", "bench", "bench/art/stages.sq", "--filter", "field", "--filter", "sprite", "--millis", "20"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("field: 4096 distances: ") && lines[0].contains(" ns/op (min "), "{}", lines[0]);
    assert!(lines[1].starts_with("sprite: 100 sprites at 320x180: ") && lines[1].contains(" allocs/op"), "{}", lines[1]);
    assert!(!dir.join("target/siq-art-bench.exe").exists() && !dir.join("target/siq-art-bench").exists(), "the executable is left behind");
    let _ = std::fs::remove_dir_all(&dir);
}
