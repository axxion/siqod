//! Round 11, the codec and media modules (S3): a size computed from a dimension, a count, a rate or a header is refused before anything is multiplied or
//! allocated. A builder given absurd numbers (`png.Image.new`, `plane.Plane.new`, `sprite.Frame.new`, `sdf.Sdf.sample`, `light.to_image`, the frame of
//! `lightgpu`, `texc` on an image that does not have its bytes, `audio` blocks and rates, `glyph.range`) traps with a message that says what was too large
//! and the limit (`math.MAX_SAMPLES` and the per-module constants), not `integer overflow` or `out of memory`; a decoder of a file (`png.decode`,
//! `jpeg.decode`, `zstd.decompress`, `audio.Sound.from_wav`, `ogg.open`) answers `err` for a header that claims a size no file of that length has.
//! The package `tests/std_sweep3` is one program that runs one call (`SITE N`); each case is run as a process with a time limit, so a call that
//! allocates instead of refusing, or loops, ends as a failure (or a timeout) and not as a hung or killed test machine.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

enum Want {
    /// The program printed this line and ended normally.
    Out(&'static str),
    /// The program ended with a trap (status 101) whose message starts with this.
    Trap(&'static str),
}
use Want::{Out, Trap};

const MAX: &str = "9223372036854775807";

/// (site, N, what must happen). The sizes are the ones of the report: 2^31, `Int.max_value()`, and sizes that are fine.
fn cases() -> Vec<(&'static str, &'static str, Want)> {
    vec![
        ("png_new", "2147483648", Trap("png.Image.new: 2147483648 x 1 x 4 is too large (at most 1073741824 samples)")),
        ("png_new", MAX, Trap("png.Image.new: 9223372036854775807 x 1 x 4 is too large")),
        ("png_new_tall", MAX, Trap("png.Image.new: 1 x 9223372036854775807 x 4 is too large")),
        ("png_new", "1000", Out("ok 4000")),
        ("plane_new", "2147483648", Trap("plane.Plane.new: 2147483648 x 1 x 1 is too large")),
        ("plane_new_channels", MAX, Out("ok 0")),
        ("plane_new_empty_wide", MAX, Trap("plane.Plane.new: 9223372036854775807 x 1 x 4 is too large")),
        ("png_new_empty", MAX, Out("ok 0")),
        ("plane_filled", "2147483648", Trap("plane.Plane.new: 2147483648 x 2147483648 x 2147483648 is too large")),
        ("plane_bands", "2147483648", Trap("plane.bands: 2147483648 rows in bands of 1 are more than 16777216 bands")),
        ("plane_bands", "100", Out("ok 100")),
        ("texc_decode_bc1", "2147483648", Trap("texc.decode: 2147483648 x 1 x 4 is too large")),
        ("texc_decode_bc1", MAX, Trap("texc.decode: 9223372036854775807 x 1 x 4 is too large")),
        ("texc_decode_bc5", "2147483648", Trap("texc.decode: 1 x 2147483648 x 2 is too large")),
        ("texc_decode_bc7", "2147483648", Trap("texc.decode: 2147483648 x 2147483648 x 4 is too large")),
        ("texc_block_at", MAX, Out("ok 160")),
        ("texc_bc1", "2147483648", Trap("texc.bc1: 2147483648 x 1 x 4 is too large")),
        ("texc_bc5", "2147483648", Trap("texc.bc5: 1 x 2147483648 x 2 is too large")),
        ("texc_bc7", "2147483648", Trap("texc.bc7: 2147483648 x 2147483648 x 4 is too large")),
        ("texc_bc7_short", "0", Trap("texc.bc7: 2 x 2 texels of 4 bytes need 16 bytes, and there are 3")),
        ("texc_mips_levels", "2147483648", Trap("texc.mips: 2147483648 levels of an image 1 by 1, which has at most 1")),
        ("texc_mips_size", "2147483648", Trap("texc.mips: 2147483648 x 2147483648 x 2147483648 is too large")),
        ("texc_mips_bc1", "2147483648", Trap("texc.mips: 2147483648 x 1 x 4 is too large")),
        ("texc_mips_bc5", "2147483648", Trap("texc.mips: 2147483648 levels of an image 1 by 1")),
        ("texc_mips_bc7", "2147483648", Trap("texc.mips: 1 x 2147483648 x 4 is too large")),
        ("audio_wav_bytes", MAX, Trap("audio.wav_bytes: a rate of 9223372036854775807 with 1 channels (the rate is 1 to 768000, the channels 1 or 2)")),
        ("audio_wav_channels", "3", Trap("audio.wav_bytes: a rate of 44100 with 3 channels")),
        ("audio_mix", "2147483648", Trap("audio: a block of 2147483648 frames is more than the 67108864 a mix holds")),
        ("audio_mix", "100", Out("ok 200")),
        ("audio_mixer", MAX, Trap("audio: a block of 9223372036854775807 frames is more than the 67108864 a mix holds")),
        ("audio_synth", "2147483648", Trap("audio.Synth.render: 1.0 seconds at 2147483648 samples a second are more than the 67108864 samples of a sound")),
        ("compress_inflate_max", MAX, Out("ok 1")),
        ("compress_unzlib_buf", MAX, Out("ok 3")),
        ("light_to_image", "2147483648", Trap("light.to_image: 2147483648 x 1 x 4 is too large")),
        ("light_to_plane", MAX, Trap("light.to_plane: 9223372036854775807 x 1 x 4 is too large")),
        ("lightgpu_buffer_size", MAX, Trap("lightgpu.buffer_size: a frame of 9223372036854775807 by 1 is outside 0 to 65536 on a side")),
        ("lightgpu_noise_width", MAX, Trap("lightgpu.noise_width: a frame of 9223372036854775807 by 0 is outside 0 to 65536 on a side")),
        ("lightgpu_params", MAX, Trap("lightgpu.params_buf: a frame of 9223372036854775807 by 1 is outside 0 to 65536 on a side")),
        ("lightgpu_params_buf", "2147483648", Trap("lightgpu.params_buf: a frame of 1 by 2147483648 is outside 0 to 65536 on a side")),
        ("lightgpu_rain_table", "2147483648", Trap("lightgpu.rain_table: a frame of 2147483648 by 1 is outside 0 to 65536 on a side")),
        ("sdf_sample", "2147483648", Trap("sdf.Sdf.sample: 2147483648 x 1 x 1 is too large (at most 268435456 samples)")),
        ("sdf_sample_depth", MAX, Trap("sdf.Sdf.sample: 1 x 1 x 9223372036854775807 is too large (at most 268435456 samples)")),
        ("sdf_sample_serial", "2147483648", Trap("sdf.Sdf.sample_serial: 2147483648 x 2147483648 x 1 is too large")),
        ("sprite_frame", "2147483648", Trap("sprite.Frame.new: 2147483648 x 1 x 12 is too large")),
        ("sprite_frame", MAX, Trap("sprite.Frame.new: 9223372036854775807 x 1 x 12 is too large")),
        ("surf_seed", MAX, Out("ok true")),
        ("surf_seed_serial", MAX, Out("ok true")),
        ("surf_tiny_cell", "0", Trap("sdf: a spacing of 1e-9 over")),
        ("surf_nan_cell", "0", Trap("sdf: a spacing of NaN over NaN to NaN is more than 268435456 samples on a side")),
        ("glyph_range", "2147483648", Trap("glyph.range: 1 to 2147483648 is outside the code points 0 to 1114111")),
        ("glyph_range", "100", Out("ok 100")),
        ("gpusort_tiles", MAX, Trap("gpusort: 9223372036854775807 keys are more than the 1099511627776 a sort holds")),
        ("gpusort_tiles", "1000", Out("ok 4 4 4096")),
        ("ot_merge", "-9223372036854775808", Out("ok [3, 4]")),
        ("ot_merge", "2", Out("ok [3, 4]")),
        ("gpu_level_bytes", "4294967296", Trap("gpu.level_bytes: 4294967296 x 4294967296 x 1 is too large (at most 1099511627776 samples)")),
        ("gpu_level_bytes", "100", Out("ok 10000")),
        ("gpu_level_bytes_bc", MAX, Trap("gpu.level_bytes: 9223372036854775807 x 1 x 16 is too large")),
        ("gpu_level_size", "-1", Trap("gpu.level_size: the level -1 is negative")),
        ("gpu_level_size", "64", Out("ok 1")),
        ("gpu_level_size", "1", Out("ok 2")),
        ("gpu_workgroup", "2147483648", Trap("gpu.workgroup: 2147483648 cells is outside 0 to 65536")),
        ("gpu_workgroup", "256", Out("ok")),
        ("asset_frames_in", MAX, Out("ok 0 1")),
        ("asset_frames_in", "7", Out("ok 1 1")),
        // The files: a valid small header that claims a size no file of that length has.
        ("png_header", "2147483648", Out("err Bad(\"an image of 2147483648 by 2147483648 pixels\")")),
        ("png_header_wide", "2147483647", Out("err Bad(\"an image of 2147483647 by 1 pixels is too large\")")),
        ("jpeg_header", "65535", Out("err Bad(\"an image of 65535 by 65535 pixels is too large\")")),
        ("zstd_fcs", "1152921504606846976", Out("err TooLarge(1048576)")),
        ("zstd_window", "255", Out("ok 0")),
        ("wav_size", "4294967295", Out("ok 4")),
        ("wav_rate", "4294967295", Out("err Bad(\"sample rate 4294967295\")")),
        ("ogg_books", "256", Out("err Unsupported(\"the codebooks of the file are more than 33554432 entries and values together\")")),
    ]
}

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/std_sweep3"), &dir);
    dir
}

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

fn check(who: &str, site: &str, n: &str, want: &Want, o: &common::Out) {
    assert_ne!(o.status, common::TIMED_OUT, "{who}: {site} {n} did not end (it must be refused or answered at once)");
    match want {
        Out(line) => assert_eq!((o.status, o.stdout.trim()), (0, *line), "{who}: {site} {n}: {}", o.stderr),
        Trap(msg) => {
            assert_eq!(o.status, 101, "{who}: {site} {n} must trap: {}{}", o.stdout, o.stderr);
            let got = common::trap_message(&o.stderr);
            assert!(got.starts_with(msg), "{who}: {site} {n}: the message is `{got}`, it must start with `{msg}`");
        }
    }
}

#[test]
fn every_size_is_refused_with_a_message_natively() {
    let dir = package("std-sweep3-native");
    let exe = dir.join(if cfg!(windows) { "probe.exe" } else { "probe" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    for (site, n, want) in cases() {
        let mut cmd = Command::new(&exe);
        cmd.args([site, n]);
        let o = common::run_limited(cmd, 120);
        check("native", site, n, &want, &o);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_interpreter_says_the_same() {
    let dir = package("std-sweep3-interp");
    // The cases of every module, a few of each (the interpreter compiles the program for each run).
    let mut seen: Vec<&str> = vec![];
    for (site, n, want) in cases() {
        let module = site.split('_').next().unwrap();
        if seen.iter().filter(|m| **m == module).count() >= 2 {
            continue;
        }
        seen.push(module);
        let mut cmd = Command::new(common::siq());
        cmd.current_dir(&dir).args(["run", "src/main.sq", "--", site, n]);
        let o = common::run_limited(cmd, 300);
        check("interpreter", site, n, &want, &o);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The diagnostics of the program itself: every site the table names is in it (a typo would otherwise answer `no site`).
#[test]
fn the_table_names_only_sites_the_program_has() {
    let src = std::fs::read_to_string(common::root().join("compiler/tests/std_sweep3/src/main.sq")).unwrap();
    for (site, _, _) in cases() {
        assert!(src.contains(&format!("site == \"{site}\"")), "no site {site}");
    }
}

/// The library is linked by what a program names (`stdlink.sq` keeps a module's functions by the names it writes and the edges between modules), so a module that
/// calls another one has to have it in its row. A program that names one module and nothing else must still link: each module that now calls `math.area_len`, `sdf.count`
/// or `texc`'s own level count is checked alone (the cases above name `gpu` and `png` too and would not see a missing edge).
#[test]
fn each_changed_module_links_when_it_is_the_only_one_a_program_names() {
    let alone: [(&str, &str); 16] = [
        ("texc", "let _a = texc.decode_bc1(Bytes.of([]), 1, 1)\n    let _b = texc.mips(Bytes.of([1]), 1, 1, 1, 1)"),
        ("gpu", "let _a = gpu.level_bytes(gpu.Format.R8, 1, 1)\n    let _b = gpu.level_size(4, 1)"),
        ("sdf", "let _a = sdf.Sdf.Sphere(1.0).sample_serial(vec.Vec3 { x: 0.0, y: 0.0, z: 0.0 }, 1.0, 1, 1, 1)"),
        ("surf", "let _a = surf.surfels_serial(sdf.Sdf.Sphere(1.0), 0.5, 1)"),
        ("png", "let _a = png.Image.new(1, 1)"),
        ("plane", "let _a: plane.Plane[U8] = plane.Plane.new(1, 1, 1)\n    let _b = plane.bands(10, 3)"),
        ("sprite", "let _a = sprite.Frame.new(1, 1)"),
        ("light", "let _a = light.to_image(Buf.new(1), 1, 1)"),
        ("lightgpu", "let _a = lightgpu.noise_width(1)"),
        ("audio", "let _a = audio.wav_bytes(44100, 1, Buf.new(1))"),
        ("ogg", "let _a = ogg.decode_pcm(Bytes.of([]))"),
        ("glyph", "let _a = glyph.range(1, 2)"),
        ("gpusort", "let _a = gpusort.tiles(1)"),
        ("compress", "let _a = compress.inflate_max(Bytes.of([]), 1)"),
        ("asset", "let _a = asset.Index { head: asset.Head { major: 1, minor: 1, flags: 1, header_len: 1, index_len: 1, index_crc: 1, total_len: 1, hash: Bytes.of([]) }, entries: [], frames: [], meta: Map.new() }.frames_in(1, 1)"),
        ("ot", "var g = ot.gbuf()\n    g.merge(0, 1)"),
    ];
    for (module, body) in alone {
        let extra = if module == "sdf" || module == "surf" { "use std.vec\n" } else { "" };
        let src = format!("use std.{module}\n{extra}pub fn main() !async {{\n    {body}\n}}\n");
        let (ok, diagnostics) = common::check(&src);
        assert!(ok, "a program that names only std.{module} does not compile:\n{diagnostics}\n{src}");
    }
}
