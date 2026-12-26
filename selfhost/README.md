# The compiler in Siqod

This is the compiler of record: it builds itself, and new features of the language, the library and the tools
go into it alone. It was written part by part after the Rust compiler of the project's beginnings and checked
against it on every source file of the repository and on broken copies of them, until the two agreed exactly on
every command, program and executable; the Rust compiler is now frozen in `bootstrap/rust/` (R.2f in
`docs/tasks.md`), a seed of last resort. The table says what each part was made to match.

| Part | Status |
|---|---|
| `src/lexer.sq` | Done. Prints what `siq lex` prints for the Rust lexer. |
| `src/tree.sq`, `src/parser.sq` | Done: the same syntax tree as `bootstrap/rust/src/parser.rs`, printed like `siq parse`, and the same syntax errors with the same recovery (lexer and parser diagnostics, messages and fixes included). |
| `src/fmt.sq` | Done: same output as `bootstrap/rust/src/fmt.rs`, including which texts it refuses. |
| `src/resolver.sq`, `src/stdlink.sq` | Done: name resolution, same output as `siq resolve`. |
| `src/types.sq`, `src/tyctx.sq` | Done: type collection, same output as `siq types`. |
| `src/typeck.sq`, `src/exhaust.sq`, `src/consteval.sq` | Done: type inference with exhaustiveness and contracts, same output as `siq typeck`. |
| `src/effects.sq`, `src/core_lower.sq`, `src/core_ir.sq`, `src/core_cap.sq` | Done: effects, judged on a small typed core (`siq effects`). |
| `src/ownership.sq` | Done: same findings as `siq ownership`. |
| `src/sir.sq`, `src/lower.sq`, `src/rc.sq` | Done: same SIR as `siq sir --lowered --rc`. |
| `src/verify.sq`, `src/mutants.sq` | Done (6.3a): the SIR verifier and its mutants. `siq sir FILE --verify` (also `siq build --verify`) checks the program after lowering, `comptime`, every optimizer pass (and inlining and memoization), reference counting and `coro`: blocks end in terminators, jumps pass what the target takes, every use is dominated by its definition, operand and result types fit each instruction, and after `rc` every `dup` has its `drop` path, no value is used after its last reference, only owned references are dropped and the counts agree on every edge. The functions that `coro` makes state machines are checked in every build, `--verify` or not. A finding is `error[E0900]` (a bug of the compiler) with the pass, function, block and value. `siq sir FILE --verify-mutants` damages the program in memory (twenty-two kinds: a terminator removed, a use before its definition, a value defined twice or never, a dropped `dup`, a double `drop`, ...) and prints `caught`, `MISSED` or `n/a` for each; `compiler/tests/verify.rs` verifies every program of the repository and the compiler building itself, and demands that every kind of damage is caught. |
| `src/coro.sq` | Done: functions that wait as stackless state machines, after reference counting, as `bootstrap/rust/src/coro.rs` (`sir FILE STD async` prints the analysis as `siq sir --async`; `sir FILE STD rc comptime` the program after it). |
| `src/opt.sq` | Done: the SIR optimizer (constant folding, trivial block parameters, branch and CFG simplification, dead code, inlining, scalar replacement of structs, tuples and enums, loop-invariant code motion and bounds-check removal in counted loops), the same program as `bootstrap/rust/src/opt.rs` leaves, between `comptime` and reference counting; `build --no-opt`, `--opt=LIST`, dump commands `opt`/`noopt`/`opt=LIST`. |
| `src/x64.sq` | Done: the machine-code assembler, tested against the byte sequences of the Rust one. |
| `src/codegen.sq` | Done for Linux: the same machine code as `siq code`, byte for byte, with and without the runtime (heap values, closures, library operations, foreign calls). |
| `src/runtime.sq` | Done for Linux: the allocator, entry point and shared helpers, byte for byte as `runtime.rs`. |
| `src/sys.sq` | Done for Linux: files, environment and clocks, byte for byte as `sys.rs`. Tasks need nothing of the system: their scheduler is `std.task` itself. |
| `src/runtime.sq`, `src/sys.sq` (Windows parts) | Done: the Windows entry point, allocator on `VirtualAlloc` and `kernel32` system calls, plus `call_win64` in `codegen.sq`. |
| `src/threads.sq` | Threads of native programs (5.1, written in Siqod only): `task.sys_thread` and `sys_thread_join` over `clone`, `pthread_create` and `CreateThread`, the number of threads, the scheduler's lock and the lock of `Shared`. |
| `src/netsys.sq` | Done: `std.net` natively (Linux system calls, Windows ws2_32, macOS libSystem), byte for byte as `net.rs`; `host.sq` passes the operations of interpreted programs to it. |
| `src/runtime.sq` (freestanding part) | Done: `--target freestanding`, an image without system calls (console buffer, static arena, the entry returns the status), byte for byte as `runtime::emit_freestanding`. |
| `src/elf.sq`, `src/pe.sq`, `src/bytes.sq` | Done: the ELF (static and dynamic) and PE writers; the executable of a program is byte for byte the Rust compiler's. |
| `src/dwarf.sq`, `src/pdb.sq` | Done: `build -g`, the DWARF sections (functions, lines, frames) and symbols after ELF images and in a `__DWARF` segment of Mach-O images, and for Windows a program database next to the executable (with the debug directory and unwind information in the image), byte for byte as `dwarf.rs` and `pdb.rs`. |
| `src/a64.sq`, `src/x64.sq` (AArch64 part), `src/macho.sq`, `src/runtime.sq` (macOS part) | Done: macOS on Apple Silicon. The AArch64 instruction words, the translation of the assembler's x86-64 instructions into them, the macOS entry point, crash handler and system-call shim over libSystem, and the signed Mach-O writer, as `a64.rs`, `x64.rs`, `runtime.rs` and `macho.rs`; byte for byte the Rust compiler's executables. |
| `src/apk.sq`, `src/elf.sq` (`link_android`), `src/runtime.sq` (Android part) | Done: Android (5.2). The app's entry `ANativeActivity_onCreate`, output to the system log and the x86-64 system-call shim of apps; images linked against bionic (executables and shared objects with section headers); the APK: binary XML manifest, stored zip entries on 16 KiB pages, APK Signature Scheme v2 with a generated debug key and its self-signed certificate. No Rust counterpart (new since R.2f). |
| `src/ios.sq`, `src/macho.sq` (`Platform`, `Seal`), `src/runtime.sq` (`emit_ios_log`) | Done: iOS (5.3). The macOS executable with the platform of iOS (devices and the simulator); app bundles: `Info.plist`, `CodeResources` and the ad-hoc signature that seals them, the output of apps in the unified log (`syslog`) besides their descriptors. For devices (5.3a): `--bundle-id`, `--profile` (the provisioning profile in the bundle, sealed; the entitlements it grants in `NAME.entitlements`) and `--sign` (the system's `codesign` makes the signature with the key in the keychain). No Rust counterpart (new since R.2f). |
| `src/qualify.sq`, `src/package.sq`, `src/front.sq` | Done: packages (`siq.toml`, `use pkg.x` modules, dependencies by `path`, qualified names), same lowered program as Rust. |
| `src/interp.sq`, `src/wide.sq`, `src/ctfe.sq` | Done: `comptime`. An SIR interpreter (same traps, fuel and recursion limit as `interp.rs`, 128-bit exact integer checks, the pure library operations) and the pass that puts the values in place of the calls, as `comptime.rs`; it runs between lowering and reference counting. |
| `src/diag.sq`, `src/check.sq` | Done: diagnostics as `diag.rs` and `source.rs` have them (code, severity, message, span, fixes, notes) and the three renderers (human, `--json`, `--brief`); `selfhost check`. Every pass reports with the messages, notes, fixes and spelling suggestions of its Rust counterpart: lexer, parser, resolver, type collection, type checking (exhaustiveness witnesses, contracts, `?` rules, traits and methods), effects, ownership, `comptime`, package modules (`E0201`, `E0205`, `E0212`). |
| `src/build.sq` | Done: `selfhost build`, a usable compiler. |
| `src/runner.sq`, `src/host.sq`, `src/interp.sq` | Done: `selfhost run`, the SIR interpreter as a program runner (effects through the host closure, traps with a trace, status 101). Tasks are state machines the scheduler of `std.task` runs; the interpreter only keeps the scheduler's word, boxed values and the failures of tasks. |
| `src/tester.sq`, `src/props.sq` | Done: `selfhost test`, the `test` and `prop` runners (generation and shrinking as `prop.rs`). |
| `src/tools.sq`, `src/toolcli.sq`, `src/explain.sq`, `src/codes.sq`, `src/scaffold.sq` | Done: `fix`, `ctx`, `api`, `query`, `explain`, `new`. |
| `src/lsp.sq` | Done: `selfhost lsp`, the language server (the editor queries are in `tools.sq`). |
| `src/mcp.sq`, `src/cliout.sq`, `src/spawn.sq` | Done (6.2c): `siq mcp`, the Model Context Protocol server over standard input and output or Streamable HTTP. `check`, `fix`, `ctx`, `api`, `query`, `explain` and `topic` are answered in its own process by the `run` functions of their modules (`cliout.sq` carries a command's status and streams, the command line prints it); `run` and `test` are children that `spawn.sq` ends, with everything they started, at `timeout_secs`; resources (topic sheets, corpus) and the prompt `start-task`. `reach.sq` (9.163, 9.167): the workspace root, the gate every path goes through, and the cleaning of the text a model reads. No Rust counterpart. |
| `src/manifest.sq`, `src/lockfile.sq`, `src/sha256.sq`, `src/release.sq` | Done: the manifest reader, dependency resolution, `siq.lock` (SHA-256), `lock`, `semver`; dependency capabilities (`E0214`) and import cycles (`E0213`) are reported by `package.sq`. `src/editions.sq`, `src/migrate.sq` (6.7): each package is read by its own edition (a warning an edition makes an error, `editions.rules`), and `siq migrate`. |
| `src/main.sq`, `src/toolcli.sq`, `src/stdgen.sq`, `src/stdsrc.sq` | Done: the command line of `siq` (R.2a): every command and option of `bootstrap/rust/src/main.rs`, with the standard library inside the executable. |

## It is `siq`

The package is named `siq` and builds `target/siq` (`target/siq.exe` on Windows): the command `siq`, which prints diagnostics, traps, `wrote` lines and errors on standard error and what a command is for on standard output. `bootstrap/bootstrap.sh` and `bootstrap/bootstrap.ps1` build it from scratch and install it as `bin/siq` (see the README at the top).

| Command | Does |
|---|---|
| `siq run [FILE\|DIR] [--no-opt\|--opt=LIST] [-- ARGS]` | runs `main` on the interpreter (status 101 on a trap) |
| `siq test [FILE...\|std.MODULE...] [--json]` | runs the tests and properties |
| `siq check [PATH...] [--json\|--brief]` | diagnostics (`ok`, or status 1 on errors) |
| `siq build [PATH] [-o OUT] [--target windows\|linux\|linux-arm64\|macos\|ios-arm64\|ios-sim\|android-arm64\|android-x64\|android\|freestanding\|wasm] [--web] [--exe\|--lib\|--apk] [--bundle-id ID] [--profile FILE] [--sign IDENTITY] [--check-leaks] [-g]` | executables (with the execute bit on Linux and macOS hosts); for Android an APK, its shared object (`--lib`) or an executable for `adb shell` (`--exe`); for iOS an `.app` bundle (for a device with `--bundle-id`, `--profile` and `--sign`) or an executable for `xcrun simctl spawn` (`--exe`) |
| `siq fmt [--check] [FILE...]`, `siq fix [--all] [--dry-run] [FILE...]` | formats in place, applies the machine-applicable fixes |
| `siq ctx FILE SYMBOL`, `siq api FILE\|std.MODULE`, `siq query type FILE:LINE:COL`, `siq query refs NAME`, `siq query callers FILE FN`, `siq rename OLD NEW` | signatures, public API, types, references and renaming |
| `siq explain [CODE]`, `siq new NAME`, `siq version`, `siq help` | diagnostic codes, a new package, the version, the usage |
| `siq lock [--release]`, `siq semver` | `siq.lock` and the public API check |
| `siq migrate [--to EDITION] [--dry-run]` | rewrites the package for the next edition with the patches of `fix`, then changes `edition` in `siq.toml` (6.7) |
| `siq lsp` | the language server on standard input and output |
| `siq lex\|parse\|resolve\|types\|typeck\|effects\|ownership FILE`, `siq sir FILE [--lowered [--rc]] [--async] [--opt-again] [--verify|--verify-mutants]`, `siq code FILE [--rt]` | the developer dumps (in the Rust compiler's format) |

Without a file, the commands work on the package around the working directory. The standard library is inside the executable (`src/stdsrc.sq`, generated from `compiler/std` by `siq stdsrc compiler/std src/stdsrc.sq`; `compiler/tests/cli.rs` fails while it is not current); every command takes `--std DIR` to use a library directory instead. `build` refuses a program with errors (diagnostics sorted by position, status 1, nothing written), prints the warnings of one it builds, and removes a file before writing it (macOS kills a process whose executable was rewritten in place). `comptime` expressions are evaluated at compile time; a failing one is `error[E0444]` with its line. A package found from the working directory is named by a path relative to it (`src/main.sq`), where the Rust compiler showed the absolute path (SH.9b2), and `cannot read` errors lack the system's words the Rust compiler added.

The tests (`compiler/tests`, run by cargo) drive this compiler through its command line: `cli.rs` compares what each command prints, its status and the files it writes with the recordings in `compiler/tests/expect/cli` (written while the two compilers still agreed; `SIQ_BLESS=1` records new ones), `expect.rs` the diagnostics, the other files what programs do on the interpreter and natively, and `bootstrap.rs` stage 2 against stage 3 for every target. `verify.rs` runs the SIR verifier over the whole repository (6.3a). `fuzz.rs` mutates programs and library inputs and demands that nothing traps or hangs (6.3c: `SIQ_FUZZ_ITERS=N SIQ_FUZZ_SEED=S` for more; what it found stays in `tests/fuzz/corpus/`). `repro.rs` builds five fixed programs (`tests/repro/`) for every target and compares the SHA-256 of everything written with `tests/expect/builds.txt`, the same file on Windows, Linux and macOS: the pinned seed of the host builds them (the file changes only with a new seed; `SIQ_BLESS=1 cargo test --test repro` writes it), and the compiler under test must write the same bytes twice, from directories of different names (`SIQ_REPRO_ALL=1` leaves its list of every program and target in `compiler/target/repro-current.txt`, to compare across hosts by hand) (6.3d). `diff.rs` generates random well-typed programs (`tests/progen/`) and demands the same output and status from the interpreter, native code and wasm (6.3b: `SIQ_DIFF_PROGRAMS=N SIQ_DIFF_SEED=S` for long runs). The older spellings of the dumps name the library directory after the file: `siq sir FILE STD [rc] [comptime] [async] [opt|noopt|opt=LIST]`, `siq code FILE STD [rt]`, `siq types FILE STD` (with the `S` lines of the items checked completely in `typeck`), `siq psir PATH STD [rc]` for packages, `siq fmtdump FILE` (the formatted text, or `!`).

## Bootstrap

```
bootstrap/bootstrap.sh                     # Linux, macOS: seed -> stage 1 -> stage 2 -> stage 3, installed as bin/siq
powershell -File bootstrap\bootstrap.ps1   # Windows: the same, bin\siq.exe
```

The seed is, in order: an executable named by `SIQ_SEED` (looked up in `bootstrap/seeds.sha256`); the pinned seed executable of the host, downloaded from its GitHub release and checked against the SHA-256 in `bootstrap/seeds.sha256`; the frozen Rust compiler in `bootstrap/rust/`, built with cargo, when no seed is pinned for the host, the download fails, or `SIQ_SEED=rust`. Stage 2 must equal stage 3 byte for byte, and with a seed made from the same sources stage 1 equals them too (about 7 seconds per pass on a desktop x86-64 machine and on an M1). By hand:

```
cd selfhost && SEED build -o stage1      # stage 1: built by the seed
./stage1 build . -o stage2                 # stage 2, built by stage 1
./stage2 build . -o stage3                 # stage 3, built by stage 2
```

`--target linux`, `--target linux-arm64`, `--target macos` and `--target windows` give the executables for the other systems from any host; the seed executables of a release are stage 3 of one commit for each of them, built on one host and checked to be the bytes each system builds natively. `compiler/tests/bootstrap.rs` checks the chain for every target and runs the bootstrap script.

A new seed: build stage 3 of a commit for the four targets (`siq-windows-x64.exe`, `siq-linux-x64`, `siq-linux-arm64`, `siq-macos-arm64`), create a prerelease `seed-DATE-COMMIT` at that commit with them as assets (`gh release create ... --prerelease`), and add their lines to `bootstrap/seeds.sha256`. Re-bless `compiler/tests/expect/builds.txt` with the new seed (`SIQ_SEED=... SIQ_BLESS=1 cargo test --test repro`). Do this whenever the sources start to use something the pinned seed lacks: `the_pinned_seed_builds_the_tree` fails then. The Rust compiler can build the compiler as long as it uses only the language the Rust compiler knows; once it does not, a build from nothing goes through a seed whose commit it can still build.
