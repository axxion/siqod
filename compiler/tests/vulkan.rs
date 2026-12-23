//! `std.vulkan` (5.9g3, G3 of `docs/gpu-design.md`): the first Vulkan device. The package `tests/vulkan` is built and run natively. A machine without a Vulkan loader or
//! device (Linux without Mesa's drivers, a Mac) prints `skip: REASON` and the test passes with a note: these tests never fail for want of Vulkan. Where a device exists the
//! program checks what the specification guarantees of every device, submits an empty command buffer to its queue, and draws the scenes of `tests/vulkan/src/compare.sq` on `gpu.soft`
//! and on the device with the SPIR-V that `siq shader` writes for the same functions, comparing the images against a tolerance stated for each scene.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/vulkan"), &dir);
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

/// The device opens, answers with plausible limits and runs an empty submission, or the machine says why it has none.
#[test]
fn a_vulkan_device_opens_and_its_queue_works_or_the_machine_has_none() {
    let dir = package("vulkan-open");
    let exe = dir.join(if cfg!(windows) { "vk.exe" } else { "vk" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    // The shaders of the package as SPIR-V modules, the same ones the corpus goldens are made of.
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    // Where Khronos' validation layer is installed as a package (Linux: `vulkan-validationlayers`) it is switched on, and no message of it may appear. (With the Vulkan SDK on Windows
    // the person sets `VK_INSTANCE_LAYERS` themselves, which is respected, and the same assertion holds.)
    let layer = ["/usr/share/vulkan/explicit_layer.d", "/etc/vulkan/explicit_layer.d"].iter().any(|d| Path::new(d).join("VkLayer_khronos_validation.json").exists());
    let env: Vec<(&str, &std::ffi::OsStr)> = if layer && std::env::var_os("VK_INSTANCE_LAYERS").is_none() { vec![("VK_INSTANCE_LAYERS", "VK_LAYER_KHRONOS_validation".as_ref())] } else { vec![] };
    // The modules of this package (the scenes' shaders, the cube, the crowd and the forge-like scene) are also given to Khronos' `spirv-val` where it is installed.
    common::spirv_val_dir(&spv);
    let ran = common::run_exe_env(&exe, &[&spv.to_string_lossy()], &env);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    if let Some(why) = out.strip_prefix("skip: ") {
        eprintln!("skipped: no usable Vulkan here ({})", why.trim());
    } else {
        assert!(out.starts_with("device: "), "{out}");
        assert!(!out.contains("VUID-") && !out.contains("Validation Error") && !out.contains("Validation Warning"), "the validation layer says: {out}");
        assert!(out.contains("queue ok\n") && out.ends_with("compare ok\nclosed\n"), "{out}");
        // 5.9g2d2: the pipeline flag `frag_depth` against the fragment module (`GPU044`), checked before any device is opened (a module that writes the depth under `false`, one that does not under `true`).
        assert!(out.lines().any(|l| l == "depth flag ok"), "depth flag missing: {out}");
        // 5.9g2d2: a 32-bit float texture is not filterable: its bind group gets a nearest twin of a filtering sampler (`float group ok`: the twin made, none for a nearest sampler, `VK055` for a group that mixes
        // a float texture with a texture of another kind and a linear sampler), and the scene `float_nearest` draws the same blocks as `gpu.soft` through linear samplers.
        assert!(out.lines().any(|l| l == "float group ok"), "float group missing: {out}");
        // C49: anisotropic filtering (`create_sampler_aniso`, scene `mip_aniso`): stripes one texel high on a flat quad whose footprint is 2 texels by 1; the anisotropic half differs from the isotropic one on `gpu.soft`, and where it does on the
        // card the card's picture is nearer `gpu.soft`'s anisotropic one (the specification's rule) than its isotropic one (on the GTX 1050 Ti it equals it to the bit; lavapipe's llvmpipe filters isotropically); the refusals `VK096`.
        assert!(out.lines().any(|l| l.starts_with("aniso 8 on a flat quad ")), "aniso line missing: {out}");
        assert!(out.lines().any(|l| l == "aniso ok"), "aniso missing: {out}");
        // C45: GPU timings by label (`timing.sq`): off records no timestamp command (0 commands, empty lists), the hook of a queue without timestamps gives empty lists and records nothing, and on the labels
        // round-trip (A A B A C gives A, B, C; eight timestamp commands for four spans) for `render` and `compute`.
        assert!(out.lines().any(|l| l == "timing off: 3 passes recorded 0 timestamp commands, timings 0"), "timing off missing: {out}");
        assert!(out.lines().any(|l| l == "timing hook: no timestamps: 0 timings, 0 commands, works false"), "timing hook missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("timing: this queue has no timestamps") || (l.starts_with("timing labels A A B A C: [A,B,C]") && l.ends_with("8 timestamp commands"))), "timing labels missing: {out}");
        assert!(out.lines().any(|l| l == "timing ok"), "timing missing: {out}");
        // C44: background transfers (`background.sq`): `upload_async` and `write_image_async` in chunks, exact bytes, `done` and `take`, the ownership of the data handed from the transfer queue family to the graphics family where the
        // device has one (that line is printed only there), the graphics queue as the fallback (the only path where the device has one family; `simulate_no_transfer_queue` forces it), many small transfers, an image destroyed or a device
        // closed before `take`, a texture written in the background drawn as one written with `write_image`.
        assert!(out.lines().any(|l| l.starts_with("background: transfer family ")), "background line missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("background graphics queue: ok")), "background graphics queue missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("background: transfer family -1") || l.starts_with("background transfer queue: ok")), "background transfer queue missing: {out}");
        assert!(out.lines().any(|l| l == "background ok"), "background missing: {out}");
        // C43: the compressed formats: BC7 decodes bit for bit as `texc.decode_bc7` does on every mode (and the reserved one), BC1 and BC5 within a few units, an atlas encoded here is sampled
        // by a shader and read back as the blocks written, a mip chain of blocks is written and read level by level, an image never written reads as zero blocks, a Bc7 target is refused (VK085).
        assert!(out.lines().any(|l| l == "bc ok"), "bc missing: {out}");
        if !out.contains("bc: this device lacks some compressed formats") {
            assert!(out.lines().any(|l| l == "bc7 on the card: 1152 random blocks of every mode and partition, 0 bytes differ from texc.decode_bc7, crc32 1941128240 against 1941128240"), "bc7 decode missing: {out}");
            assert!(out.lines().any(|l| l.starts_with("bc1 on the card: 1152 random blocks, largest difference from texc.decode_bc1 ")), "bc1 decode missing: {out}");
            assert!(out.lines().any(|l| l.starts_with("bc5 on the card: 1152 random blocks, largest difference from texc.decode_bc5 ") && l.ends_with("z=0 and w=1: true")), "bc5 decode missing: {out}");
            assert!(out.lines().any(|l| l.starts_with("bc atlas 256x128: ") && l.ends_with("read_image gives the blocks back: true")), "bc atlas missing: {out}");
            assert!(out.lines().any(|l| l == "bc mip chain 64x32, 4 levels, 2720 bytes: levels read back equal: true"), "bc mips missing: {out}");
            assert!(out.lines().any(|l| l == "bc mip chain of the wrong size: VK053") && out.lines().any(|l| l == "bc target refused: VK085"), "bc refusals missing: {out}");
            // C46: the background upload cuts a block format by block rows, so a Bc7 image written that way reads back as the blocks.
            assert!(out.lines().any(|l| l.starts_with("bc async upload of ") && l.ends_with("reads back equal: true")), "bc async upload missing: {out}");
            assert!(out.lines().any(|l| l == "bc image never written reads as 64 zero bytes: true"), "bc zero missing: {out}");
        }
        // C46: texture arrays (`layers.sq`): 16 layers of Rgba8 (and of Bc7 where the card has it) in one draw picked by a per-vertex layer, equal to the CPU's picture and to `gpu.soft`'s (0 bytes differ), the layer a float
        // picks (rounded, clamped), one layer read and written alone, an array never written reads as zeros, mip levels by layer, the writes in the background (a block format cut by block rows, layers in one transfer) on the
        // transfer queue and on the graphics queue, and the refusals.
        for (name, fmt) in [("identity", "Rgba8"), ("reversed", "Rgba8"), ("fractional", "Rgba8")] {
            let want = format!("layers {fmt} 16 layers, {name}: 0 of 16384 bytes differ from the reference on the card, 0 on gpu.soft");
            assert!(out.lines().any(|l| l == want), "{want} missing: {out}");
        }
        if !out.contains("layers: this device cannot sample Bc7") {
            for name in ["identity", "fractional"] {
                let want = format!("layers Bc7 16 layers, {name}: 0 of 16384 bytes differ from the reference on the card, 0 on gpu.soft");
                assert!(out.lines().any(|l| l == want), "{want} missing: {out}");
            }
            assert!(out.lines().any(|l| l == "layers Bc7 blocks read back by layer equal: true"), "layers Bc7 read back missing: {out}");
            assert!(out.lines().filter(|l| l.starts_with("layers async ") && l.contains("a Bc7 98x58 image of 7 levels") && l.ends_with("reads back equal: true")).count() == 2, "layers async Bc7 missing: {out}");
        }
        assert!(out.lines().any(|l| l == "layers one-layer array: 0 of 16384 bytes differ"), "one-layer array missing: {out}");
        assert!(out.lines().any(|l| l == "layers read back: a new array reads as zeros true, layer 4 as written true, the other layers still zero true, two layers kept true"), "layers read back missing: {out}");
        assert!(out.lines().any(|l| l == "layers mips 16 layers x 3 levels: levels read back equal gpu.soft's true, level 1 drawn 0 bytes differ from gpu.soft, size in the shader 0"), "layers mips missing: {out}");
        assert!(out.lines().filter(|l| l.starts_with("layers async ") && l.contains("Rgba8 array of 16 layers x 2 levels in one transfer: levels read back equal true, drawn 0 bytes differ from the reference, one layer rewritten alone true")).count() == 2, "layers async arrays missing: {out}");
        assert!(out.lines().any(|l| l == "layers refusals: VK088 VK088 VK087 VK087 VK087 VK087 VK087 VK088 VK088 VK088 VK053 VK087 VK087 VK088 VK088 VK087 VK087 VK087"), "layers refusals missing: {out}");
        assert!(out.lines().any(|l| l == "layers ok"), "layers missing: {out}");
        // C53: a range of a buffer written (`write_range`, in pieces, `write_range_async`) and copied (`copy_buffer`) on the card (`ranges.sq`): the middle megabyte of a 64 MiB storage buffer, drawn (64 probes, 8 before the
        // range, 48 inside, 8 after) and read back whole, equal to `gpu.soft`'s picture and to the CPU's, the rest of the buffer unchanged, the refusals, the background write.
        assert!(out.lines().any(|l| l.starts_with("ranges: the middle 1 MiB of a 64 MiB buffer written whole, ") && l.contains("(0 bytes differ between the soft ways)") && l.ends_with("64 of 64 megabytes of the buffer as they must be on both")), "ranges missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("ranges: 1 MiB into a 64 MiB buffer, best of 8: write_range ")), "ranges timing missing: {out}");
        assert!(out.lines().any(|l| l == "ranges ok"), "ranges ok missing: {out}");
        // C47: culling on the card and an indirect draw (`cull.sq`): the counter of the compaction is the instance count of the draw, the picture equals `gpu.soft`'s and the plain draw of the CPU's list, the counts are
        // clamped to their caps, and 2,000,000 instances (a tenth visible) run a whole frame with no read-back.
        assert!(out.lines().any(|l| l.starts_with("cull scene: 3000 instances, 672 visible: counter 672 equal to the CPU's, the picture of the indirect draw 0 bytes from gpu.soft's and 0 from the plain draw of the list")), "cull scene missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("cull clamps: 8 cases ")), "cull clamps missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("cull 2M: 2000000 instances, 199712 visible (9 percent), counter on the card 199712;") && l.ends_with("0 bytes differ from the plain draw of the CPU's list")), "cull 2M missing: {out}");
        assert!(out.lines().any(|l| l == "cull ok"), "cull missing: {out}");
        // C47: an indirect dispatch (`dind.sq`): the workgroup counts written by the host or by a dispatch of the same call, clamped to the caps (2^31, 2^32 - 1, one axis), used twice in a call, the refusals, the library's
        // clamping module equal to the one `siq shader` makes of `clampsrc.sq`; the words are the ones `tests/gpu/src/dind.sq` works out by hand on `gpu.soft`.
        assert!(out.lines().any(|l| l.starts_with("dind: 8 cases ")), "dind cases missing: {out}");
        assert!(out.lines().any(|l| l == "dind ok"), "dind missing: {out}");
        // C37: patterned bytes written to and read from images and buffers come back exact at awkward sizes, an image never written reads as zeros, and 2 MiB each way takes milliseconds (`transfer.sq`).
        assert!(out.lines().any(|l| l.starts_with("transfer 960x540 (2073600 bytes), best of 8: write_image ")), "transfer timing missing: {out}");
        assert!(out.lines().any(|l| l == "transfer ok"), "transfer missing: {out}");
        // The typed interface (5.9g2d2: `@location` structs, a uniform block and a storage block) ran on both devices.
        for name in ["typed n=0 32x32:", "typed n=1 32x32:"] {
            assert!(out.lines().any(|l| l.starts_with(name) && l.contains("2 of 2 probe pixels drawn")), "{name} missing: {out}");
        }
        // 5.9g2d2: a fragment stage that writes its own depth (`frag_depth`: `BuiltIn FragDepth` and `DepthReplacing` under the layer): the depth test uses it, on both devices.
        assert!(out.lines().any(|l| l.starts_with("frag_depth 40x40") && l.ends_with("left green true, right red true")), "frag_depth missing: {out}");
        // 5.9g2d2: typed compute stages that write a storage buffer: the words are the ones `gpu.soft` computes from the same function (no tolerance), and the stage did write.
        for name in ["particles dt=0.5 ", "particles dt=0.25 "] {
            assert!(out.lines().any(|l| l.starts_with(name) && l.contains(": 0 of 288 bytes differ from gpu.soft")), "{name} missing: {out}");
        }
        assert!(out.lines().any(|l| l.starts_with("fill 16 floats: 0 of 64 bytes differ from gpu.soft")), "fill missing: {out}");
        // 5.9g2d2: `Bool`, arrays and nested structs in a uniform block (std140) and in storage blocks (std430): the 192 bytes of the output equal `gpu.soft`'s, and the stage wrote them.
        assert!(out.lines().any(|l| l.starts_with("blocks Item 2 x 96 bytes: 0 of 192 bytes differ from gpu.soft")), "blocks missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("rev 2 arrays of 4 floats: 0 of 32 bytes differ from gpu.soft")), "rev missing: {out}");
        // 5.9g2d2: workgroup memory and the barrier: 16 workgroups reduce 1000 integers to the sum the CPU gets (the words equal `gpu.soft`'s, whose invocations are tasks that meet at the barrier), and cells
        // that hold a struct are read after the barrier from the neighbour.
        assert!(out.lines().any(|l| l.starts_with("reduce 1000 numbers by 16 workgroups: 0 of 64 bytes differ from gpu.soft; the sum is 199500, the CPU's 199500")), "reduce missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("rot 2 workgroups of 8 cells: 0 of 256 bytes differ from gpu.soft")), "rot missing: {out}");
        // 5.9g2d2j: atomics: 1000 invocations count into bins and keep the least, the greatest, the sum and a compare-exchange count (words equal to `gpu.soft`'s and to the CPU's), and atomics on workgroup memory.
        assert!(out.lines().any(|l| l.starts_with("atomics hist 1000 numbers: 0 of 48 bytes differ from gpu.soft; 0 of 12 words differ from the CPU")), "atomics hist missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("atomics wgat 2 workgroups of 64: 0 of 64 bytes differ from gpu.soft")), "atomics wgat missing: {out}");
        // C39: bit operators and float bits in a shader: 32 pairs of edge words through 41 operations, the words of the device equal `gpu.soft`'s and the model's (`tools/golden_bits.py`).
        assert!(out.lines().any(|l| l.starts_with("bitops 32 pairs x 41 words: 0 of 5248 bytes differ from gpu.soft; model: equal")), "bitops missing: {out}");
        // `log2`, `exp2` and `powf` of an `F32` in a shader: 64 triples, the device within the tolerance of the CPU's values (the line prints the worst errors).
        assert!(out.lines().any(|l| l.starts_with("mathfn 64 triples: worst error") && l.ends_with("tolerance: kept")), "mathfn missing: {out}");
        // C51: PackHalf2x16 and UnpackHalf2x16 on the card give the words of `gpu.pack_half2` and `gpu.unpack_half2` (and of `gpu.soft`) for 4,096 pairs and 4,096 words; a NaN's payload may differ and is counted.
        assert!(out.lines().any(|l| l.starts_with("half2 4096 pairs and 4096 words: 0 packed words and 0 unpacked floats differ from gpu.soft;")), "half2 missing or different: {out}");
        // C48: `std.gpusort` on the card: thirteen shapes of keys equal the CPU reference, and a million keys with values are sorted five times (the line gives the GPU time and the wall times).
        assert!(out.lines().any(|l| l == "gpusort shapes: 13 cases, 0 differ from the reference"), "gpusort shapes missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("gpusort 1000000 keys with values: gpu ") && l.ends_with("equal to the reference: true")), "gpusort 1000000 missing: {out}");
        // C51b: `sin`, `cos`, `atan2`, `fract`, `gpu.smoothstep` and `gpu.mod` within the tolerance of `trigfn.close` (`fract` and `mod` exact).
        assert!(out.lines().any(|l| l.starts_with("trigfn 256 pairs: worst error within -pi..pi") && l.ends_with("tolerance: kept")), "trigfn missing: {out}");
        // C51b and C51c: a texture read in the vertex stage with `sample_level` (the cells of a grid take their colour from the texture and the flagged ones leave the picture), and blending on an `Rgba16F` target
        // (every blend state of the 8-bit scene but the constant one, with colours that are halves: the card gives the bits of `gpu.soft` to one step; the other colours are reported only).
        assert!(out.lines().any(|l| l.starts_with("vertex_texture: [1.0] 0 of 16384 differ")), "vertex_texture missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("blend_16f: [0.0] ") && l.contains("(tolerance 1)")), "blend_16f missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("blend_16f_rounded: [0.0] ") && l.contains("(reported, not checked)")), "blend_16f_rounded missing: {out}");
        // The scenes with textures, shadows and mip levels (`scenes2.sq`) ran too, each with its figures.
        for name in ["sampling:", "float_nearest:", "formats:", "shadow:", "mip_chain:", "mip_explicit:", "mip_trilinear:", "mip_affine:", "deriv:", "mip_formats:"] {
            assert!(out.lines().any(|l| l.starts_with(name)), "{name} missing: {out}");
        }
        eprintln!("ran on {}\n{}", out.lines().next().unwrap(), out.lines().filter(|l| l.contains("differ") || l.starts_with("mathfn") || l.starts_with("transfer 960x540")).collect::<Vec<_>>().join("\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
