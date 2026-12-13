# Topic: targets

`siq build [PATH] [-o OUT] [--target T] [--exe|--lib|--apk] [--bundle-id ID] [--profile FILE] [--sign IDENTITY] [--check-leaks] [--contain-traps] [-g]` writes a native executable for this host by default. No external toolchain is needed for any target. `--contain-traps` (x86-64 Windows and Linux) lets a trap in a task under `task.supervise` be a value, as on the interpreter (`siq topic tasks`); `--check-leaks` then says how many traps were contained.

| Target | Output | Notes |
|---|---|---|
| `windows`, `linux`, `linux-arm64`, `linux-riscv64`, `macos` | executable | `macos` is a signed Mach-O for Apple Silicon; `linux-riscv64` is RV64GC, static, no C library (`E0218`), no SIMD vector unit but `std.simd` works; a `windows` executable embeds a manifest (`asInvoker`: no elevation prompt) |
| `android-arm64`, `android-x64`, `android` | `.apk` (`android` holds both) | `NativeActivity`, no Java; output in logcat tag `siq`; `--exe` writes an executable for `adb shell`; `--lib` the shared object |
| `ios-sim`, `ios-arm64` | `NAME.app` bundle | `--exe` writes the executable alone (`xcrun simctl spawn`) |
| `wasm` | `NAME.wasm` | WASI preview 1; no sockets, files, C, `Ptr` or `asm` (`E0218`); tasks work |
| `freestanding` | static ELF (x86-64) | `_start` returns the status in `rax` and the console address in `rdx`; no files, clocks, environment, network or C |
| `freestanding-riscv64` | ELF kernel for QEMU `virt` | loaded at 0x80000000 (`-bios none -kernel`); output to the UART, the status ends the machine |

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

`NAME.wasm` imports only `wasi_snapshot_preview1` and exports `memory` and `_start`. A trap writes `error: message` to standard error and exits 101 (no call trace). Arguments, environment, clocks, sleeping and `std.task` work.

## freestanding

`io.print` and traps write to a console buffer in the image (a length word, then 64 KiB); memory comes from a 256 MiB arena. Attributes for kernels: `@interrupt`, `@section`, `@no_mangle`, `@layout(c)`.

`freestanding-riscv64` is a kernel image for `qemu-system-riscv64 -machine virt -bios none -kernel NAME -nographic`: `_start` sets the stack and the trap vector, `io.print` and traps write to the 16550 UART, a 64 MiB arena, and the program's status (0, 101 after a trap) ends the emulator with that exit status. A hardware exception is a trap (`invalid memory access`, with the trace).

## Reproducible

The same sources, flags and compiler give the same bytes on every host (APK signatures differ only by the user's debug key).
