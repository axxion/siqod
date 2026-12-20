# `os/tools/`

Host and WSL build/test helper scripts for SiqodOS.

## `bootpath_test.sh` (Console, Screen Choice and Application Processor Start, R64 D1/D5/D6)
```sh
bash os/tools/bootpath_test.sh           # BOOTPATH_ONLY=flood,smp_ok,smp_nolow,gop_vga,gop_two,gop_virtio,gop_ramfb selects scenarios; BOOTPATH_ESP_DIR=DIR reuses an ESP file tree
```
Boots the kernel under QEMU+OVMF from a FAT directory copy of the ESP files, one QEMU at a time under the shared lock. `flood`: the test hook `\SQDIR001\FB.TST` (`F`) prints 400 numbered lines on the bare console (VGA 640x480) and stops; the serial line `FB_FLOOD_DONE` carries the jump scrolls and a checksum of the console cells, and the screendump is checksummed by the script: all three must equal the numbers of `klog.con_model` (`siq test os/libs/klog`), the host model of the same console (the console keeps its text in RAM and redraws on a jump scroll; it never reads video memory, which on a real laptop is write-combined or uncached and slow to read). `smp_ok`: `-smp 4` shows `SMP_TRAMP pa=... vector=...` (the page comes from the firmware's `AllocatePages` below 0x9F000, there is no fixed fallback) and `SMP_NCORE_ATOMIC_OK cpus=4`; `smp_nolow`: the hook `\SQDIR001\SMP.TST` (`N`) takes the page away and the log says `SMP_SKIPPED reason=no_low_page` (the shell still comes up). `gop_*`: one, two (`VGA` plus `bochs-display`), `virtio-vga` and `ramfb` display devices: every Graphics Output Protocol handle is listed (`GOP_CAND`) and one is chosen (`GOP_CHOSEN`), by the pure rules of `boot_parse.gop`.

## `phase20_power_test.sh` (Single-Command Reboot and ACPI S5 Power-Off Harness, R65 step 1)
```sh
bash os/tools/phase20_power_test.sh          # PHASE20_ONLY=q35_shutdown,pc_reboot selects scenarios
```
Boots the kernel and types `shutdown` / `reboot` into the shell (q35, pc, and q35 with `i8042=off` and an xHCI keyboard). `shutdown` must make QEMU quit by itself (status 0, no `-no-reboot`, one boot banner, marker `POWEROFF_S5_OK` printed before the exit); `reboot` with `-no-reboot` must end QEMU on the reset (`REBOOT_RESET_OK`) and without it a second boot must appear and answer. The ESP file `\SQDIR001\REBOOT.TST` is a test hook: a first byte `1`..`3` skips that many leading reboot methods so the i8042, port 0xCF9 and triple fault fallbacks really fire; `U` forces the "S5 unknown" path (marker `POWEROFF_S5_UNKNOWN`, debug-exit status 0x2F, QEMU 95). The kernel logs a `POWER_PLAN` line at boot with the S5 sleep types found in the DSDT, the PM1 control blocks and the reset register.

## `phase17_host_model_test.sh` (Host Model Harness; NOT a kernel scheduler test)
Runs `siq test` of `os/libs/sched` (the scheduler and IPC STATE MACHINE, item 9.775, on a virtual clock) and then the Phase 14b display-server QEMU harness as a regression run:
```sh
bash os/tools/phase17_host_model_test.sh
```
SiqodOS has no preemptive kernel scheduler or context switch yet (item 9.776 is open); a pass of this script says nothing about kernel scheduling.

## `repro_image_test.sh`, `pe_check.sq`, `pe_check_test.sh` (reproducible images, PE compliance)
`bash os/tools/repro_image_test.sh` builds the ESP image, the GPT disk image and the GPT test disks twice from two copies of `os/` under different directory names, working directories, TMPDIR, TZ, locale, user, umask, `SOURCE_DATE_EPOCH` and wall clock, and requires equal SHA-256 for the kernel image, every ELF, the FAT32 ESP partition and the disk images (`OS_IMAGE_REPRODUCIBLE_OK`; slow, about 5 minutes). With a Windows compiler the copies go to the Windows temp directory (`SIQ_REPRO_TMP` names another one).
`siq run os/tools/pe_check.sq -- [--signed] IMAGE.EFI ...` checks a UEFI PE32+ image (headers, subsystem 10, alignment, W^X, NX_COMPAT, no section at RVA 0, section overlap, SizeOfImage/SizeOfHeaders, entry point, base relocations, empty certificate table) and exits 1 on a violation; the report is stable. `bash os/tools/pe_check_test.sh` runs its unit tests, the checker on the real kernel image and six mutants of it (`PE_CHECK_OK`). `make_esp_image.sh` runs the checker on `BOOTX64.EFI`: a violation is printed as `PE_CHECK_WARN` and the build continues (an older compiler lacks the NX_COMPAT fix); `SIQ_PE_CHECK=strict` makes it fatal (exit 12), `SIQ_SKIP_PE_CHECK=1` skips it. `pe_check_test.sh` is always strict.

## `make_esp_image.sh`, `verify_esp_image.sh`, `matrix_test.sh` (ESP-only boot gate)
The phase harnesses boot with a VirtIO data disk, which hides a fault of the path that real hardware takes: the programs live only on the ESP (`\SQDIR001\*.elf`, read before ExitBootServices, no `virtio_fs_gate`). That path has its own size limit (`BIG_ELF_MAX` in `elf_disk.sq`, shared with the loader), and a program above it is skipped silently (`ELF_LOAD_ERR ... ESP_MISSING_ELF` at the first `run`). These three scripts cover it:
```sh
bash os/tools/make_esp_image.sh OUT.img
bash os/tools/verify_esp_image.sh [OUT.img]
bash os/tools/matrix_test.sh --suite 12 --only M01,M03
```
Rows M01 (`esp-only`) and M03 (`esp-virtio`) of the matrix are part of the gate of every change to `os/kernel`: M01 starts the desktop from a 918 KiB `desktop_cli.elf` that exists only on the ESP and expects `CLIENT_RED_OK` and `UI_DESK_FOCUS_NOTEPAD`. The matrix keeps its monitor pipes in `mktemp` space, so run it with a work directory on the WSL file system (not `/mnt`).

## `mkgpt.sh` (Small GPT Test Disks for the PartitionGate)
`bash os/tools/mkgpt.sh OUT.img SIZE_MIB casfs|foreign` builds a raw GPT image (never a device path): an ESP plus a blank partition of the dedicated SiqodOS CASFS type GUID (the 16 ASCII bytes `SIQODOSCASFSPART`); `foreign` adds a Windows basic-data partition, i.e. a disk that carries another OS. `phase11_test.sh` uses `casfs` images (the NVMe and AHCI write tests run only inside that partition); `phase13_test.sh` uses `foreign` (the gate must refuse, the image must stay byte-identical) and a foreign VirtIO disk (never formatted, never written).

## `phase16_test.sh` (Single-Command End-to-End Phase 16 F3 Normal-Exit Cleanup & AgentGate Harness)
Runs the full Phase 16 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase16_test.sh
```
Verifies F3 single-PID surface ownership & normal `SYS_EXIT` memory reclamation (`F3_NORMAL_EXIT_RECLAIM_OK`), `AgentReadCap`/`AgentActCap` (`op 28..31`, `SYS_AGENT_SNAPSHOT..SYS_AGENT_KILL_EPOCH`), Ring 0 `F12` hardware kill-switch (`AGENT_KILL_EPOCH_REVOKED_OK`), and QEMU `screendump` PPM verification of the unclosable `"AJAN AKTIF"` badge in the top 24px trusted bar (`PHASE16_PPM_OK`).

## `phase15_test.sh` (Single-Command End-to-End Phase 15 `std.ui` Client Harness)
Runs the Phase 15 verification in WSL Ubuntu with one command (`SIQ=/path/to/siq` names the compiler):
```sh
bash os/tools/phase15_test.sh
```
A `std.ui` notepad (`os/user/ui_notepad`, backend `os/libs/ui_backend`) is a client of the Ring 3 display server (`os/user/ui_desk.sq`, the disk name `desktop_srv`; the notepad is `desktop_cli`, the capability profile of a surface client). Verifies that the client holds no framebuffer, input queue or focus call (`UI_NOTEPAD_NOCAP_OK`), that a window without the focus gets no input (`UI_NOTEPAD_BG_EACCES_OK`, op 27), that keys typed through the QEMU monitor reach the text field (`UI_NOTEPAD_TEXT=hi`, a changed frame), the read-only mapping and the inert band of the client's surface, and the screendump (trusted bar, the accent of the primary button, the typed text, the red `win_client` beside it).

## `phase14c_test.sh` (Single-Command End-to-End Phase 14c Scalable Desktop, WM & Clipboard Harness)
Runs the full Phase 14c verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase14c_test.sh
```
Verifies scalable surfaces (up to 32 surfaces & 1920x1080 backed by `mm` pool, per-PID quota `QUOTA_EXCEEDED_OK`, close-time memory reclamation `SURF_MEM_RECLAIMED_OK`), Ring 3 WM (`desktop_srv` move/resize/raise/minimize/close + trusted top bar taskbar), capability-gated clipboard (`CLIP_COPY_OK`, `CLIP_PASTE_OK`, `CLIP_NO_USER_ACTION_EACCES_OK`, `CLIP_BG_EACCES_OK`), and QEMU `screendump` PPM pixel verification (`PHASE14C_PPM_OK`).

## `phase14b_test.sh` (Single-Command End-to-End Phase 14b Multi-Window Display Server Harness)
Runs the full Phase 14b verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase14b_test.sh
```
Verifies capability-checked shared-memory surfaces (`KIND_SURFACE`, `op_required` 17..22, `SYS_SURF_CREATE..SYS_FOCUS_SET`), Ring 3 `display_srv` sole `KIND_FB` ownership & compositing of two Ring 3 `win_client` surfaces (`red` + `blue`) with z-order and top-24px trusted bar clipping (`trusted_clips=1`), server-only focus routing (`FOCUS_ROUTE_RED_OK`, `FOCUS_ROUTE_BLUE_OK`), negative isolation (`SURF_UNAUTH_EACCES_OK`, `SRV_RO_ENFORCED_OK`, `DEAD_CLIENT_CLEANUP_OK`), and QEMU `screendump` PPM pixel verification.

## `phase14_test.sh` (Single-Command End-to-End Phase 14a Display + Input UI Harness)
Runs the full Phase 14a verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase14_test.sh
```
Verifies capability-checked write-only Framebuffer VMO (`KIND_FB`, `op_required` 11..13, `SYS_FB_INFO`/`SYS_FB_MAP`/`SYS_FB_DAMAGE`), bounded PS/2 + xHCI HID keyboard/mouse `InputEventQueue` with overflow counter (`op 14`, `SYS_INPUT_POLL`), monotonic timer tick and next-frame wait (`op 15..16`, `SYS_CLOCK_TICK`/`SYS_WAIT_NEXT_FRAME`), negative tests (`sec_nocap` `EACCES` on FB/Input ops + `sec_nocap fb_fault` hardware `#PF` isolation on direct `USER_FB_VA` write), and QEMU monitor `screendump` PPM pixel verification of `ui_demo`'s rendered teal canvas and gold cursor.

## `phase13_test.sh` (Single-Command End-to-End Phase 13 Real-PC Safety & Bring-Up Harness)
Runs the full Phase 13 verification in WSL Ubuntu with one command across 5 QEMU profiles:
```sh
bash os/tools/phase13_test.sh
```
Verifies P0 (NVMe/AHCI strictly read-only by default; protective MBR `0x55 0xAA` + sentinel intact → `NVME_RO_PROBE_OK`), P1 (soft-fail without NIC `-nic none` → `NET_NONE` & `SHELL_READY`), P2/P3 (early IDT + `!noalloc` red fault screen, non-scrolling top-right `STAGE_BANNER_PPM_OK`, full framebuffer mirroring + pre-exit ConOut), P4 (`-m 6144 -smp 8` >4 GiB RAM with `<0x9F000` relocatable trampoline & `<4G` CR3, plus `-machine q35,hpet=off -smp 20` PM-timer fallback & 20-CPU SMP without false `SMP_4CORE_ATOMIC_OK`), P5 (4Kn `logical_block_size=4096` → `NVME_LBA_4096_SKIP` and `blkdebug` read-error injection), P6 (xHCI read-only on non-QEMU silicon unless `\SQDIR001\XHCI.ON`), and P8 (`ECAM_OK`, `DMAR_DRHD`, `ACPI_BOOT_ARCH`).
*QEMU modeling limits (D8):* QEMU 8.2.2 cannot inject slow NVMe `RDY`, `DSTRD > 0`, `CAP.MQES`, AHCI `BOHC`, xHCI `Max Scratchpad Bufs > 0`, BIOS-owned `0x8000`, firmware-enabled VT-d, or physical I219/I225/RTL8168 NICs; those are covered by pure host mocks in `os/libs/hw_model` (`siq test libs/hw_model`) or verified on first-contact silicon per `os/HARDWARE_CHECKLIST.md`.

## `phase12_test.sh` (Single-Command End-to-End Phase 12 Capability-Checked Kernel Harness)
Runs the full Phase 12 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase12_test.sh
```
Verifies T1 (`SEC_BAD_IPC_CLAMP_OK`, `cas_fs` R4-F-018), T2 (`SEC_NOCAP_DENIED_OK`, `op_required`, zero dropped `EffectSpec`), T3 (`PER_PROC_CSPACE_OK`, per-process CSpace & attenuated exec), T4 (`HANDLE_GEN_CHECK_OK`, `IPC_NOOVERWRITE_OK`, unified syscall ABI + `EAGAIN`), T5 (`SLICE_CONSERVED_OK`, 20 failed execs + 16 pings), T7 (`IST_SEPARATE_OK`, `KSTACK_GUARD_OK`), T8 (`queue-size=1024` clean rejection, per-owner DMA arena), T9 (`ELF_RO_ENFORCED_OK` via `sec_ro`), T11 (bounded `kbd_read_line` + watchdog tick), plus Boot 1 (`49`) and Boot 2 persistence (`51`).

## `phase11_test.sh` (Single-Command End-to-End Phase 11 Hardware-Readiness Harness)
Runs the full Phase 11 verification in WSL Ubuntu with one command across 4 QEMU machine/device profiles:
```sh
bash os/tools/phase11_test.sh
```
Verifies R35-a1 (ESP `\SQDIR001\*.elf` boot without `virtio-blk` + missing-ELF forensic exit 31), R35-a2 (modern-only VirtIO-PCI 1.2 `disable-legacy=on` Boot 1 + Boot 2 persistence), R35-a3/a4/a5 (q35 PCI golden table, ACPI XSDT/MADT/FADT/HPET/MCFG, x2APIC/xAPIC detection, LAPIC calibration, PS/2 fallback, and MADT-driven SMP for `-smp 2` and `-smp 8`), and live NVMe (`-device nvme`), AHCI (`-device ich9-ahci`), and xHCI + USB-KBD (`-device qemu-xhci -device usb-kbd`).

## `phase10_test.sh` (Single-Command End-to-End Phase 10 Harness)
Runs the full Phase 10 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase10_test.sh
```
Verifies N2 (SipHash-2-4 RNG for RFC 6528 TCP ISN, RFC 6056 ephemeral ports, DNS TXID, DHCP XID, and TSC fallback warning), N3/N1 (hardened TCP & IPv4), S1 (`os/libs/supervisor` in Ring 3 `init_sup` + kernel watchdog tick `WATCHDOG_TICK_OK`, `SUPERVISOR_POLICY_OK`), N9 (live VirtIO-net RX single-read DMA + `virtqueue.pop_used` + reset-on-broken), GOP framebuffer `screendump` pixel verification, single GPT disk image, and Boot 2 persistence.

## `phase9_test.sh` (Single-Command End-to-End Phase 9 Harness)
Runs the full Phase 9 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase9_test.sh
```
Builds all 12 Ring 3 ELF64 programs, `KERNELX64.EFI`, `disk.img`, and a single GPT disk image (`mkimage.sh` + `sgdisk -v`), boots QEMU+OVMF with `-vga std`, captures the live 8×16 colored GOP framebuffer via QEMU monitor `screendump`, verifies first-line glyph pixels, background color, and green `COLOR_OK` pixels, plus all supervisor/coreutils/network/persistence checks.

## `run_interactive.sh` & `run_interactive.ps1` (Interactive Graphical QEMU Launchers)
- **WSLg / Linux (`-display gtk` + `-serial mon:stdio`):** `bash os/tools/run_interactive.sh [--disk persistent.img]`
- **Windows PowerShell (auto WHPX / TCG fallback):** `.\os\tools\run_interactive.ps1 -QemuBin "C:\Program Files\qemu\qemu-system-x86_64.exe"`

## `mkimage.sh` (Single Reproducible GPT Disk Image)
Builds a 40 MiB raw GPT disk image (Partition 1: 33 MiB FAT32 ESP with `\EFI\BOOT\BOOTX64.EFI`; Partition 2: 4 MiB `cas_fs` + `SQDIR001` ELF64 partition) and prints `qemu-img convert` commands for `qcow2` and `vhdx` without executing them:
```sh
bash os/tools/mkimage.sh siqodos.img
```

## `phase8_test.sh` (Single-Command End-to-End Phase 8 Harness)
Runs the full Phase 8 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase8_test.sh
```
Verifies Ring 3 child `#PF` isolation (`PROC_FAULT_ISOLATED`), `init` supervisor restart of crashed `sec_bad` and `hello` children (`SUPERVISOR_RESTART_OK`, max 3 attempts), all Phase 7 coreutils (`echo`, `ls`, `cat`, `wc`, `grep`) via `shell` `run`, live networking (`ip`, `ping`, `dns`, `tcp`), and Boot 2 `cas_fs` reboot persistence.

## `phase7_test.sh` (Single-Command End-to-End Phase 7 Harness)
Runs the full Phase 7 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase7_test.sh
```
Builds all 12 Ring 3 ELF64 programs — including `cat`, `ls`, `echo`, `wc`, and `grep` under `os/user/coreutils/` backed by `os/libs/coreutils` + `os/libs/ulib` (`KernelSys` bound to `os/libs/kernel_core`) — packs a 4 MiB `disk.img` via `mkdisk.sh`, starts `tcp_echo_srv.sq`, and runs Boot 1 + Boot 2 interactive `sendkey` checks (`run echo`, `run ls`, `run cat`, `run wc`, `run grep`, `run hello`, `ip`, `ping`, `dns`, `tcp`, and reboot persistence).

## `phase6_test.sh` (Single-Command End-to-End Phase 6 Harness)
Runs the full Phase 6 verification in WSL Ubuntu with one command:
```sh
bash os/tools/phase6_test.sh
```
Optional overrides: `SIQ=/path/to/siq`, `SIQ_QEMU_LOCK`, `SIQ_QEMU_LOCK_WAIT`, `SIQ_QEMU_TIMEOUT`, `SIQ_SKIP_ROOT_CHECK=1`.

What it automates:
1. Compiles all 9 Ring 3 ELF64 user programs (`os/user/*.sq`, `--target x86_64-none --base 0x8000400000`) and `os/kernel` (`--target uefi-x86_64`), and builds `disk.img` via `os/tools/mkdisk.sh`.
2. Compiles `os/tools/tcp_echo_srv.sq` (`--target linux`), starts it in the background, and kills only its own PID on exit.
3. Boots QEMU+OVMF (`flock`, `timeout`, `mktemp -d`, `\EFI\BOOT\BOOTX64.EFI`, `romfile=`, `-boot menu=off`, `-monitor stdio`).
4. **Boot 1 (`qemu-exit: 49`):** Sends `echo merhaba`, `echo x > a.txt`, `ls`, `cat a.txt`, `run hello`, `ip`, `ping`, `dns`, `tcp`, `exit 24` via QEMU monitor `sendkey` and verifies every expected serial output line (`merhaba`, `WRITE_OK:a.txt`, `LS_OK:a.txt`, `CAT_OK:x`, `ELF64_DISK_EXEC_OK`, `IP_OK:10.0.2.15/24 gw=10.0.2.2`, `PING_ELF_OK`, `DNS_ELF_OK`, `TCP_ECHO_ELF_OK`, `PHASE6_BOOT1_PASS`).
5. **Boot 2 (`qemu-exit: 51`, same `disk.img`):** Sends `ls`, `cat a.txt`, `exit 25` via `sendkey` and verifies reboot persistence (`LS_OK:a.txt`, `CAT_OK:x`, `PHASE6_BOOT2_PASS`).

## `mkdisk.sh`
Builds a `4 MiB` VirtIO-blk raw disk image containing a `SQDIR001` ELF64 directory at Sector `32` and packed `--target x86_64-none` binaries starting at Sector `33` (leaving Sectors `0..31` clean for `cas_fs`):

```sh
bash os/tools/mkdisk.sh disk.img \
  init=init.elf shell=shell.elf ls=ls.elf cat=cat.elf \
  ping=ping.elf dns=dns.elf tcp=tcp_cli.elf sec_bad=sec_bad.elf hello=hello_user.elf
```

## `tcp_echo_srv.sq`
Pure Siqod TCP echo server (`std.net`, listens on `0.0.0.0:18080`, echoes one payload and exits) used to verify the Ring 3 `tcp` ELF64 client over QEMU SLIRP (`10.0.2.2:18080`) without `nc` or `python`:

```sh
siq build os/tools/tcp_echo_srv.sq --target linux -o tcp_echo_srv
```

## `run_qemu.sh`
Boots a compiled UEFI `.efi` image inside WSL Ubuntu using `/usr/bin/qemu-system-x86_64` and `/usr/share/OVMF/OVMF_{CODE,VARS}_4M.fd`:
- Checks `test -d /root/.siq` before running.
- Serializes runs with `flock /root/linux-slot.lock`.
- Enforces `timeout` on every QEMU invocation.
- Stages the FAT ESP (`\EFI\BOOT\BOOTX64.EFI`) and writable OVMF vars in `mktemp -d`.
- **OVMF PXE/HTTP delay note:** When attaching `virtio-net-pci`, pass `-device virtio-net-pci,netdev=n0,disable-modern=on,romfile=` and `-boot menu=off` (and boot via `\EFI\BOOT\BOOTX64.EFI`) to bypass the ~150s+ OVMF PXE/HTTP timeout.

- `crash_nightly.sh FROM COUNT [PROFILE...]`: nightly-sized crash-injection sweep of `cas_fs` over the simulated disk (host only, native; `SIQ`, `JOBS`, `IMGS` in the environment).
