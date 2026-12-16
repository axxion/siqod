# Topic: targets

`siq build [PATH] [-o OUT] [--target T] [--exe|--lib|--apk] [--bundle-id ID] [--profile FILE] [--sign IDENTITY] [--check-leaks] [--contain-traps] [-g]` writes a native executable for this host by default. No external toolchain is needed for any target. `--contain-traps` (x86-64 Windows and Linux) lets a trap in a task under `task.supervise` be a value, as on the interpreter (`siq topic tasks`); `--check-leaks` then says how many traps were contained.

| Target | Output | Notes |
|---|---|---|
| `windows`, `linux`, `linux-arm64`, `linux-riscv64`, `macos` | executable | `macos` is a signed Mach-O for Apple Silicon; `linux-riscv64` is RV64GC, static, no C library (`E0218`), no SIMD vector unit but `std.simd` works; a `windows` executable embeds a manifest (`asInvoker`: no elevation prompt) |
| `android-arm64`, `android-x64`, `android` | `.apk` (`android` holds both) | `NativeActivity`, no Java; output in logcat tag `siq`; `--exe` writes an executable for `adb shell`; `--lib` the shared object |
| `ios-sim`, `ios-arm64` | `NAME.app` bundle | `--exe` writes the executable alone (`xcrun simctl spawn`) |
| `wasm` | `NAME.wasm` | WASI preview 1; no sockets, files, C, `Ptr` or `asm` (`E0218`); tasks work; `@export(host)` functions are exports (below) |
| `freestanding` | static ELF (x86-64) | `_start` returns the status in `rax` and the console address in `rdx`; no files, clocks, environment, network or C |
| `freestanding-riscv64` | ELF kernel for QEMU `virt` | loaded at 0x80000000 (`-bios none -kernel`); output to the UART, the status ends the machine |
| `uefi-x86_64` | `NAME.efi` (PE32+, subsystem 10) | a UEFI application; `io.print` goes to the firmware's console (below); no files, clocks, network or C (`E0218`) |

```sh
siq build app.sq                       # this host
siq build app.sq --target linux-arm64
siq build app.sq --target android      # signed .apk, run: adb install, output in logcat
siq build app.sq --target ios-sim      # .app for the simulator, signed ad hoc by siq
siq build app.sq --target wasm         # run with wasmtime
```

## Android

The APK is made and signed by `siq` (signature scheme v2, minimum SDK 24). The debug key is generated once into `~/.siq/android-debug-key` (`SIQ_ANDROID_KEY` names another file). Output goes to the system log (`standard output` info, `standard error` error, tag `siq`; a final `exit STATUS` under `siq-status`: 0, 101 after a trap, 102 for `--check-leaks`). An app can call C only in the NDK's public libraries.

## iOS

`ios-sim` and `ios-arm64` write a bundle with `Info.plist` and a code signature `siq` makes itself (ad hoc). There is no UIKit: the app runs `main` and ends; output goes to the app's descriptors and to the unified log (`syslog`, `siq-status: exit STATUS`).

A device runs only code signed with a certificate and provisioning profile from the user's Apple account, so for `ios-arm64`:

- `--bundle-id ID` names the app (the profile must be for it; any iOS target takes it).
- `--profile FILE` puts the provisioning profile into the bundle as `embedded.mobileprovision` (sealed in `CodeResources`) and writes `NAME.entitlements` next to the bundle: the entitlements the profile grants the app (`application-identifier`, `com.apple.developer.team-identifier`, `get-task-allow`).
- `--sign IDENTITY` runs the system's `codesign -f -s IDENTITY --entitlements NAME.entitlements --generate-entitlement-der NAME.app`, replacing the ad hoc signature with one made by the key in the keychain (macOS host only; the first use asks for keychain access in a dialog on the Mac's screen, so not from a remote shell). Without `--sign`, `siq` prints that command line.

```sh
siq build app.sq --target ios-arm64 --bundle-id dev.me.app --profile dev.mobileprovision --sign "Apple Development: Me (TEAMID)"
xcrun devicectl device install app --device UDID app.app
xcrun devicectl device process launch --console --device UDID dev.me.app
```

`devicectl` reports "exit code 0" for every app; read the status from `siq-status` in the log.

## wasm

`NAME.wasm` imports only `wasi_snapshot_preview1` and exports `memory` and `_start`, and the functions marked `@export(host)` (or `@export(c)`, which allows numbers, `Bool` and `Char` only). A trap writes `error: message` to standard error and exits 101 (no call trace). The module asks `proc_exit` for the right status, but wasmtime 25 on Linux refuses 126 or more (its own status 1) and node and other hosts differ: on `wasm` keep a status below 126. Arguments, environment, clocks, sleeping and `std.task` work.

**A library for any host** (a page, node, wasmtime): a top-level function with `@export(host)` is exported under its own name. Types: integers, `Bool` and `Char` are an i64 (a `BigInt` in JavaScript; the caller keeps a `U8` or `I32` in its range, a `Bool` is 0 or 1), `Float` an f64 (a `Number`), a result may be nothing. `Str` and `Bytes` are the address of an object `[count | length | bytes]`: the module also exports `siq_alloc(n)` (a new object of `n` bytes, count 1: write the bytes at +16) and `siq_release(h)` (a handle the module did not give you, 0, one released twice or a forged one is undefined behaviour of the host's making: borrowed handles are not validated). A `Str` argument is borrowed (the host releases the objects it made); a `Str` result is the host's to read (length at +8, bytes at +16, UTF-8) and release. Call `_start` once before the first export; memory may grow in a call, so read `memory.buffer` afresh. A trap calls `proc_exit(101)`: make it throw. Refused with `E0527` (at `siq check` when the declaration says so, else at the build): generic, `mut` or `own` parameters, lists, structs, options, `Ptr`, a `@layout(c)` struct, a name already used. `--web` is the other way (the page's functions), see `siq topic web`.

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

`io.print` and traps write to a console buffer in the image (a length word, then 64 KiB); memory comes from a 256 MiB arena. Attributes for kernels: `@interrupt(N)` (RISC-V: the cause; x86-64, `freestanding` and `uefi-x86_64`: the vector, with `!noalloc !nopanic`: `siq topic x86`), `@layout(c)`, `@arena(bytes)`; `@section` and `@no_mangle` are refused (E0531).

`freestanding-riscv64` is a kernel image for `qemu-system-riscv64 -machine virt -bios none -kernel NAME -nographic`: `_start` sets the stack and the trap vector, `io.print` and traps write to the 16550 UART, a 64 MiB arena, and the program's status (0, 101 after a trap) ends the emulator with that exit status. A hardware exception is a trap (`invalid memory access`, with the trace).

## uefi-x86_64

`NAME.efi` is the file a firmware starts (`\EFI\BOOT\BOOTX64.EFI` on a FAT volume, or from the UEFI shell). The entry `efi_main(image_handle, system_table)` follows the Microsoft x64 convention and keeps the registers the firmware expects back. `io.print`, `io.write` and `io.eprint` call `ConOut` and `StdErr` (UTF-8 text becomes UTF-16, a line feed a carriage return and a line feed; the firmware may mirror the console to COM1; after `exit_boot_services` the same calls write COM1 themselves). `proc.exit(n)` and a trap (101) return an error status, `n` with the high bit set; 0 is `EFI_SUCCESS`. The arena is 16 MiB in the image (`@arena(bytes)` on `main`; `@arena(0)` leaves it out and takes the heap from the firmware's pages), the stack is the firmware's, checked 64 KiB below the entry (a trap, not a crash). The firmware's tables, memory map, screen and keyboard are `std.uefi` (`siq topic uefi`). Test: `compiler/tests/uefi/run_qemu.sh NAME.efi` (QEMU and OVMF; it exits 77 when they are not installed). Both x86-64 images (`freestanding` too) run in ring 0: `use std.x86` has the port, control-register, model-specific-register, descriptor-table and interrupt instructions, and `Ptr.read_volatile` reaches device registers (`siq topic x86`).

## Reproducible

The same sources, flags and compiler give the same bytes on every host (APK signatures differ only by the user's debug key).
