# The GPU in Siqod: `std.gpu`

The design of the general GPU layer that the roadmap's phase 5 names ("WebGPU, Vulkan and Metal bindings") and that `docs/tasks.md` 5.9 describes ("one Siqod API, with a shader subset of Siqod compiled to SPIR-V, MSL, HLSL and WGSL"). It sits under `docs/ui-design.md` (§4, §12.1) and the FFI work of 5.6c, 5.6h and 5.6s. Its first client is a game, Ergenekon, whose art draws hundreds of thousands of instanced surfels or triangles with shadow maps, several render targets and a full-screen look pass every frame: more than a CPU can do at the needed rate. The art side (the baker, the SDF library, the CPU lighting) is `docs/art-design.md`; this document is the GPU side. Neither is for games only: the compositor of 5.6s moves onto the same layer (5.6s7).

Markers as in `docs/design.md`: **[open]** for decisions not yet taken, **[measure]** for figures to be measured. Nothing here preempts the language and measurement work of phase 6 (6.1); it is planned, not built.

## 0. Decisions

Taken with the user's recommendations (G1 to G6); the open parts are marked.

| | Decision | Chosen | Alternative | Cost of the choice | Cost of the alternative |
|---|---|---|---|---|---|
| G1 | Shape of the API | **WebGPU's model**: device, queue, buffers, textures, samplers, bind groups, render and compute pipelines, command encoders, barriers inferred from declared usage. It maps onto Vulkan, Metal and D3D12; wgpu and Dawn prove it. | Vulkan's model with explicit barriers and memory. | Some control is given up: memory aliasing, manual barriers, bindless at first. | Several times the code a model must write per frame, and every synchronisation mistake becomes a model's mistake, which the compiler cannot catch. |
| G2 | First native backend | **Vulkan** (Windows and Linux on the development machine; Android later). Its shaders are SPIR-V, a documented binary that `siq` writes itself: no foreign compiler and no validator in the shipped pipeline. | Direct3D 12 first. | Windows users without a Vulkan driver are not covered until G6 or the fallback tier. | D3D12 wants DXIL, which drivers accept only with a validator hash (the algorithm is not documented by Microsoft), or HLSL text through the system's compiler. **[open]** whether unsigned DXIL is accepted on current Windows. |
| G3 | Shader text for the other backends | **Text where the system compiles it**: WGSL for the browser and MSL for Metal (`newLibraryWithSource:`), both written by `siq`. This is the exception `ui-design.md` §12.1, item 3, already accepts. | Bytecode for every backend. | Shader text is foreign at run time, though generated, never hand-written. | Not possible for the browser; on Apple, `.metallib` needs Apple's tools. |
| G4 | What is true | **The CPU is the reference.** A software device (`gpu.soft`) runs the same pipelines with the same Siqod shader functions compiled to native code. Hardware frames are checked against it within a tolerance, never byte for byte. | Trust each driver. | A second implementation of rasterisation, depth, blending and sampling to maintain, about 4,000 to 6,000 lines **[measure]**. | No tests without a GPU, no golden images, no debugging of shaders by printing or stepping. Neither fits the vision. |
| G5 | An effect | **`!gpu`**: creating and submitting GPU work is a capability, as `!net` is (`docs/design.md` §6; planned, not implemented). Shader functions themselves are pure. | No new effect. | One more name in the effect table. | A dependency could reach the GPU unseen. |
| G6 | The fallback tier | **Feature level 0**: what WebGL2 and GLES 3.0 give (no compute, no storage buffers, at most 4 colour targets, 16 textures per stage). The art of the first client fits it. Shared with the compositor's GLES and WebGL2 path (5.6s4, 5.6s5). | Modern APIs only. | A second, smaller backend family. | Older Android phones and browsers without WebGPU (about 9% of browsers, `ui-design.md` §4) are left out. |
| | D3D12 and DXIL | **[open]**, decided by G2's DXIL question; stage G8. | | | |
| P7 | `F32` that stays `F32` | **Decided 2026-11-18, done 2026-11-22 (5.9g0a)**: a real `F32` type, recorded in `docs/design.md` §3.1 (§2 below). | | | |

## 1. Principles that follow from the vision

- **One source, many backends, one reference.** A shader is an ordinary Siqod function, checked by the ordinary checker. The compiler lowers it to native code (for `gpu.soft` and for tests), to SPIR-V, WGSL and MSL, and later to HLSL or DXIL.
- **Resources are values.** `gpu.Buffer`, `gpu.Texture` and `gpu.Pipeline` are reference-counted handles, like `Shared[T]`: copying one gives the same object. A resource dropped while the GPU still uses it is freed after the frames in flight finish; the program never sees that. No lifetimes, no manual destruction.
- **Synchronisation is inferred.** Each pass declares what it reads and writes, and the encoder inserts barriers, as WebGPU does. Explicit barriers are not in the API.
- **Errors are values.** Device creation, pipeline creation and submission give `Res`, and a lost device is an error the program handles. A shader that breaks a rule is a compile-time diagnostic with a code and a fix.
- **Everything can be seen headless.** `siq gpu shot` renders a frame on `gpu.soft` or on an offscreen real device, to a PNG. A frame's command stream can be recorded and replayed on `gpu.soft` to locate where a hardware frame differs. A model debugs GPU code the way it debugs UI code (`siq ui shot`).
- **AI-first, measured.** The shader subset and the API are written by models; G2 and G3 carry a first-try measurement (§5) like 5.6b and 6.1, and the diagnostics are tuned by it.

## 2. Prerequisites in the language and the FFI (extending 5.6c)

| | Need | For | Task | State |
|---|---|---|---|---|
| P1 | Callbacks arriving on threads Siqod did not start, queued to the scheduler | Vulkan's debug messenger, Metal's completion handlers, D3D12's device-removed callback | 5.6c4d | Open; today the program ends |
| P2 | `Array[T, N]` values and arrays as fields of `@layout(c)` structs | `VkClearColorValue` (`float[4]`), `VkPhysicalDeviceProperties` (`char[256]`, `uint32_t[3]`), `MTLClearColor`, blend state arrays | 5.6c5f | Done (2026-11-18): `Array[T, N]` values, and `Array[T, N]` fields of `@layout(c)` structs as C arrays, by value across the C convention |
| P3 | Unions in `@layout(c)` (`@layout(c, union)`), or a declared byte image with typed views | `VkClearValue`, `VkClearColorValue`, `VkPerformanceCounterResultKHR` | 5.9g0 | Done (2026-11-22): a byte image `ffi.Image`, and array fields with `F32.bits` and `from_bits`; no `@layout(c, union)` (`docs/design.md` section 11) |
| P4 | Loading a library and finding symbols at run time (`ffi.open(name) -> Res[Lib]`, `lib.symbol(name) -> Opt[Ptr]`), so that a missing `vulkan-1.dll` is an error and not a failed start | Vulkan's loader, an optional D3D12 Agility SDK, fallbacks | 5.9g0 | Done (2026-11-22): `std.ffi`: `ffi.open`, `lib.symbol`, `lib.close` |
| P5 | `extern "host"` imports with `Buf` views shared with JavaScript | WebGPU in the browser (`device.queue.writeBuffer` from a `Buf`) | 5.6c5e (with 5.5) | Open |
| P6 | Window surfaces: `HWND`, a Wayland `wl_surface`, a `CAMetalLayer`, an `ANativeWindow`, a canvas | Every swap chain | 5.6h (5.6h1 first) | Open |
| P7 | `F32` arithmetic that stays `F32` | Shader semantics on `gpu.soft` that match the GPU's single precision; `F32` determinism | 5.9g0a | Done (2026-11-22): `+ - * /` and `sqrt` on `F32` give the single-precision result on every target, tested against numpy |
| P8 | Fixed-size vector and matrix types usable both in shaders and on the CPU (`Vec2`, `Vec3`, `Vec4`, `Mat4` over `F32`, `I32`, `U32`), on `F32x4` | Shaders, and A1 of `docs/art-design.md` | 5.11a, 5.11a1 | Part of A1 |

As of this writing none of 5.6c4d, 5.6c5e, 5.6c5f, 5.6h (its parts 5.6h1 to 5.6h7) or 5.6s4 and 5.6s5 is done; 5.6c5d (structs by value) is.

**P7 in detail (done 2026-11-22).** Siqod holds floats as doubles in SIR, so before this work `a * b` on two `F32` rounded once in double, not in single precision, and a shader run on `gpu.soft` as ordinary Siqod would have given different low bits than on hardware. Now an `F32` is the double of a single and every `+ - * /` is followed by a rounding to single (`docs/design.md` §3.1: the result is the single-precision one on every target, since a double operation rounded once to single is the single operation, tested against numpy's `float32`), `sqrt` is correctly rounded, no fused multiply-add is made unless written as `fma` (none exists yet), in the interpreter, the native backends and wasm alike. That makes `F32` deterministic across targets and `gpu.soft` a faithful reference within the rounding rules the GPU documents (it rounds every operation; its `sin` and friends differ). The `F32` forms of A1 (5.11a1) follow.

## 3. The shader subset

Shaders are plain Siqod functions marked `@shader` (decided in 5.9g2a: the mark is per function and not per module, so one module may hold shaders and their host code; `@shader` marks a helper, `@shader(vertex)`, `@shader(fragment)` and `@shader(compute, x, y, z)` an entry point of that stage, whose signature is checked). The checker enforces the subset and each rule has an error code and a fix (`siq topic shader`).

- **Allowed:** `F32`, `I32`, `U32`, `Bool`; the vector and matrix types; fixed-size arrays; `@layout(gpu)` structs; `let`, `var`, `if`, `match` on enums without payloads, `for` over ranges, `while`, `break`, `continue`, `return`; calls of other shader functions (inlined, no recursion); `math` functions in their shader form.
- **Not allowed:** heap allocation, `Str`, `List`, closures, traits with dynamic dispatch, effects, recursion, `Res` or `Opt` as values (an `Opt` may be used inside a function when it lowers to a flag and a value).
- **Entry points:** `@vertex`, `@fragment` and `@compute(workgroup: [x, y, z])`. Inputs and outputs are structs whose fields carry `@location(n)` or `@builtin(position | instance_index | vertex_index | frag_coord | front_facing | global_id)`. A fragment shader may write several `@location` outputs (several render targets).
- **Resources:** `@group(g) @binding(b)` on parameters of type `gpu.Uniform[T]`, `gpu.Storage[T]` (read-only at feature level 0), `gpu.Texture2D[F32 | I32 | U32]`, `gpu.TextureDepth`, `gpu.Sampler` and `gpu.SamplerCompare`.
- **Operations:** `sample`, `sample_level`, `sample_compare` (the shadow test), `load` (texel fetch, in vertex shaders too: bone matrices and character surfels are read this way), `dimensions`; `discard` in fragment shaders; derivatives (`dpdx`, `dpdy`) in fragment shaders.
- **Lowering**, through one shader IR derived from SIR (structured control flow; no `goto`):
  1. Native code, for `gpu.soft` and for unit tests that call a shader like any function.
  2. SPIR-V 1.3 binary, for Vulkan.
  3. WGSL text, for WebGPU, respecting WGSL's uniformity rules (derivatives and texture sampling only in uniform control flow, checked by Siqod's own pass with a fix).
  4. MSL text, for Metal.
  5. GLSL ES 3.00 text, for feature level 0.
  6. HLSL text, or DXIL, for D3D12 **[open]** (G2).
- **Verification:**
  - Every corpus shader runs natively and on `gpu.soft` with identical results.
  - Its SPIR-V passes `spirv-val`, as a test oracle only, outside the shipped pipeline.
  - Its WGSL compiles in a headless browser.
  - The same pixels come back from each device within tolerance.

## 4. Stages

Each stage is one or more sessions, in dependency order. Its exit is a test that a model can run. The tasks are 5.9g0 to 5.9g9 in `docs/tasks.md`.

The golden scenes below are owned by Siqod, under `compiler/tests/gpu/` (PNGs and the scene programs). Two are named:

- **the forge-like scene:** about a dozen SDF objects baked to roughly 240,000 instanced surfels, one directional light with a shadow map, snow, and 64 instanced characters, at 1920x1080 (and 320x180 for `gpu.soft` tests);
- **the character crowd:** 64 instanced characters of one skinned character (a skeleton of SDF primitives, bone matrices in a buffer) in several poses.

The game's own scenes are an external check (the game's repository runs them against a Siqod release); they are never a Siqod test.

**G0. Prerequisites** P1 to P5 and P7 to P8, with tests in the corpus on every target. P6 arrives with 5.6h1 (Windows) first. P7 waits for the decision (§2).

**G1. `std.gpu` and the software device.**
- The API of §0 (G1), with `gpu.null` (records commands; for unit tests) and `gpu.soft`.
- `gpu.soft` covers:
  - Rasterisation of triangles and instanced quads with exact top-left fill rules.
  - Depth test and write, blending, several colour targets.
  - Nearest and bilinear sampling with comparison samplers.
  - Formats R8, RGBA8, R16F, RGBA16F, R32F, RGBA32F and depth.
  - Running in bands on all cores (`gfx_par`).
- Exit: 30 golden scenes drawn by `gpu.soft` are byte-identical on the interpreter, natively on every host and on wasm. The forge-like scene renders on `gpu.soft` as a golden.
- State 2026-11-23 (5.9g1a and 5.9g1b): the API, `gpu.null` and `gpu.soft` are done: triangles, lines and points; depth with bias, stencil; blending, all formats; nearest, bilinear, trilinear and comparison sampling with mip levels (`generate_mips`, explicit levels, levels from the derivatives of the varyings); compute stages that write storage buffers; bands on all cores (and the vertex stage in chunks of instances). 31 golden scenes (55 checksums) are equal on the interpreter, natively at 1, 2 and 8 threads and on wasm, and to an independent Python mirror (`compiler/tests/gpu/tools/golden_gpu.py`), among them the forge-like scene (5,992 surfels baked from twelve distance-field objects and a ground, 64 instanced characters, a shadow map, 320 by 180) with its PNG as a golden. In G1 a pipeline's stages are Siqod closures (`siq topic gpu` states the subset that 5.9g2 compiles). `!gpu` is the only effect of `submit`: the wait for the bands is part of `!gpu` for the module `gpu` (`effects.ui_owned`), so the program of the soft device keeps its signatures on a hardware device. Not done: multisampling (WebGPU's 4 samples), compute writes made in place and workgroup memory (a stage returns its stores, applied after all invocations of a dispatch), device identity beyond null and soft; resources are reference counted already by the language (a handle is a `Shared`: the storage goes with the last copy, `destroy` is only the early release that GPU040 reports) and a hardware device must keep the frames in flight alive itself. The budget of section 6 for the forge-like scene on `gpu.soft` (50 ms on 8 cores) is missed in the measurement: 93 ms on 8 threads and 85 ms on one, about 1.9 times over, on a machine that other sessions kept at 94 to 100% load; `docs/performance.md` has the cause and the unmeasured expectation for an idle machine. Update (5.9g2c1, same day): after the rasteriser was reworked (its primitives as tables of numbers, nothing shared read with a count, `gpu.soft_reference()` kept as the plain path for the tests) the scene takes 33 ms at best and 44 in the middle on 8 threads at 5 to 66% load (81 and 88 before), 66 on one thread: the budget is met on this machine with a small margin, and not scaling past 4 threads; the compiled shaders are not written (a trivial stage saves 17% of the scene on one thread at most).

**G2. The shader compiler: native and SPIR-V.**
- The subset checker with its error codes, the shader IR, lowering to native code and to SPIR-V 1.3.
- Exit: every corpus shader gives the same results natively and on `gpu.soft`; `spirv-val` accepts all of them. The first-try measurement of §5 is run and recorded.
- State 2026-11-23 (5.9g2a, 5.9g2b; the exit is not met, see `docs/tasks.md`): the checker is done (E0490 to E0498, E0500, `@shader` per function, `selfhost/src/shader.sq`). The shader IR is lowered from the **typed tree** and not from SIR (a departure from the first sketch, on purpose: the tree still has structured `if` and loops, where SIR after lowering is a control flow graph that SPIR-V would need structured again; the library's own methods are inlined from their bodies, so `Vec3.normalize` and `Mat4.mul_vec` give the operations in the order `gpu.soft` evaluates them) with values flattened to scalars (`selfhost/src/shaderir.sq`), and SPIR-V 1.3 is written as bytes by pure Siqod for vertex, fragment and compute stages (`selfhost/src/spirv.sq`, `siq shader`): all 28 entry points of the 31 golden scenes, with goldens under `compiler/tests/gpu/spirv/` and a structural validator of our own (`selfhost/src/spirvval.sq`) because `spirv-val` was not installed on any machine used. Not lowered yet (an `E0499` each, never a crash): `match`, loops, `return` before the end, assignment to a field or an element, an index that is not a constant, lists of different lengths on the two sides of an `if`, a `discard` decided at run time. Not done: the native path for `gpu.soft` (a profile of the forge-like scene shows that the stages as closures are not where the time goes: see `docs/performance.md` 5.9g2), `spirv-val` as the oracle, WGSL and MSL, and the first-try measurement of section 5.
- State 2026-11-28 (5.9g2d1, game id C28 of the Ergenekon game: light and splat on the GPU need these): the lowering now has loops (`for i in a..b` and `a..=b` with bounds that are values, `while`, `break`, `continue`), `match` (numbers, `Bool`, enums without payloads, tuples of them: literals, ranges, `|`, bindings, guards), `return` before the end of a function (also inside loops and arms), indexes by a value into lists of literal length (read, and written through a place: `xs[i] = v`, `p.x = v`, `xs[i].y += v`) and a `discard` decided at run time. **How**: the IR got `SEL` (a select), a loop (`LOOP`, a phi for each variable the body changes, `LHEAD`, the condition, `LCOND`, the body, `LNEXT`, `LEND`) and `KILLIF`. A loop body is lowered twice (the first time to learn which variables change, then undone), with one exit at the header: `break`, `continue` and `return` set flags that guard the rest of the iteration (`if not left { rest }`), so every phi has two parents and every function has one `OpReturn`. `match` is a chain of `OpSelectionMerge` and `OpBranchConditional` (no `OpSwitch`: the arms have guards, ranges and tuples, and a switch would need N-way phis), an index by a value is a chain of `OpSelect` over the elements (no `OpAccessChain`: the lists are values of scalars, not memory; fine for the small local lists a shader has, buffers are indexed directly), a `discard` is an `OpKill` in a block at the end of the stage (`OpTerminateInvocation` needs an extension in SPIR-V 1.3). **Semantics, `gpu.soft` as the reference**: a discarded fragment writes nothing (no colour, no blend, no depth write, no stencil operation, not even the `fail` operation of a stencil test that would have failed: `sh_discard` marks the stencil with exactly such an operation and finds it only where the fragment was kept); `gpu.soft` runs the stage before the stencil and depth tests of a pipeline that has a stencil, and a depth test alone may reject first (the stage then does not run, which cannot be seen). An index out of range traps on `gpu.soft` and gives the last element in the SPIR-V (undefined in WebGPU too: keep it in range). An implicit-level `sample` or a derivative after a per-pixel `return` or `discard` is undefined on hardware (WGSL refuses it; not checked). **Verified**: five new golden scenes (`sh_lights`, `sh_blur`, `sh_match`, `sh_discard`, `sh_forms`; 36 scenes, 62 checksums) equal on the interpreter, natively at 1, 2 and 8 threads, on `wasm` and to the Python mirror; the 28 old SPIR-V modules are unchanged and 5 are new; `compiler/tests/gpu/tools/spv_run.py`, a Python interpreter of the SPIR-V that shares nothing with the compiler, runs each new module at every pixel and gets the mirror's colour and discard decision bit for bit (a version of the compiler that compared loop variables by value, not by instruction, fails it on 1,020 of 1,024 pixels); the structural validator learned loops, selects and `OpKill` and refuses damaged loops. **Still open**: `spirv-val` has not run on any module (it is not installed and was not installed), so the exit of 5.9g2 stays open; `f.v[k]` and `v.attrs[k]` by a value, a loop that changes the length of a list, the bit operators, and the first-try measurement of section 5.
- State 2026-11-28 (5.12j and 5.12k, game ids C19 and C20): **`frag_depth`**: a fragment stage that returns `gpu.color_depth(c, d)` (or `colors_depth`) writes the depth `d` of its fragment, as WGSL's `@builtin(frag_depth)` and SPIR-V's `BuiltIn FragDepth` with `OpExecutionMode DepthReplacing`. Semantics: `d` replaces the interpolated depth (the depth bias is not applied to it), clamped to the viewport's `[min_depth, max_depth]` and rounded to the attachment's format; the depth test and the depth write use it, so the test runs **after** the stage (the early rejection is lost; a stencil state already ran the stage first, and its `depth_fail` and `pass` operations see the new depth); a `discard` still writes nothing; the pipeline says `frag_depth: true` and needs a fragment stage and a depth state (`GPU044`), a pass without a depth attachment is `GPU090` as before. Conservative depth is not offered. In a shader, every path that does not discard gives a depth or none does (a stage with a mix is `E0499`, as WGSL has one output struct), and the call in a vertex or compute stage is `E0501`; on `gpu.soft` a stage that gives none under `frag_depth: true` keeps the interpolated depth, and a stage that gives one under `frag_depth: false` is ignored there while its module says `DepthReplacing` and Vulkan would use it (the flag and the stage must agree; nothing checks it yet, **open**: `std.vulkan` could compare the module with the flag and refuse with `GPU044`). The SPIR-V validator holds `FragDepth` (an output of a fragment shader) and `DepthReplacing` together. **Float targets**: R32F, RG32F and RGBA32F were already colour attachments, sampled textures and `read_texture` sources on `gpu.soft` (the audit found it: the `formats` scene reads all nine formats back); the missing part was the sampler: a 32-bit float texture is **not filterable** (WebGPU's `unfilterable-float` without the `float32-filterable` feature), so `gpu.soft` reads it at the nearest texel of the nearest level whatever the sampler says, and the mirror does the same; blending a 32-bit float target stays refused at pipeline creation (`GPU034`, as WebGPU without `float32-blendable`: accumulate by reading the last pass with `load` and writing the sum). The SPIR-V needs no capability for float colour outputs. **The Vulkan backend** (`std.vulkan`) was not run for this: Vulkan gives `VK_FORMAT_R32_SFLOAT` only with `SAMPLED_IMAGE_FILTER_LINEAR` on some devices, so a linear sampler on such a texture must be a nearest one there too (**open**).
- State 2026-12-05 (5.9g2d2, the oracle): `spirv-val` (SPIRV-Tools v2025.1) accepts all 38 golden modules under `vulkan1.1` and `spv1.3`, and Khronos' validation layer on lavapipe reported two errors in `std.vulkan` (`independentBlend` not enabled, `ALL_COMMANDS` on the subpass side of a render pass dependency), fixed; none in SPIR-V. The tests run them where installed (Linux: `apt install spirv-tools vulkan-validationlayers`).
- State 2026-12-06 (5.9g2d2, the typed interface): a vertex or fragment stage may take and return **structs whose fields carry `@location(n)` and `@builtin(name)`** and take **`@group(g) @binding(b)` parameters of type `gpu.Uniform[T]` and `gpu.Storage[T]`**, next to the `gpu.VertexIn`, `gpu.FragIn`, `gpu.Binds` form (which stays: the 38 older goldens are byte for byte unchanged). **How**: the parser takes attributes before a struct field and before a parameter (`ast.Field.attrs`, `ast.Param.attrs`; the resolver knows `location`, `group`, `binding`, `builtin`); `std.gpu` has `pub struct Uniform[T] { value: T }` and `pub struct Storage[T] { items: List[T] }` as plain generic structs, so a typed stage is still an ordinary function that `gpu.soft` can run (the pipeline's closure builds the struct, `gpu.Uniform { value: .. }` and `gpu.Storage { items: [..] }` from `Binds`: `compiler/tests/gpu/src/typed.sq`; a compiler-made adapter is **open**); the checker (`shader.sq`, `E0498` only, no new code) accepts the new shapes (a location is an `F32` or `Vec2/3/4`, the position a `Vec4`, `vertex_index` and `instance_index` an `Int`, `frag_coord`, `front_facing`; `T` is an `F32`, `Int`, `Vec2/3/4`, `Mat4` or a struct of them); the IR reads a block with `BLOAD` (group, binding, element, member, scalar) and `Prog.blocks` holds the layout. **SPIR-V**: a uniform is a `Block` struct in the `Uniform` class with the offsets of std140 (a `vec3` is 16-aligned and 12 long, a `Mat4` is `vec4[4]` with `ArrayStride 16`, rows as `b.mat4` has them), a storage buffer a `Block` struct holding one runtime array of the element struct (std430 offsets, `ArrayStride` the size rounded to the largest alignment, member `NonWritable`); every scalar is one `OpAccessChain` and `OpLoad`. **Vulkan**: `gpu.BindKind.UniformBlock` is descriptor type 6 (a uniform buffer; the buffer needs `gpu.UNIFORM`), `Storage` stays type 7, and `Uniform` stays type 7 for the shaders that read a buffer through `Binds` (a layout must say which the module declares; the validation layer says so when it does not: tried by naming `Uniform` for a block, `VUID-VkWriteDescriptorSet-descriptorType-00331` and `VUID-VkGraphicsPipelineCreateInfo-layout-07990`). **Checked**: `spirv-val` accepts the two new modules (`gpu_tests.typed.tvs`, `tfs`) with the 38 others under `vulkan1.1` and `spv1.3`; `spirvval.sq` knows `OpTypeArray`, the `Uniform` class, `Block` layouts (every member has an `Offset`, in order, aligned for its type; arrays have `ArrayStride`) and walks every `OpAccessChain` through the types (a struct is indexed by a constant); seven damaged copies are refused; `lavapipe` with the validation layer draws the scene (`tests/vulkan/src/typed.sq`, two values of the block's `n`) equal to `gpu.soft` in all 4,096 channels, with no message of the layer. **Not done**: writes to a storage block (stores stay `Store`), `gpu.Storage` of a type with `Bool`, a `frag_depth` builtin or a `@builtin` output other than the position in a struct, compute stages with typed parameters, a `Uniform` at a dynamic offset, arrays as fields of `T`, nested structs in `T`, and the compiler-made adapter for `gpu.soft`.
- **Uniformity** (not checked): an implicit-level `sample` or `dpdx`/`dpdy` after a per-pixel early `return` or `discard`, or inside a loop or `if` whose condition differs per pixel, is undefined on a GPU (WGSL refuses it; `gpu.soft` computes it). Sample before the early return, or use `sample_level` or `sample_grad`.
- Decisions the SPIR-V writer took and that G3 must honour **[open]**: every buffer of `gpu.Binds` is a `StorageBuffer` of floats at its set and binding (read-only unless the shader stores), because a `Binds` call does not say uniform or storage; the typed `gpu.Uniform[T]` and `gpu.Storage[T]` parameters of section 3 say it (State 2026-12-06 above), and a Vulkan layout uses storage descriptors for the others. `Int` is 32 bits signed in SPIR-V (`gpu.soft` computes it in 64 bits: a shader that overflows 32 bits differs), integer division is `OpSDiv` and `%` is `OpSRem`. Textures and samplers are separate `UniformConstant` variables as in WebGPU; a depth texture compared with `sample_compare` is a depth image. `NoContraction` is set on every float operation so that a driver does not fuse a multiply and an add (the bits then still differ from `gpu.soft` where the driver's `sqrt` or division is not correctly rounded). The group, binding, texture and sampler of a `Binds` call must be integer literals (E0500).

**G3. Vulkan on Windows and Linux.** On the development machine's GTX 1050 Ti; `lavapipe` as a software device in CI, a test oracle.
- Instance and device selection with feature checks; queues.
- Swap chain on a `HWND` (5.6h1) and on Wayland (5.6h2), resized and recreated when out of date.
- Its own memory sub-allocator; staging uploads.
- Pipelines with their cache saved to disk; descriptor sets behind bind groups.
- Command buffers with frames in flight, barriers from declared usage, timestamp queries, readback.
- Exit:
  - The forge-like scene at 1920x1080 with 64 characters, snow and shadows runs under 8 ms on the GTX 1050 Ti **[measure]**.
  - Readback matches `gpu.soft` within 2/255 per channel.
  - No validation-layer errors during the test run (an oracle again).

**G4. WebGPU in the browser.** The host script that `siq` writes gains the WebGPU calls; `Buf`s are shared with JavaScript (P5); shaders are WGSL.
- Exit: the same scene in headless Chromium; frames checked against `gpu.soft`.

**G5. Metal on macOS and iOS.** Through the Objective-C runtime (5.6c5: `objc_msgSend` under `@symbol`, frameworks under `@link`); `CAMetalLayer` from 5.6h4 and 5.6h7; shaders as MSL text.
- Exit: the scene on the Mac and in the iOS simulator; frames checked.

**G6. Feature level 0: GLES 3.0 and WebGL2.** Shared with the GPU compositor (5.6s4, 5.6s5); shaders as GLSL ES 3.00.
- Exit: the scene in a WebGL2 page and on the Android emulator.

**G7. Android on Vulkan** (5.6h5, 5.2d), with the GLES fallback chosen at run time.
- Exit: the scene on the emulator and on a phone.

**G8. D3D12** **[open]**, decided by G2's DXIL question.
- Exit: the scene with WARP in CI and on the development machine.

**G3a. The light on the GPU (5.11h1, `std.lightgpu`, topic `lightgpu`).** The first program that runs one `std.gpu` source on both devices. Decisions:
- **One source, two devices without a new `gpu.Device` kind.** The `@shader` functions are written once in the library (`lightgpu.fullscreen`, `lightgpu.shade`). `gpu.soft` runs them as closures; `std.vulkan` runs the SPIR-V of two one-line entry points in the program, since `siq shader` lowers only the entry points of the program itself (`shader.compile` is given the number of user items). `lightgpu.Lit` hides the two behind `upload`, `render`, `read`, `present`; a `gpu.Device` kind that holds SPIR-V stays 5.9g3b.
- **One fragment stage, no compute.** The frame is one full-screen triangle; the G-buffer is read with `load` (no sampler, no filter), the scene's numbers from one storage buffer of 112 vec4. The shadow march is a loop in the stage; compute was not needed (the compute pipeline is not on Vulkan yet).
- **What a shader cannot have, as tables.** The bit operators are `E0499`, so the integer hash of `std.light` (the jitter of the march, the ragged edge of snow, the sparkle, the rain's columns) is evaluated by the host with the same hash into textures (the noise planes, half floats that hold `k / 1024` exactly) and a table of the rain's columns; the noise lattice is a 64 by 64 `R32F` texture. A pixel then draws the numbers the CPU path draws, and the two paths differ only by `F32` against `Float` and the march's fixed point (1 of 255 on nine scenes).
- **Packed planes.** Depth is two bytes of an `Rg8` texture (an `R16` unorm is not a format of `std.gpu`), ao, sky openness, emissive and id one `Rgba8`.
- **Not done** (5.11h2): the palette vote and gouache looks, `zoom`, `checker`, the height plane the game asked for (`sprite.Frame` has none).

**G9. What a game needs on top.**
- **A light render graph:** passes with declared inputs and outputs (shadow, main pass with several targets, characters, particles, look pass).
- **Streaming:** asynchronous uploads under `!async`, a residency budget, region loading.
- **Tools:**
  - `siq gpu shot` (a scene or a recorded frame to PNG, on `gpu.soft` or a real device).
  - `siq gpu replay` (a recorded frame replayed on `gpu.soft`; the first draw whose output differs, with its pipeline and inputs).
  - `siq gpu bench` (time per pass from timestamp queries, written to `docs/performance.md`).
- Exit: a generated region of the forge-like scene's kind streams in without a frame over budget; `siq gpu replay` locates an injected shader bug in a test.

## 5. The AI-first exit: first try, measured

G2's subset and API are judged by what a model writes, as 5.6b judged `std.ui` and 6.1 judged the language:

- **Shader tasks (G2).** 12 tasks, each a short text (at most 64 words) and a scene: a gradient, a lit sphere with a normal map, a shadow lookup with PCF, a skinned vertex shader, a full-screen look pass, a compute-free blur by taps, and so on. A model writes the `@shader` module from the topic sheet alone. Score, per task, on `gpu.soft`: it compiles; it passes the subset checker; its image is within tolerance of the reference image. Report first-try rate, the rate after one round of diagnostics, tokens, and which error codes were hit most. The codes and fixes are tuned from the result; a rule that models break in more than 20% of first tries is a candidate for a better message or a wider subset **[measure]**.
- **API tasks (G1).** 6 frame programs (clear and triangle, instancing, render to texture, a two-pass shadow) scored the same way.
- The harness is the 6.1 one (`bench/gen/eval61/`: tasks as text and cases, 3 samples per task, a table of results), with its own task directory; results go to `docs/token-economy.md`.
- The art-side measurement (A3) is in `docs/art-design.md` §5.

## 6. Budgets **[measure]**

| | Budget |
|---|---|
| The forge-like scene, 1080p, 64 characters, snow, shadows, on the GTX 1050 Ti | under 8 ms GPU, under 2 ms CPU |
| Submitting a frame (encoding and submit) | under 0.5 ms CPU for 50 passes and draws |
| Pipeline creation with a warm cache | under 1 ms each |
| `gpu.soft`, the forge-like scene at 320x180 | under 50 ms on 8 cores (for tests, not for play) |
| Shader compilation (all backends) for 100 shaders | under 1 s, as part of the build |

## 7. Risks

1. **The shader compiler is the largest part.** SPIR-V needs structured control flow and exact decorations; WGSL has uniformity rules. Mitigation: a small subset first (the first client's shaders are about 300 lines in total) and the validator and browser as oracles.
2. **`gpu.soft` drifts from hardware** on rasterisation edges, derivatives and sampling, and on single precision until P7 is decided. Mitigation: the tolerance is stated per test, and rules follow the Vulkan specification's (top-left fill, sampling coordinates).
3. **Synchronisation.** Inferred barriers can be wrong or slow. Mitigation: validation layers in CI as an oracle; usage declared per pass so that inference stays local.
4. **CI without GPUs.** `lavapipe`, WARP and headless Chromium's SwiftShader are software devices outside Siqod, used only as test oracles; `gpu.soft` is Siqod's own.
5. **Platform rules.** DXIL signing on Windows **[open]**; Apple's toolchain requirements for App Store submission (`ui-design.md` §12.1, item 2) apply to games too.
6. **Drivers differ.** A device that loses itself or rejects a pipeline must be a `Res` error, with the fallback tier chosen at run time.

## 8. Order

Language and measurement first: none of this preempts the 6.1 work. Then, with `docs/art-design.md`:

1. A1 and A2 (pure `std`) → G0 → A3, A4, A5 (the baker) and, in parallel, G1 (`gpu.soft`). The baker's raster code and `gpu.soft` can be one implementation. G2's measurement can start once the subset checker exists.
2. G2 (shaders) → G3 (Vulkan on the development machine). From here a game draws on the GPU, with the baked sprites of art track A as the fallback.
3. G4 (browser) → G6 (feature level 0) → G5 and G7 (Apple, Android) → G8 (D3D12).
