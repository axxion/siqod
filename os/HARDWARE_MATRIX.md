# SiqodOS QEMU+OVMF Hardware Matrix (`HARDWARE_MATRIX.md`)

This document records the combinations covered by the `os/tools/matrix_test.sh` harness, which imitates the variety of real x86-64 UEFI PCs under QEMU+OVMF **with no network (`-nic none`)**: the expected markers, the observed results and the findings about readiness for real PCs.

---

## 1. Hardware axes covered

- **Machine / chipset:** `q35` (ICH9/PCIe), `pc` (`i440fx`/PIIX4), `hpet=off`, `i8042=off`, `smm=off`, `max-ram-below-4g=3G`
- **CPU models:** `qemu64,+smep,+smap`, `Haswell`, `Skylake-Client`, `EPYC`, `Nehalem` (no AVX/SMEP/SMAP), `Conroe` (no SSE4.1/SSE4.2/AVX/x2APIC/SMEP/SMAP: the SSE2 floor), `-x2apic`, `+x2apic`
- **SMP topology:** `1..8` cores, one socket (`sockets=1,cores=8`), several sockets (`sockets=2,cores=4`, `sockets=2,cores=3`), sparse/hotplug MADT (`cpus=4,sockets=4,cores=2,maxcpus=8`)
- **Memory:** `256M`, `512M`, `1024M`, `2048M`, `3584M` (split at the 3 to 4 GiB PCI hole), `4096M`, `8192M`, `16384M` (16 GiB)
- **UEFI GOP resolutions and modes:** `640x480`, `800x600`, `1024x768`, `1280x800`, `1920x1080`, `2560x1600` (`vgamem_mb=64`, the upper bound of a linear GOP in OVMF `QemuVideoDxe`), `bochs-display,edid=off` (few GOP modes)
- **Storage and protection of foreign disks:** `esp-only`, `esp-virtio`, `esp-nvme-empty`, `esp-nvme-foreign`, `esp-ahci-foreign`, `esp-virtio-foreign` (the SHA-256 of every empty or foreign disk is compared before and after QEMU; one changed byte fails with `hash_ok=0`)
- **Input / USB topologies:** `ps2`, `xhci` (`usb-kbd`), `xhci-kbd-mouse` (mouse on port 1, keyboard on port 2), `xhci-tablet-kbd` (tablet on port 1, keyboard on port 2), `xhci-hub-kbd` (keyboard behind a `usb-hub`), `headless-nokbd` (`i8042=off`, boot without a keyboard)
- **Network:** `-nic none` (offline, soft continue with `NET_NONE`)

---

## 2. Real-PC readiness matrix (`--suite realpc`, `M13`–`M40`, 28 rows)

What every row has to show:
- Boot: `[1 INFO] SiqodOS Phase 13 kernel up`
- Shell and `std.ui`: `SHELL_READY`, `echo mat_ok`, `run desktop_srv` (`CLIENT_RED_OK`, `UI_DESK_FOCUS_NOTEPAD`, `UI_NOTEPAD_READY`, closed by `esc`, `exit 24` -> `rc=49`); in the row behind a hub (`M35`) `SHELL_READY` and a clean monitor `quit` (`rc=0`); in the row without a keyboard (`M36`) the shell finds no input, uses up its polling budget and ends with `exit 80` (`rc=161`), so the `screendump` is taken as soon as `KBD_NONE` appears
- SMP: on one core `SMP_SKIPPED single_cpu`, on several `SMP_NCORE_ATOMIC_OK cpus=<N>`
- Foreign disks (`M23`, `M37`, `M38`): SHA-256 before == after (`hash=1`) and `NVME_RO_PROBE_OK ... gate=none`

| ID | Machine | CPU model | RAM | SMP | GOP (asked / actual) | Storage | Input | Marker expected of this row | State |
|---|---|---|---|---|---|---|---|---|---|
| M13 | `q35` | `Haswell` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | AVX2/SMEP CPU + `std.ui` | **PASS** |
| M14 | `q35` | `Skylake-Client` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | SMEP/SMAP CPU + `std.ui` | **PASS** |
| M15 | `q35` | `EPYC` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | AMD EPYC + `std.ui` | **PASS** |
| M16 | `q35` | `Nehalem` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | no AVX/SMEP/SMAP + `std.ui` | **PASS** |
| M17 | `pc` | `Conroe` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | SSE4/no AVX/SMEP/SMAP + FADT Rev 1 | **PASS** |
| M18 | `q35` | `qemu64,+smep,+smap` | `2048M` | `8` (`1x8x1`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | `SMP_NCORE_ATOMIC_OK cpus=8` | **PASS** |
| M19 | `q35` | `qemu64,+smep,+smap` | `2048M` | `8` (`2x4x1`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | several sockets, 2x4, `cpus=8` | **PASS** |
| M20 | `pc` | `qemu64,+smep,+smap` | `2048M` | `6` (`2x3x1`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | several sockets, 2x3, `cpus=6` (`pc`) | **PASS** |
| M21 | `q35` | `qemu64,+smep,+smap` | `256M` | `1` | `800x600` / `800x600` | `esp-only` | `ps2` | little RAM (`256M`) + `std.ui` | **PASS** |
| M22 | `q35,max-ram-below-4g=3G` | `qemu64,+smep,+smap` | `3584M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | the 3–4 GiB PCI hole (`above4g_pages>0`) | **PASS** |
| M23 | `q35` | `qemu64,+smep,+smap` | `16384M` | `4` | `1280x800` / `1280x800` | `esp-nvme-empty` | `ps2` | 16 GiB RAM + NVMe RO + SHA-256 | **PASS** |
| M24 | `q35,hpet=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `ACPI_HPET_BASE=0x0` + PM timer + `LAPIC_CALIB_OK` | **PASS** |
| M25 | `pc,hpet=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `pc` without HPET + `-rtc clock=vm,driftfix=none` | **PASS** |
| M26 | `q35,i8042=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci` | `I8042_ABSENT_ACPI` + `XHCI_HID_KBD_OK` | **PASS** |
| M27 | `q35` | `qemu64,-x2apic,+smep,+smap` | `1024M` | `4` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `XAPIC_OK` + MMIO LAPIC SMP-4 | **PASS** |
| M28 | `q35` | `qemu64,+x2apic,+smep,+smap` | `1024M` | `4` (`4x2x1,max=8`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | sparse multi-socket MADT `ACPI_MADT_CPUS=4` | **PASS** |
| M29 | `pc,smm=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `pc` with SMM off + FADT Rev 1 | **PASS** |
| M30 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `640x480` / `640x480` | `esp-only` | `ps2` | smallest GOP resolution `640x480` | **PASS** |
| M31 | `q35` | `qemu64,+smep,+smap` | `2048M` | `2` | `2560x1600` / `2560x1600` | `esp-only` | `ps2` | high resolution GOP (`vgamem_mb=64`) | **PASS** |
| M32 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `bochs-display` / `1280x800` | `esp-only` | `ps2` | GPU with few GOP modes (`edid=off`) | **PASS** |
| M33 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci-kbd-mouse` | mouse on port 1, keyboard on port 2 (`XHCI_HID_KBD_OK`) | **PASS** |
| M34 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci-tablet-kbd` | tablet on port 1, keyboard on port 2 (`XHCI_HID_KBD_OK`) | **PASS** |
| M35 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci-hub-kbd` | keyboard behind a USB hub (`XHCI_HID_KBD_OK` + a non-zero `route=`, `hubs=1`) | **PASS** |
| M36 | `q35,i8042=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `headless-nokbd` | `I8042_ABSENT_ACPI` + `[WARN] KBD_NONE` + `SHELL_READY` | **PASS** |
| M37 | `q35` | `qemu64,+smep,+smap` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-virtio-foreign` | `ps2` | foreign GPT VirtIO disk: SHA-256 unchanged | **PASS** |
| M38 | `q35` | `qemu64,+smep,+smap` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-nvme-foreign` | `ps2` | foreign GPT NVMe disk: `NVME_RO_PROBE_OK`, SHA-256 unchanged | **PASS** |
| M39 | `q35,i8042=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci2-kbd2` | Two xHCI controllers, mouse on the first, keyboard on the SECOND: `XHCI_CTRL 2/2` + `XHCI_HID_KBD_OK ... ctrl=2` (no flag file, no PS/2) | **PASS** |
| M40 | `pc` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci2-kbd2` | Same two controllers on a PS/2 machine (FADT rev 1): `ctrl=2` | **PASS** |

> **Limits of QEMU/OVMF (to be exact):**
> - **x2APIC MSR mode (`M28`):** QEMU TCG (without KVM) does not emulate the `x2apic` bit of `CPUID.01H:ECX[21]`; under TCG `M28` verifies a sparse multi-socket MADT with xAPIC SMP-4. The parsing of x2APIC MADT entries and the filtering of invalid broadcast IDs (`0xFF` / `0xFFFFFFFF`) are verified by the unit tests of `os/libs/boot_parse/src/acpi.sq`.
> - **4K (`3840x2160`) linear GOP (`M31`):** the linear GOP table of the Ubuntu 24.04 OVMF 4M (`QemuVideoDxe`) goes up to `2560x1600` (given a `3840x2160` EDID, OVMF falls back to `1280x800`; the kernel boots either way). `M31` verifies the real `2560x1600` mode (16 MiB buffer) with a `screendump` PPM.
> - **ACPI RSDP v0 / no XSDT:** OVMF always produces an ACPI 2.0 RSDP and XSDT; the kernel's `RSDT` fallback (`acpi_live.sq`) and `parse_rsdt` / `parse_rsdp(rev=0)` are verified by the unit tests of `boot_parse`.
> - **Keyboard behind a USB hub (`M35`):** the xHCI driver enumerates hubs (route string, TT information); `M35` verifies that the keyboard behind the hub is bound with `XHCI_HID_KBD_OK ... route=0x<non-zero>` and that `hubs=1` is reported.

---

## 3. Real-PC errors found in the kernel and fixed (G7)

1. **[P0] PS/2 keyboard switched off on an ACPI 1.0 FADT revision 1 (`IAPC_BOOT_ARCH = 0`) (`M17`, `M20`, `M25`, `M29`):**
   - **Cause:** the `IAPC_BOOT_ARCH` field (ACPI 6.5 §5.2.9.3, table 5.9, offset 109) is not defined in FADT revisions 1 and 2 (it reads 0); the text of 6.5 does not state this revision rule, the rule follows ACPICA (`FADT2_REVISION_ID = 3`) and Linux. `pc` (`i440fx` PIIX4) and real PCs with an old BIOS produce FADT revision 1, so `i8042_acpi_allows_probe` saw bit 1 = 0, returned `I8042_ABSENT_ACPI`, and `ui_live` stopped reading the PS/2 keyboard.
   - **Fix:** `boot_parse/src/acpi.sq` (`FadtInfo.fadt_revision`), `hw_model/src/xhci.sq` (`i8042_acpi_allows_probe_rev`), `acpi_live.sq` and `ui_live.sq`: if `fadt_revision >= 3`, bit 1 of `IAPC_BOOT_ARCH` is binding (`q35,i8042=off` still returns `I8042_ABSENT_ACPI` without touching `0x64`); if `fadt_revision < 3`, the probe is made safe by the floating-bus (`0xFF`) guard alone.
2. **[P0] xHCI scanned only one port (`M33`, `M34`):**
   - **Cause:** `xhci_live.sq` probed only the first connected root-hub port and reported `kbd=none` if it was no keyboard; with a mouse (`usb-mouse`) or tablet (`usb-tablet`) on port 1, the `usb-kbd` on port 2 was not found.
   - **Fix:** `xhci_live.sq` scans all connected root-hub ports in order, frees the slot of a device that is no keyboard with `Disable Slot` (TRB 10), reports the number of USB hubs (`bDeviceClass == 9`, `hubs=N`) and binds the `usb-kbd` of a later port.
3. **[P1] Misleading `KBD_PS2_FALLBACK_OK` on a boot without a keyboard (`M36`):**
   - **Cause:** `main.sq` printed `KBD_PS2_FALLBACK_OK` even with `ps2_present == false` and `xhci_kbd_state_pa == 0`.
   - **Fix:** with no PS/2 and no xHCI keyboard bound (no xHCI controller, a probe error, or a controller without a keyboard), `main.sq` now prints `[WARN] KBD_NONE (no PS/2 i8042 and no xHCI HID keyboard detected)`.
4. **[P1] `CPUID(7,0)` read without a guard on old CPUs (`main.sq`), and RSDP v0 without XSDT (`acpi_live.sq`, `boot_parse`):**
   - The check `CPUID(0,0).eax >= 7` was added; `walk_acpi` falls back to the 32-bit `RSDT` with `parse_rsdt` when `rsdp.revision == 0` or `xsdt_addr == 0`; `parse_madt` ignores invalid broadcast APIC IDs (`0xFF` and `0xFFFFFFFF`).

---

## 4. The 12 basic combinations (`--suite 12`, `M01`–`M12`) and the corner cases (`E01`–`E08`)

- `--suite 12` (`M01`–`M12`): the gate subset `M01,M03,M06,M11,M12`, with the xHCI rows (`M06`, `M11`, `M12`) and the PS/2 rows, passes on the current kernel.
- `--suite expanded` (`E01`–`E08`): more corner combinations of little RAM, much RAM, `pc` and `q35`.

---

## 5. Commands to run it again

```sh
# The gate matrix (5 core rows):
bash os/tools/matrix_test.sh --suite 12 --only M01,M03,M06,M11,M12 --work-dir "$(mktemp -d)"

# The real-PC readiness matrix (28 rows: M13..M40):
bash os/tools/matrix_test.sh --suite realpc --work-dir "$(mktemp -d)"

# Single rows or a group (here: USB and foreign disks):
bash os/tools/matrix_test.sh --suite realpc --only M33,M34,M35,M36,M37,M38 --work-dir "$(mktemp -d)"
```

---

## 6. Boot Path of a Real Machine (R64: Console, Screen Choice, Application Processor Start)

`os/tools/bootpath_test.sh` (QEMU+OVMF, one script, scenarios `flood`, `smp_ok`, `smp_nolow`, `gop_vga`, `gop_two`, `gop_virtio`, `gop_ramfb`) covers what the matrix rows cannot vary:

- **Console scrolling (D1).** The console never reads video memory (on a laptop it is write-combined or uncached: a read is a bus round trip, and the old scroll made one read of the whole screen per line past the last row). Text is kept as cells in RAM; a full screen moves up a quarter of the screen at once and is redrawn, writes only. `flood` prints 400 numbered lines on a 640x480 screen: the kernel's cell checksum and the screendump's pixel checksum equal those of the host model `klog.con_model` (`siq test os/libs/klog`).
- **Screen choice (D5).** Every Graphics Output handle is listed (`GOP_CAND`, with why a handle is refused) and one chosen (`GOP_CHOSEN`): a linear framebuffer, not Blt-only, the console-out handle first, else the largest current mode; no mode is set. OVMF lists the card's handle and the console splitter's (the same framebuffer with one card; Blt only with two cards, refused, a real card chosen). Bit-mask modes are read from their masks (`boot_parse.gop`); layouts a ring 3 program cannot pack are refused for ring 3 only.
- **Application processors (D6).** The start-up page is the one `AllocatePages` gave below 0x9F000 (no fixed fallback): `SMP_TRAMP pa=... vector=...`, or `SMP_SKIPPED reason=...` (no page, no CR3 below 4 GiB, the page not a loader-data page of the final memory map, or not mapped to itself, writable and executable in the tables the processors load). The hook `\SQDIR001\SMP.TST` (`N`) takes the page away.
- **Caching of video memory (D8, reading only).** `FB_CACHE ... effective=<WC|UC|...>` reports the MTRR and PAT type of the framebuffer; no register is changed.

Boot to `SHELL_READY` (QEMU TCG, 2 vCPUs, minimum of 3 runs, old console / new console, same compiler, shared host so noise of 0.1 s to 1 s): 800x600 3.51 / 3.50 s, 1920x1080 3.45 / 3.44 s, 2560x1600 3.57 / 3.62 s, virtio-vga 13.75 / 11.94 s. Under TCG a framebuffer read costs no more than a RAM read, so the time hardly moves; the old scroll would have read about 78 MB (800x600, 42 scrolls) and 57 MB (1080p, 7 scrolls) of video memory during that boot, the new console 0. The `GOP_*`, `FB_CACHE` and `SMP_TRAMP` lines are serial only: the desktop screendump tests (phases 14c and 16) look at the screen after the boot log has filled it and are sensitive to how many lines it holds.

---

## 7. Device-policy scenarios (`os/tools/devpolicy_test.sh`)

These need ESP flag files, which the shipped image never contains, so they run from a copy of the staged ESP tree served as a FAT drive. Every attached foreign disk is hashed before and after.

| ID | Machine | Flag files | What it proves |
|---|---|---|---|
| S1 | `q35` + foreign NVMe, AHCI (`ide.1`) and virtio-blk disks | `NOSTOR.ON` | `STORAGE_SKIPPED reason=NOSTOR.ON`, no `NVME_*`/`AHCI_*` probe marker, shell works from the ESP, disks byte-identical, and QEMU's own trace (NVMe MMIO, AHCI MMIO, virtio status writes, PCI config writes to those devices) shows **zero** accesses after the kernel banner |
| S2 | same disks | none (control) | probes run (`NVME_RO_PROBE_OK`, `AHCI_RO_PROBE_OK`), the trace shows accesses after the banner (so S1's zero means something), disks byte-identical |
| S3 | as S1, then `shutdown` | `NOSTOR.ON` | the power-off path touches no storage either (`POWER_FLUSH virtio=none`), trace still clean |
| K1 | `q35,i8042=off`, two xHCI (mouse on 1, keyboard on 2) | none | keyboard found on controller 2 (`XHCI_CTRL 1/2`, `2/2`, `ctrl=2`), typed commands arrive through it |
| K2 | as K1, then `shutdown` | none | power-off quiesce halts and resets the controller that owns the keyboard and clears its bus mastering (`POWER_XHCI halted=1 reset=1 inte=0 bm_off=1`) |
| K3 | `q35,i8042=off`, one xHCI keyboard | `XHCI.TST` | automatic decision on silicon-like behaviour: `KBD_POLICY ps2=0 xhci=auto live_by_policy=1 why=fadt_no_i8042`, keyboard works without `XHCI.ON` |
| K4 | `q35` (PS/2), xHCI keyboard | `XHCI.TST` | PS/2 machine unchanged: `live_by_policy=0 why=ps2_present`, `XHCI_RO_PROBE_OK`, `KBD_PS2_FALLBACK_OK` |
| K5 | `q35,i8042=off`, xHCI keyboard | `XHCI.OFF` | forced off even for the QEMU model: `xhci=off`, `XHCI_RO_PROBE_OK`, `KBD_NONE`, boot continues |
| K6 | `q35` (PS/2), xHCI keyboard | `XHCI.ON`, `XHCI.OFF` | `XHCI.OFF` wins (`why=xhci_off_wins`), typing through PS/2 |
| K7 | `q35` (PS/2), xHCI keyboard | `XHCI.TST`, `XHCI.ON` | forced on: `xhci=on live_by_policy=1`, `XHCI_HID_KBD_OK` |
| A1 | `q35` + `-device amd-iommu` | none | `IVRS_PRESENT units>=1 parse=ok ... policy=unchanged`, boot unaffected |

```sh
bash os/tools/devpolicy_test.sh                       # all scenarios (builds the staged ESP tree itself)
bash os/tools/devpolicy_test.sh --only S1,S2          # storage skip and its control
```

The decision table of the keyboard path itself (every combination of FADT revision/bit, PS/2 probe result, flag files, controller vendor) is covered by host tests in `os/libs/hw_model/src/dev_policy.sq`; QEMU can only reach the silicon branch through `XHCI.TST`.
