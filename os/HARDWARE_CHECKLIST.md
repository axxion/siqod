# SiqodOS Real-Hardware & VM Bring-Up Checklist (Phase 13)

> **DUR / STOP — SAFETY NOTICE (READ FIRST):**
> - Do **not** write `siqodos.img` to any internal/system disk. Always verify the target USB stick's size and model before writing.
> - **Disk Safety Status (P0 Complete):** Starting with Phase 13, SiqodOS NVMe, AHCI, and xHCI probes are **strictly READ-ONLY by default** on physical hardware (`NVME_RO_PROBE_OK`, `AHCI_RO_PROBE_OK`, `XHCI_RO_PROBE_OK`). A disk is written (and a `cas_fs` formatted) **only** inside a GPT partition of the dedicated SiqodOS CASFS type GUID (`SIQODOSCASFSPART`) on a disk that carries nothing but that partition and the ESP (the `PartitionGate`, `os/libs/hw_model/src/partition_gate.sq`); a disk with any other partition (another OS, data, an unknown type) is never approved, a model string or a marker file on the ESP approves nothing, and a probe never leaves PCI bus mastering switched on. There is no write opt-in file any more (`\SQDIR001\WRITE.OK` was retired).
> - Even with P0 read-only guards active, **first-contact tests should still be run on a spare PC or with important internal disks unplugged/disabled in BIOS/UEFI** until you confirm `NVME_RO_PROBE_OK` / `AHCI_RO_PROBE_OK` on screen.
> - **Laptop whose internal drive cannot be switched off in the firmware setup: put the empty file `\SQDIR001\NOSTOR.ON` on the stick.** The kernel then touches no NVMe, AHCI or virtio-blk controller (no register access, no reset, no bus mastering): `STORAGE_SKIPPED reason=NOSTOR.ON`, and the OS runs from the stick only. This is the documented default of the first real-PC run (`os/HARDWARE_BRINGUP.md` Section 4.2).

Run these steps **only after** `bash os/tools/phase13_test.sh` passes under QEMU+OVMF.

---

## 10-Step First Real x86-64 PC Bring-Up Procedure

### 1. Safety Block First
- Confirm the test PC holds **no irreplaceable data** (or unplug/disable internal NVMe/SATA drives in UEFI setup for the very first boot; if the firmware cannot disable them, create `\SQDIR001\NOSTOR.ON` on the stick).
- Verify the build you flashed is Phase 13+ (read-only probes by default; writes only inside the dedicated CASFS partition of a disk that holds nothing else but the ESP).

### 2. Pre-Flight UEFI Setup (Before Writing the USB Stick)
- Enter UEFI/BIOS setup and verify:
  - **Secure Boot:** OFF (image is unsigned)
  - **CSM / Legacy Boot:** OFF (pure 64-bit UEFI)
  - **SATA Mode:** `AHCI` (not RAID / Intel RST)
  - **Intel VMD:** OFF (if present; otherwise SiqodOS will log `STORAGE_HIDDEN hint=RAID_CLASS_01_04`)
  - **USB Legacy Keyboard Emulation:** leave as default (Phase 13 xHCI probe is read-only by default so it will not break BIOS SMM keyboard emulation)
- Photograph the UEFI setup screens (**Boot**, **SATA/Storage**, **USB**).

### 3. Hardware Inventory First (From Existing Windows or Linux)
Before booting SiqodOS, save a text file with the machine's inventory (this decides which physical NIC driver is built next in P7):
- **Linux:** `lspci -nn`, `lscpu`, `free -h`, `sudo dmidecode -t bios`
- **Windows:** Device Manager Hardware IDs (`VEN_xxxx&DEV_xxxx`) for Storage (NVMe/AHCI), xHCI, and NIC; `systeminfo` for BIOS vendor/version and total RAM.
- Explicitly note whether total RAM is **above 4 GiB** (Phase 13 logs `MEM_SUMMARY largest=... above4g_pages=...`).

### 4. Screen Log Capture (Photograph, Do Not Rely on Memory)
- Hold a phone flat and steady, capturing the **entire screen including the top-right Stage Banner** (`STAGE 01/10 .. STAGE 10/10`).
- Take **three photos**:
  1. First kernel lines (`[1 INFO] SiqodOS Phase 13...` or `[0 UEFI]` pre-exit ConOut)
  2. ~10 seconds later
  3. Final resting screen (`SHELL_READY` or where it stopped)
- Note elapsed seconds from selecting the USB entry in the boot menu.
- If the screen goes black or the PC reboots within 2 seconds, record that explicitly (after P2, any post-exit CPU fault prints a red `FAULT #XX RIP=... CR2=... ERR=... STG=...` box on screen).

### 5. Read the Stage Banner (Not Just the Last Line)
Read the fixed top-right **Stage Banner** and any red/amber `[ERR]` / `[WARN]` lines:

| Stage Banner | Active Subsystem | If Stuck Here, Try Next |
|---|---|---|
| `STAGE 01/10 EARLY_IDT` | Early IDT / GOP init | Check if a red `FAULT` box appeared |
| `STAGE 02/10 PCI_ENUM` | PCI bus 0..255 scan | Record last `pci:` line |
| `STAGE 03/10 ACPI_WALK` | RSDP/XSDT/MADT/FADT/HPET/MCFG/DMAR | Check `ACPI_MADT_CPUS` & `ECAM_OK` |
| `STAGE 04/10 NVME_PROBE` | Read-only NVMe Identify & sector 0 | Reboot with `\SQDIR001\NOSTOR.ON` on the stick (or NVMe disabled in BIOS) if hung; every wait of the probe is bounded (see "Device policy notes") |
| `STAGE 05/10 AHCI_PROBE` | Read-only AHCI BOHC/IDENTIFY/sector 0 | Same; check SATA mode is AHCI, not RAID |
| `STAGE 06/10 XHCI_PROBE` | i8042 probe, `KBD_POLICY`, every xHCI controller (`XHCI_CTRL n/m`) | Photograph the `KBD_POLICY` and `XHCI_CTRL` lines; `XHCI.OFF` turns the live xHCI path off |
| `STAGE 07/10 APIC_CALIB` | x2APIC/xAPIC + 10 ms LAPIC calibration | Check HPET/PM timer values on screen |
| `STAGE 08/10 NET_PROBE` | VirtIO-net (soft-fails as `NET_NONE` on PC) | Expected `[WARN] NET_NONE` on real PC |
| `STAGE 09/10 SMP_TEST` | `<0x9F000` trampoline + `<4G` CR3 SMP | Note `SMP_NCORE_ATOMIC_OK` or `SMP_PARTIAL` |
| `STAGE 10/10 USER_ENTRY` | Scheduler test + Ring 3 `init` + `shell` | Look for `SHELL_READY` |

### 6. Controlled Experiments (One Change Per Boot)
1. **Boot A (Default Safe Mode):** Boot as built (`siqodos.img` written via `dd` or Rufus DD mode). Record all markers and photos.
2. **Boot B (Keyboard Check):** At `SHELL_READY`, test typing `echo merhaba` and `ls` on the internal/PS/2 or USB keyboard; record which keyboard responds.
3. **Boot C (Opt-In Probes — Only After A & B Are Recorded):**
   - Add empty file `\SQDIR001\XHCI.ON` to force the live xHCI USBLEGSUP handoff + scratchpads + Enable Slot even where a PS/2 controller exists (on a machine without PS/2 the live path is already chosen automatically: `KBD_POLICY ... xhci=auto live_by_policy=1`; `XHCI.OFF` forbids it). If `SHELL_READY` shows but the keyboard is dead and `KBD_POLICY` says `ps2=1`, the firmware may have stopped emulating PS/2: put `XHCI.ON` on the stick and boot again.
   - There is no write opt-in file: a disk with real data on it is never approved by the `PartitionGate`.

### 7. Hardware Result Matrix (Record One Row Per Machine in `os/HARDWARE_LIST.md`)
Fill in every field from the screen photos and inventory:
- Machine maker / model / BIOS vendor & version
- GOP resolution & stride; RAM total & `above4g_pages`
- `ACPI_MADT_CPUS` vs real logical cores; `SMP_*` marker
- `ACPI_HPET_BASE`, `ACPI_PM_TMR`, `ACPI_BOOT_ARCH`, `DMAR_DRHD`, `ECAM_OK`
- `X2APIC_OK` vs `XAPIC_OK`; `LAPIC_CALIB_OK ticks_per_ms`
- PCI IDs (`vvvv:dddd`) for Storage, xHCI, and NIC
- `NVME_RO_PROBE_OK` (model, NSZE, LBA size) / `AHCI_RO_PROBE_OK` / `XHCI_RO_PROBE_OK` (scratchpads, `legsup`)
- Keyboard input working? (PS/2 / USB / none)
- Reboots after 5 minutes? (Yes/No — verifies UEFI watchdog disarm)

### 8. Do NOT Do on First Boot
- Do **not** run `diskpart` or `dd` against any internal disk.
- Do **not** flash BIOS/UEFI firmware.
- Do **not** attempt xHCI DbC debugging on first boot (requires a second PC and a USB 3 Type-A-to-Type-A debug cable).

### 9. Troubleshooting If Nothing Appears on Screen
- Try another display output (HDMI vs DisplayPort vs internal laptop panel).
- Try a different USB port (USB 2.0 vs USB 3.0; avoid external hubs).
- If the motherboard has a physical COM1 serial header, connect a 115200 8N1 USB-UART adapter to capture the full serial log.

### 10. Return Format
Collect: (1) the three screen photos, (2) the saved hardware inventory text file (`lspci -nn` / Device Manager IDs), and (3) the filled matrix row from Step 7. This data directly drives the first physical NIC driver (P7) and USB HID keyboard completion (P9).

---

## Virtual Machine Platforms (Quick Reference)
- **Proxmox / KVM:** Machine `q35`, OVMF UEFI, default modern `virtio-blk` + `virtio-net` (tests R35-a2).
- **VirtualBox 7:** `qemu-img convert -f raw -O vdi siqodos.img siqodos.vdi`; Enable EFI + SATA AHCI.
- **VMware Workstation / Player:** UEFI firmware, NVMe or SATA disk, `e1000e` NIC.
- **Hyper-V Generation 2:** `qemu-img convert -f raw -O vhdx -o subformat=dynamic siqodos.img siqodos.vhdx`; Secure Boot OFF (boots to GOP shell via pre-exit ESP ELF loading).

---

## Real-PC Pre-Flight Risk Map (QEMU Matrix Coverage: `M01`–`M40`)

Before booting on physical hardware, check which matrix row in `os/HARDWARE_MATRIX.md` exercises each real-PC risk and what to watch for:

| Real-PC Risk / Hardware Variant | Representative Matrix Rows | What to Verify / Watch on Real PC |
|---|---|---|
| Modern Intel/AMD CPUs (Haswell, Skylake, EPYC) | `M13`, `M14`, `M15` | `CR4` SMEP/SMAP hardening + `std.ui` (`UI_NOTEPAD_READY`) |
| Older x86-64 CPUs without AVX / SSE4 / SMEP / SMAP (Nehalem, Core 2 / Conroe) | `M16`, `M17` | No `#UD`/`#GP` in kernel or `std.ui`; `CPUID(0).eax < 7` safely skips leaf 7 |
| High core count & multi-socket SMP (1..8 CPUs, sparse MADT APIC IDs) | `M01`, `M03`, `M18`, `M19`, `M20`, `M28` | `SMP_NCORE_ATOMIC_OK cpus=N` matches logical CPUs |
| Low RAM (256 MiB), 3–4 GiB PCI hole split, and >4 GiB RAM (up to 16 GiB) | `M21`, `M22`, `M23` | `MEM_SUMMARY` shows `above4g_pages>0` on >3–4 GiB machines; `<0x9F000` trampoline & `<4G` CR3/DMA |
| Missing HPET or RTC quirks (laptops / older boards) | `M24`, `M25` | `ACPI_HPET_BASE=0x0` falls back to `ACPI_PM_TMR` and completes `LAPIC_CALIB_OK` |
| ACPI FADT Rev 1 (`IAPC_BOOT_ARCH=0`) vs Rev 3+ PS/2-less UEFI (`i8042=off`) | `M17`, `M20`, `M25`, `M26`, `M29` | Modern PS/2-less PCs log `I8042_ABSENT_ACPI` (never hang on port `0x64`); legacy ACPI 1.0 boards still probe PS/2 safely |
| xAPIC-only vs x2APIC & RSDP v0 / missing XSDT | `M27`, `M28`, `boot_parse` unit tests | `XAPIC_OK` or `X2APIC_OK` + RSDT fallback when XSDT is absent |
| UEFI GOP resolutions (`640x480`..`2560x1600`) & minimal GOP mode tables | `M30`, `M31`, `M32` | Stage banner and `std.ui` render cleanly across tiny, high-res, and few-mode displays |
| USB keyboard alongside mouse/tablet on earlier ports | `M06`, `M11`, `M12`, `M33`, `M34` | Multi-port xHCI enumeration skips non-keyboard ports and binds `XHCI_HID_KBD_OK` (automatic on a PS/2-less machine, or with `\SQDIR001\XHCI.ON`) |
| Keyboard on the second of several xHCI controllers (chipset controller first, CPU controller second) | `M39`, `M40`, `devpolicy_test.sh K1/K2` | `XHCI_CTRL 1/2` ... `XHCI_CTRL 2/2`, `XHCI_HID_KBD_OK ... ctrl=2`; power-off quiesces the controller that owns the keyboard (`POWER_XHCI ... bm_off=1`) |
| Keyboard path policy (no PS/2 -> xHCI automatically; `XHCI.OFF`; `XHCI.ON`) | `devpolicy_test.sh K3..K7`, `M26`, `M36` | `KBD_POLICY ps2=.. xhci=auto\|on\|off live_by_policy=.. why=..` |
| Laptop whose internal drive cannot be disabled | `devpolicy_test.sh S1/S2` | `NOSTOR.ON` -> `STORAGE_SKIPPED`, no controller access after the kernel banner (QEMU trace), all foreign disks byte-identical |
| AMD IOMMU (IVRS) | `devpolicy_test.sh A1` | `IVRS_PRESENT units=n parse=ok read=n enabled=n dma_protection=unknown policy=unchanged` |
| USB keyboard behind an external USB hub | `M35` | Hub-attached keyboards are enumerated (route string, TT info) and log `XHCI_HID_KBD_OK ... route=0x<non-zero> hubs=1`; if a real hub misbehaves, plug the keyboard into a motherboard root port and read the `XHCI_ENUM_ERR step=` tag |
| Headless / keyboard-less boot (no PS/2 and no USB keyboard) | `M36` | Logs `I8042_ABSENT_ACPI` and `[WARN] KBD_NONE` clearly, reaches `SHELL_READY` without hanging |
| Foreign OS / data disks on NVMe, AHCI/SATA, or VirtIO | `M04`, `M05`, `M23`, `M37`, `M38` | `PartitionGate` denies writes (`gate=none`, zero bytes modified — SHA-256 unchanged) |

---

## Device policy notes (first real-PC blockers D3, D4, D7)

### Storage skip (`NOSTOR.ON`) and bounded storage waits
- `\SQDIR001\NOSTOR.ON` (also `NOSTOR.ON.txt`): `main.sq` neither scans for a virtio-blk device (that scan enables bus mastering) nor runs the NVMe and AHCI probes; `STORAGE_SKIPPED reason=NOSTOR.ON` is logged and the OS runs from the ESP (`ESP_ELF_LOAD_OK`). The PCI scan (`pci:` lines, `STORAGE_HIDDEN` hint) only reads configuration space. Without the file nothing changes.
- Audit of every wait in the storage probes (`nvme_live.sq`, `ahci_live.sq`): all of them have an iteration or millisecond bound. Worst cases: NVMe `CSTS.RDY` waits used `CAP.TO` and could be 127.5 s each (twice per probe): now clamped to 10 s (`dev_policy.CTRL_WAIT_CAP_MS`); NVMe command wait 1 s; NVMe shutdown 200 ms; AHCI `BOHC` hand-off 100 ms (2 s with `BB`), port stop 2 x 500 ms, task-file wait 500 ms, command wait about 1 s per command, per port, per controller. A machine with many dead AHCI ports can therefore spend tens of seconds in the AHCI stage, but it cannot hang there.
- `acpi_live.delay_us` (every wait above is counted in its 1 ms steps) used to guard against a timer that stops counting with a limit of 200 million reads per call. One uncached read costs hundreds of nanoseconds, so one step of a stopped timer took minutes and the 10 s NVMe wait would have lasted hours: effectively unbounded. It now gives up after 2000 reads of the same value in a row (a running HPET, 10 MHz or faster, or PM timer, 3.58 MHz, changes between two reads, each of which takes longer than one tick) and spins `us * 100` pause instructions instead. Estimated worst case with a stopped timer (not exercised: the timers of QEMU always count): 2000 reads are about 1 to 4 ms and the spin about 1.5 to 5 ms per requested millisecond, so a 1 ms step costs 3 to 9 ms; the clamped 10 s NVMe wait then ends in 90 s at most and the AHCI waits (at most 2 s each) in 18 s. A running timer is unaffected (matrix rows `M24`, `M25` use the PM timer only and `LAPIC_CALIB_OK` still passes).

### Keyboard path (`KBD_POLICY`)
- Every xHCI controller (PCI class `0C:03:30`, every bus/device/function) is tried in scan order until one has a HID boot keyboard; a controller without one is halted (`USBSTS.HCH` confirmed within 100 ms, else no further controller is tried because they share one DMA block) and its PCI command register restored before the next is opened. The power-off quiesce uses the PCI location stored in the keyboard state page, not "the first xHCI controller".
- Automatic enabling: no flag file, and either the FADT (revision 3+) clears `IAPC_BOOT_ARCH` bit 1 or the i8042 probe finds no controller. A machine that has a PS/2 controller never enters the live xHCI path by itself. `XHCI.ON` forces it, `XHCI.OFF` forbids it (wins over `XHCI.ON`). The silicon branch of the decision is covered by host tests (`hw_model/src/dev_policy.sq`) and under QEMU only through the `XHCI.TST` hook (QEMU's xHCI model otherwise always takes the live path, which every matrix row relies on).
- **How this avoids fighting the firmware's USB emulation (SMM):** the live path is the only one that takes ownership (`USBLEGSUP` OS-owned semaphore, wait for BIOS-owned to clear, SMI enables masked) and resets the controller. With a PS/2 controller present (real, or emulated by firmware through SMM) the controller is only read, so the BIOS keeps feeding keys through the emulated i8042; once the live path is taken (no PS/2 controller, or a forced `XHCI.ON`) the emulation stops, which is why `XHCI.ON` on a machine whose only keyboard is the firmware-emulated PS/2 one leaves it without a keyboard.
- **Probe order, i8042 before the xHCI hand-off:** kept. The automatic decision needs the i8042 result, so the order cannot be swapped without a circular dependency; the i8042 probe is the bounded five-step one (every wait is bounded, `0x64` is never touched when the FADT or a floating bus says there is nothing), and its worst case is a missing PS/2 keyboard on a machine with a firmware that emulates one badly, not a hang.
- Root-port power: a controller with port power control (`HCCPARAMS1.PPC`) comes out of the reset with its ports off; the ports are now powered and the scan waits up to 150 ms for a device to show. Not testable under QEMU, only reviewed against xHCI 1.2 section 5.4.8.

### Fixed sleeps
Condition-based now: the Intel XUSB2PR/USB3_PSSEN routing settle (was a fixed 10 ms: the registers are read back, at most 50 ms), the root-port settle above. Kept fixed because a specification demands the time: AHCI `BOHC` 25 ms after OS-ownership (AHCI 1.3.1 10.6.3), hub power-on-to-power-good (`bPwrOn2PwrGood`, clamped 20..100 ms), INIT/SIPI delays of the AP start (10 ms / 200 us, the MP start-up protocol), the 10 ms LAPIC timer calibration window (it is a measurement). Hub port reset polling (10 ms steps, at most 20) was already condition-based.

### AHCI 64-bit DMA (`CAP.S64A`)
The DMA block of the AHCI probe comes from the kernel allocator and is above 4 GiB on a big machine. A controller with `CAP.S64A` clear is left untouched (`[WARN] AHCI_S64A_REFUSED cap=.. dma=..`) instead of being given a high address; a controller with S64A set logs `s64a=1` in its marker. QEMU's controller always has S64A set, so the refusal is covered by the host test of `dev_policy.ahci_dma_ok` only.

### AMD IOMMU (IVRS)
`IVRS` is parsed like `DMAR` (`boot_parse/src/acpi.sq`, `parse_ivrs`: IVinfo, IVHD blocks 0x10/0x11/0x40, IVMD counted) and reported once: `IVRS_PRESENT units=n parse=ok|bad read=n enabled=n dma_protection=unknown policy=unchanged`; `enabled` counts units whose `IOMMU_CTRL.IommuEn` (register offset 0x18, bit 0) is set in firmware (only a unit below 4 GiB with a 16 KiB-aligned base is read). Nothing is refused and the xHCI/NVMe policy is not changed: an enabled IOMMU means "DMA protection unknown". The AMD-Vi hardware behaviour (device table, page faults on our DMA) is not modelled; the Intel side is the VT-d gate of the xHCI path.

## Black screen on the first boot: what to do (crash diagnostics)

On a real PC without a serial cable or a USB-UART adapter the only thing to look at is the UEFI GOP screen. Use the list below to tell where the boot stopped.

### 1. What is normal
- **`[0 UEFI] SiqodOS Phase 13 pre-exit...`** (the UEFI text console): shown while the kernel, before `ExitBootServices`, loads the ESP programs and reserves the 64 KiB of memory for the persistent kernel log (`EfiReservedMemoryType`, else `EfiRuntimeServicesData`). It is replaced by the GOP screen after one to three seconds.
- **A dark blue background and `STAGE 01/10` to `STAGE 10/10` at the top right**: the kernel is past `ExitBootServices` and draws into the linear GOP framebuffer.
- **`PERSIST_KLOG_OK pa=0x... boot_seq=1 prev_valid=false`**: at the first cold boot there is no valid signature of an earlier log, so the log was started clean (`prev_valid=false` is the expected value after a cold boot).
- **`[WARN] NET_NONE`** or **`[WARN] KBD_NONE`**: `NET_NONE` is normal on a PC without a supported network card; the shell (`SHELL_READY`) starts offline.

### 2. A red `KERNEL PANIC #XX` screen (no serial cable)
After `ExitBootServices` any Ring 0 CPU exception (`#PF`, `#GP`, `#UD`, `#DF`) makes the kernel, without allocating memory (`!noalloc !nopanic`), paint the whole screen dark red with a white `KERNEL PANIC #XX` heading in double size (16x32) at the top:
1. **Photograph the whole screen** (heading, registers, `BACKTRACE` and the `KLOG` lines at the bottom must be readable).
2. Write down:
   - **The vector (`#PF`, `#GP`, `#UD`, `#DF`) and `STG=0x...`**: the boot stage that failed.
   - **`RIP`, `RSP`, `CR2`, `CR3`, `ERR`, `CPU`**: the address of the failing instruction, the stack, the page-fault address and the CPU.
   - **`BT[00]` to `BT[15]`**: the call chain collected by walking the frame pointers (`RBP`).
   - **`KLOG:`**: the last kernel log lines before the panic.
3. If the machine is reset without losing power (warm reboot) and starts SiqodOS again, `dmesg --prev` in the shell prints the log of the previous boot and the structured panic record (`PREV_PANIC ...` and `BT[...]`). After a power loss, or when the firmware clears the memory, it prints `DMESG_PREV_NONE`; a log whose signature or FNV-1a 64 checksum does not match is never trusted and is started again. Whether the firmware of a given machine keeps the reserved memory over a reset is not verified on real hardware (QEMU with OVMF did not keep it).
4. With a VirtIO-GPU display (`GPU.ON`, virtual machines) the panic screen is drawn into a memory buffer that the host shows only after a flush; the panic path flushes it (`gpu_panic_flush_nopanic`, switching to the kernel page tables first), and `panic_diag_test.sh` checks the pixels on such a display.

### 3. The screen stays black (neither `[0 UEFI]` nor a panic screen)
1. **Secure Boot and CSM**: Secure Boot must be off and CSM/Legacy must be off.
2. **Try another display output**: some desktop GPUs give the UEFI GOP only to the first DisplayPort or HDMI output; on a laptop unplug the external monitor and use the internal panel.
3. **A GOP without a linear framebuffer**: if `[0 UEFI]` shows and the screen then goes dark without a panic screen, the firmware may offer only a blit-only GOP mode. If the board has a COM1 header, attach a USB-UART at 115200 8N1 and read the serial output (`=== KERNEL PANIC ===` or the last `STAGE` line).
4. **A fast reset (triple fault)**: if the screen goes dark within one or two seconds and the PC restarts by itself, the fault is during `ExitBootServices` or before the early IDT exists. Put the USB stick into another computer and read `\SQDIR001\BOOTLOG.TXT` on the ESP: its `STAGE 00/10 ...` lines and the `EBS_NEXT` mark show how far the kernel got before `ExitBootServices` (the file is limited to 64 KiB and wraps to the start). The file is written on the volume the kernel was loaded from and on no other disk. If `PREV_LOG_FOUND seq=...` shows in the serial output or in `dmesg` after a warm reboot, the persistent kernel log was kept in memory.
