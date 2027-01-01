# Topic: targets

`siq build [PATH] [-o OUT] [--target T] [--exe|--lib|--apk] [--bundle-id ID] [--profile FILE] [--sign IDENTITY] [--check-leaks] [--contain-traps] [-g]` writes a native executable for this host by default; no external toolchain. `--contain-traps` (x86-64 Windows, Linux) makes a trap in a `task.supervise` task a value, as on the interpreter (`siq topic tasks`); `--check-leaks` counts them.

| Target | Output | Notes |
|---|---|---|
| `windows`, `windows-arm64`, `linux`, `linux-arm64`, `linux-riscv64`, `macos` | executable | `macos` is a signed Mach-O for Apple Silicon; `windows-arm64` is `windows` in AArch64 (no `-g`, no `Ptr.of`); `linux-riscv64` is RV64GC, static, no C library (`E0218`), `std.simd` works; `windows` has an `asInvoker` manifest; `--lib`: `.dll`, `.so`, `.dylib` of the `@export(c)` functions (`siq topic ffi`) |
| `android-arm64`, `android-x64`, `android` | `.apk` (`android` holds both) | `NativeActivity`, no Java; logcat tag `siq`; `--exe` for `adb shell`; `--lib` the shared object |
| `ios-sim`, `ios-arm64` | `NAME.app` bundle | `--exe` writes the executable alone (`xcrun simctl spawn`) |
| `wasm` | `NAME.wasm` | WASI preview 1; no sockets, files, C, `Ptr` or `asm` (`E0218`); tasks work; `@export(host)` functions are exports (below) |
| `freestanding` | static ELF (x86-64) | `_start` returns the status in `rax`, the console address in `rdx`; no files, clocks, environment, network or C |
| `freestanding-riscv64` | ELF kernel for QEMU `virt` | loaded at 0x80000000 (`-bios none -kernel`); output to the UART, the status ends the machine |
| `uefi-x86_64` | `NAME.efi` (PE32+, subsystem 10) | a UEFI application; `io.print` goes to the firmware console (below); no files, clocks, network or C (`E0218`) |
| `x86_64-none` | `NAME.elf` (ELF64, `ET_EXEC`) | a program for Ring 3 of your own kernel (below); `io.print` and `proc.exit` are system calls; `--base ADDRESS` |

```sh
siq build app.sq                       # this host
siq build app.sq --target linux-arm64
siq build app.sq --target android      # signed .apk: adb install, logcat
siq build app.sq --target wasm         # run with wasmtime
```

## Android

`siq` signs the APK (scheme v2, SDK 24 and up); the debug key is made once in `~/.siq/android-debug-key` (`SIQ_ANDROID_KEY`: another). Output goes to the system log (standard output info, standard error error, tag `siq`; a final `exit STATUS` under `siq-status`: 0, 101 after a trap, 102 for `--check-leaks`). C only in the NDK's public libraries.

## iOS

`ios-sim` and `ios-arm64` write a bundle with `Info.plist` and an ad hoc signature. No UIKit: the app runs `main` and ends; output goes to its descriptors and the unified log (`siq-status: exit STATUS`).

A device runs only code signed with a certificate and profile of the user's Apple account, so for `ios-arm64`:

- `--bundle-id ID` names the app.
- `--profile FILE` puts the profile into the bundle as `embedded.mobileprovision` (sealed in `CodeResources`) and writes `NAME.entitlements` next to it: the entitlements the profile grants.
- `--sign IDENTITY` runs `codesign -f -s IDENTITY --entitlements NAME.entitlements --generate-entitlement-der NAME.app` (macOS host only; the first use asks for keychain access on the Mac's screen). Without it `siq` prints that command line.

```sh
siq build app.sq --target ios-arm64 --bundle-id dev.me.app --profile dev.mobileprovision --sign "Apple Development: Me (TEAMID)"
xcrun devicectl device install app --device UDID app.app
xcrun devicectl device process launch --console --device UDID dev.me.app
```

`devicectl` says exit code 0 for every app: read `siq-status`.

## wasm

`NAME.wasm` imports only `wasi_snapshot_preview1` and exports `memory` and `_start`, and the functions marked `@export(host)` (or `@export(c)`, which allows numbers, `Bool` and `Char` only). A trap writes `error: message` to standard error and exits 101 (no trace); deep recursion is the engine's trap (wasmtime: 134); keep a status below 126 (wasmtime 25 refuses more). Arguments, environment, clocks, sleep and tasks work.

**A library for any host** (page, node, wasmtime): a top-level `@export(host)` function is exported under its own name. Integers, `Bool` and `Char` are an i64 (a `BigInt` in JavaScript; `Bool` 0 or 1), `Float` an f64, a result may be nothing. `Str` and `Bytes` are the address of an object `[count | length | bytes]`: the module exports `siq_alloc(n)` (a new object of `n` bytes, count 1: write the bytes at +16) and `siq_release(h)` (a handle the module did not give you, 0 or one released twice is undefined behaviour of the host's making). A `Str` argument is borrowed; a `Str` result is the host's to read (length at +8, bytes at +16, UTF-8) and release. Call `_start` once first; memory may grow in a call, so read `memory.buffer` afresh. A trap calls `proc_exit(101)`: make it throw. `E0527` refuses generic, `mut` or `own` parameters, lists, structs, options, `Ptr`, a `@layout(c)` struct and a name used twice. `--web`: `siq topic web`.

```js
const wasi = { proc_exit(c) { throw new Error("trap " + c); } };
const imports = { wasi_snapshot_preview1: new Proxy(wasi, { get: (t, k) => t[k] ?? (() => 0) }) };
const { instance } = await WebAssembly.instantiate(await (await fetch("kit.wasm")).arrayBuffer(), imports);
const x = instance.exports; x._start();
x.add3(1n, 2n, 3n);                               // Int in, Int out: 6n
const u8 = () => new Uint8Array(x.memory.buffer);
const put = (s) => { const b = new TextEncoder().encode(s), h = Number(x.siq_alloc(BigInt(b.length))); u8().set(b, h + 16); return BigInt(h); };
const take = (h) => { const a = Number(h), n = Number(new DataView(x.memory.buffer).getBigInt64(a + 8, true));
  const s = new TextDecoder().decode(u8().slice(a + 16, a + 16 + n)); x.siq_release(h); return s; };
const arg = put("hello"); const out = take(x.shout(arg)); x.siq_release(arg);   // fn shout(s: Str) -> Str
```

## freestanding

`io.print` and traps write to a console buffer in the image (a length word, 64 KiB); the arena is 256 MiB. Kernel attributes: `@interrupt(N)` (RISC-V: the cause; x86-64: the vector, `siq topic x86`), `@naked`, `@layout(c)`, `@arena(bytes)`; `@section` and `@no_mangle` are refused (E0531).

`freestanding-riscv64` is a kernel image for `qemu-system-riscv64 -machine virt -bios none -kernel NAME -nographic`: output goes to the 16550 UART, arena 64 MiB, stack 1 MiB; the status (101 after a trap) ends the emulator. Hardware exceptions, stack overflow and interrupts with no handler trap.

## uefi-x86_64

`NAME.efi` is the file a firmware starts (`\EFI\BOOT\BOOTX64.EFI`, or from the UEFI shell). The entry `efi_main(image_handle, system_table)` follows the Microsoft x64 convention. `io.print`, `io.write` and `io.eprint` call `ConOut` and `StdErr` (UTF-8 text becomes UTF-16, a line feed a carriage return and a line feed; the firmware may mirror the console to COM1; after `exit_boot_services` the same calls write COM1 themselves). `proc.exit(n)` and a trap (101) return an error status, `n` with the high bit set; 0 is `EFI_SUCCESS`. The arena is 16 MiB in the image (`@arena(bytes)`; `@arena(0)` takes the heap from the firmware's pages), the stack is the firmware's (`siq topic stack`). The firmware's tables, screen and keyboard are `std.uefi` (`siq topic uefi`). Both x86-64 images (`freestanding` too) run in ring 0: `use std.x86` has the privileged instructions, `Ptr.read_volatile` reaches device registers (`siq topic x86`).

## x86_64-none

`siq build app.sq --target x86_64-none [--base 0x400000] -o app.elf`: a static ELF64 for a loader of your own. Two `PT_LOAD`, never writable and executable: headers, code and strings (read, execute, offset 0 at the base) and the zero-filled state and arena (read, write, no bytes in the file); the entry `_start` takes a stack of its own (128 KiB). `--base` (a multiple of 4096) moves the image: the code is relative to itself, nothing else changes. `@arena(bytes)` on `main` sizes the arena (1 MiB; at least 65536, on every target). `os/libs/kernel_core` loads it.

System calls (`syscall`): `rax` the number, `rdi rsi rdx r10 r8 r9` the arguments, `rax` the result; `rcx` and `r11` are clobbered, `rbx rbp r12 to r15` must come back. `io.print`, `io.eprint`, `io.write` are `SYS_WRITE(10)` of `buf, len` (1 to 256; longer text goes in chunks, an empty one makes no call); `proc.exit(n)`, the end of `main` and a trap (101, message and trace first) are `SYS_EXIT(0)`; the numbers are `runtime.NONE_SYS_*`, which `tests/x86_none.rs` compares with `os/libs/kernel_core/src/syscall.sq`. Any other call: `use std.sysc`, `unsafe { sysc.syscall3(num, a0, a1, a2) }` (`syscall0` to `syscall6`) gives `rax` as an `Int` (negative: an error); the numbers are yours, the kernel keeps the table; `E0218` on other targets. Files, clocks, environment, network, C, `std.x86`, `@interrupt`, `@naked` are `E0218`.

## Reproducible

The same sources, flags and compiler give the same bytes on every host (APK signatures differ).
