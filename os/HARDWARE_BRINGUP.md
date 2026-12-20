# SiqodOS First Real-PC Hardware Bring-Up Guide

This guide walks through preparing, verifying, and booting SiqodOS on a real x86-64 UEFI PC for the very first time using a **file-copy FAT32 USB workflow** (no raw disk-imaging tools).

---

## 1. Mandatory Safety Rules (Read Before Starting)

1. **For the first real-PC boot, keep the kernel away from every storage controller: put the file `\SQDIR001\NOSTOR.ON` on the stick (Section 4.2), and where the firmware allows it also disable or disconnect the internal drives.**
   - **Most laptops cannot switch the internal M.2/SATA drive off in UEFI Setup.** For them `NOSTOR.ON` is the safeguard: with it the kernel reads and writes no register of any NVMe, AHCI or virtio-blk controller, does not reset it and does not enable bus mastering on it (the log says `STORAGE_SKIPPED reason=NOSTOR.ON`), and the OS runs from the stick only. PCI configuration space is still read (the `pci:` lines), which touches no controller.
   - Where it is possible, unplug internal NVMe/SATA drives or disable their M.2/SATA ports in UEFI Setup for your first real-PC test as well.
   - Even though SiqodOS probes NVMe, AHCI, and xHCI strictly **read-only** by default, physical isolation guarantees zero risk to your host operating system or personal data.
2. **Understand the disk-write and ESP marker-file gates (current `origin/main`).**
   - **`\SQDIR001\WRITE.OK` and model-string gates have been REMOVED.** The kernel no longer reads `WRITE.OK` and no longer guesses QEMU vs. real hardware from drive model strings.
   - Disk writes and formatting are now controlled **exclusively** by **`PartitionGate`** (`os/libs/hw_model/src/partition_gate.sq`). It approves a write window **only** when:
     - The disk has a valid GPT (protective MBR `0xEE` with entries 1..3 unused, matching header and entry-array CRC-32, valid geometry), contains **exactly one** dedicated SiqodOS CASFS partition (`SIQODOSCASFSPART`), and every other non-empty partition is an EFI System Partition (`C12A7328-F81F-11D2-BA4B-00A0C93EC93B`) with no overlap — so any disk carrying Windows, Linux, macOS, unknown data, or ESP-only layout is **never approved** (`gate=none`); **or**
     - It is a raw SiqodOS tool image (`mkdisk.sh`) whose sector 32 starts with `SQDIR001` (window restricted to sectors `0..31` only).
   - `fs_open_disk` (`os/kernel/src/phase6_ipc.sq`) calls `partition_gate.may_format(e, true)` and formats `cas_fs` **only** when the gate approves the window **and** the mount error starts with `nofs:` (never on `io:`, `corrupt:`, `dead:`, or any other error). If the gate refuses a disk, writes stay in RAM (`NO_DISK_WINDOW`) and `fs_flush_disk` refuses to touch the disk.
   - **ESP marker files status:**

| Marker File (`\SQDIR001\...`) | Status in `origin/main` | Why / Effect |
|---|---|---|
| `WRITE.OK` | **REMOVED** (not read) | Replaced by `PartitionGate` structural GPT/GUID & `SQDIR001` verification. Do not create it anyway. |
| `NOSTOR.ON` | **READ** (`dev_policy_live.sq`) | Present = no NVMe, AHCI or virtio-blk controller is touched at all (`STORAGE_SKIPPED reason=NOSTOR.ON`); the OS runs from the ESP only. Absent = the read-only storage probes run as before. **Put it on the stick for the first real-PC boot** (also accepted as `NOSTOR.ON.txt`, which is what a file manager that hides extensions makes). |
| `XHCI.ON` | **STILL EXISTS** | Force-enable the live xHCI keyboard path (`USBLEGSUP` handoff, controller reset, HID boot keyboard). Without any flag the path is enabled **automatically only when the machine cannot have a PS/2 keyboard** (FADT revision 3+ says no 8042, or the 8042 probe finds no controller); a machine with a PS/2 controller keeps the read-only probe (`XHCI_RO_PROBE_OK ... bm=restored`), which leaves the BIOS USB keyboard emulation alone. The decision is logged as `KBD_POLICY ps2=.. xhci=auto\|on\|off ... why=..`. |
| `XHCI.OFF` | **READ** | Force-disable the live xHCI path, also for the QEMU model; wins over `XHCI.ON`. Use it if the automatic path misbehaves on a PS/2-less machine (the keyboard is then missing: `KBD_NONE`). Also accepted as `XHCI.OFF.txt`. |
| `XHCI.TST` | test hook | Makes the QEMU xHCI model behave like real silicon so the automatic decision can be tested (`os/tools/devpolicy_test.sh`). Never put it on a real stick. |
| `BOOTLOG.OFF` | **READ** (`crash_live.sq`) | Present = the kernel writes nothing to the ESP before ExitBootServices (no `\SQDIR001\BOOTLOG.TXT`; `ESP_BOOTLOG_STATUS .. off=BOOTLOG.OFF`). Absent = five stage lines are appended to `BOOTLOG.TXT` (64 KiB, wrapping) on the volume the kernel was loaded from. The QEMU harness sets it: the emulation of a `fat:rw:` directory damages other files of the directory when the guest creates one. |
| `GPU.ON` | **READ** (`main.sq`, `gpu_live.sq`) | Use a VirtIO-GPU 2D display (QEMU and virtual machines; there is no driver for a real graphics chip) even when the firmware also offers a GOP framebuffer. Without the flag the GOP stays the display and VirtIO-GPU is used only when there is no GOP. A panic is flushed to this display by `gpu_panic_flush_nopanic`. |
| `RECOVERY.ON` | **READ** (`recovery_live.sq`) | Boot into recovery mode (`RECOVERY_MODE_ACTIVE reason=flag_file`): only `recovery.elf` runs, with the console, input, power, read-only file and recovery capabilities (`fsck`, `scrub [--repair]`, `snapshots`, `rollback <name>`, `export`). The A/B stub starts the same mode by itself when both kernel slots are bad (`\EFI\Siqod\RECOVERY.EFI`, load option `RECOVERY`). |
| `STRICT.ON` | **STILL EXISTS** (`main.sq:2242`) | Absent = soft-fail warnings for missing VirtIO-net (`NET_NONE`), partial SMP (`SMP_PARTIAL`), or timer IRQ timeout (`SCHED_SKIPPED`). Present = hard `qemu_exit` failure on those conditions. **Keep absent for first boot.** |
   - **The kernel is started by a launcher (A/B slots, I1).** `\EFI\BOOT\BOOTX64.EFI` is a small stub; the kernel image is `\EFI\Siqod\SLOT_A.EFI` and `SLOT_B.EFI`, `\EFI\Siqod\RECOVERY.EFI` is the same image for recovery mode, and `\EFI\Siqod\BOOTSTATE` (256 bytes, two CRC-protected copies) holds the active slot and the tries left. The stub writes BOOTSTATE only on a boot that is not yet confirmed good (the kernel confirms at `SHELL_READY`); a confirmed boot writes nothing. Copy all four files. On a stick made by hand, `os/tools/make_esp_image.sh --stage-dir` stages the whole tree. An unconfirmed boot also writes one UEFI NV variable (`SiqodBootConfirm`, written by the kernel at `SHELL_READY`, read and deleted by the stub at the next boot): a few bytes of firmware NVRAM on the test machine, nothing else outside the files above. The first chain start on a real PC is one more thing that can go wrong: if the stub does not start the kernel, `SLOT_*` lines on the screen and on COM1 say why, and a machine that must be tested the old way can use a single `\EFI\BOOT\BOOTX64.EFI` that is the kernel image itself (`install.sq --single-image` and `make_esp_image.ps1` write that layout).
3. **NEVER use raw block-device writers (no Rufus, no Etcher, no `dd`, no `diskpart`).**
   - Modern UEFI firmware boots directly from a normal FAT32 USB drive containing `\EFI\BOOT\BOOTX64.EFI`.
   - The file-copy method eliminates the risk of overwriting the wrong physical disk.
4. **Always verify the generated ESP image in QEMU+OVMF first.**
   - Do not take a build to real hardware until `os/tools/verify_esp_image.sh` passes cleanly.

---

## 2. Build and Verify the ESP Image Locally

The image builders produce a local `.img` file, a file manifest (`.files.txt`), and a SHA-256 checksum (`.sha256`). They **never** write to physical devices or removable drives.

### Option A: Windows (PowerShell)

Run from the repository root to generate the FAT32 ESP image and a local staging folder of files to copy:

```powershell
.\os\tools\make_esp_image.ps1 -OutImg .\build\siqodos-esp.img -StageDir .\build\esp_files
```

This PowerShell builder makes the single image layout only: `\EFI\BOOT\BOOTX64.EFI` is the kernel itself, with no launcher stub, no `SLOT_*.EFI`, no `BOOTSTATE`, no `RECOVERY.EFI` and no `recovery.elf`. Use it for a first test where the chain start of the A/B layout is not wanted; the A/B layout (and the recovery image) comes from Option B or from `install.sq --stub`.

### Option B: WSL / Linux (Bash)

Run from the repository root:

```sh
bash os/tools/make_esp_image.sh ./build/siqodos-esp.img --stage-dir ./build/esp_files
```

### Expected Local Outputs

- `./build/siqodos-esp.img` — Reproducible 36 MiB GPT disk image with a single 33 MiB FAT32 ESP partition.
- `./build/siqodos-esp.img.sha256` — SHA-256 digest of the `.img` file.
- `./build/siqodos-esp.img.files.txt` — Complete list of every file inside the ESP (`\EFI\BOOT\BOOTX64.EFI` and 19 Ring 3 ELF64 programs in `\SQDIR001\`) with byte sizes and SHA-256 digests.
- `./build/esp_files/` — Plain directory tree (`EFI\BOOT\BOOTX64.EFI` and `SQDIR001\*.elf`) ready for manual file copy to a FAT32 USB drive.

### Verify the Image in QEMU+OVMF (WSL)

Before touching a USB drive, verify the `.img` file in QEMU+OVMF:

```sh
bash os/tools/verify_esp_image.sh ./build/siqodos-esp.img
```

Confirm the script prints `PASS: SiqodOS ESP image verified cleanly under QEMU+OVMF!`, confirming:
- OVMF boots `\EFI\BOOT\BOOTX64.EFI` from the FAT32 ESP image without a VirtIO-blk data disk.
- The kernel preloads `\SQDIR001\*.elf` (`ESP_ELF_LOAD_OK`), reaches `SHELL_READY`, and verifies ESP-preloaded `desktop_srv` starts (`CLIENT_RED_OK`, `UI_DESK_FOCUS_NOTEPAD`). Full interactive Phase 15 notepad typing/PPM verification lives in `os/tools/phase15_test.sh`.
- Protected NVMe and AHCI disks stay untouched by `PartitionGate` (`NVME_RO_PROBE_OK` and `AHCI_RO_PROBE_OK` with `gate=none` and `bm=restored`, no `NVME_CASFS_OK`, `NVME_SENTINEL_INTACT_OK`).
- The top-right GOP Stage Banner renders (`STAGE_BANNER_PPM_OK`).

---

## 3. Wrong-Drive Prevention Checklist

Complete every item **before** formatting or copying files to a USB flash drive:

- [ ] Use a dedicated, spare USB flash drive (2 GB to 32 GB recommended; drives >32 GB may require exFAT in Windows UI, which UEFI does not universally boot).
- [ ] Unplug all other external USB drives, backup disks, and SD cards from the PC.
- [ ] Open File Explorer (or your OS file manager) **before** inserting the USB drive and note every existing drive letter (for example, `C:` and `D:`).
- [ ] Plug in the spare USB drive and confirm exactly **one** new drive letter appears (for example, `E:`).
- [ ] Check the drive's **total capacity** and **volume label** in Properties — confirm it matches your small USB stick (e.g., 8 GB / 16 GB / 32 GB) and is **not** an internal SSD/HDD.
- [ ] Open the USB drive and confirm it contains **no important files** (or back them up elsewhere first).
- [ ] Never open `diskpart`, never select a raw `PhysicalDrive`, and never run block-level write commands.

---

## 4. Prepare the USB Drive (File-Copy Method, Not Rufus)

### Step 4.1: Format the Empty USB Drive as FAT32

- **On Windows (Graphical Format Dialog):**
  1. Open **File Explorer** → **This PC**.
  2. Right-click **only** the verified USB drive letter (from Section 3) and click **Format...**.
  3. Set:
     - **File system:** `FAT32`
     - **Allocation unit size:** `Default allocation size`
     - **Volume label:** `SIQODOS` (optional, 11 characters max)
     - **Quick Format:** Checked
  4. Re-verify the drive letter and capacity at the top of the dialog, then click **Start**.
- **On Linux / macOS:**
  - Use the graphical **Disks** (GNOME Disks) or **Disk Utility** application to format the verified USB partition as **FAT32 (MS-DOS FAT)** with a single partition.

### Step 4.2: Copy `BOOTX64.EFI` and `\SQDIR001\*.elf`

1. Open your local staging folder (`.\build\esp_files\`) generated in Section 2.
2. Copy both top-level folders (`EFI` and `SQDIR001`) into the **root** of the FAT32 USB drive using standard File Explorer drag-and-drop (or Copy/Paste).
3. Verify the USB drive contains this exact directory structure:
   ```text
   <USB_ROOT>\
     EFI\
       BOOT\
         BOOTX64.EFI
     SQDIR001\
       init.elf
       shell.elf
       ls.elf
       cat.elf
       echo.elf
       wc.elf
       grep.elf
       ping.elf
       dns.elf
       tcp.elf
       sec_bad.elf
       hello.elf
       sec_nocap.elf
       sec_ro.elf
       ui_demo.elf
       display_srv.elf
       win_client.elf
       desktop_srv.elf
       desktop_cli.elf
   ```
4. **Create the storage-skip marker for the first real-PC boot** (an empty file; in PowerShell, with `E:` replaced by the verified USB drive letter, so that hidden file extensions cannot turn it into `NOSTOR.ON.txt`):
   ```powershell
   New-Item -ItemType File E:\SQDIR001\NOSTOR.ON
   ```
   It is not part of the generated image (the image never carries a flag file); you add it on the stick yourself.
5. **Safety check:** Confirm that **NONE** of the following marker files exist inside `<USB_ROOT>\SQDIR001\`:
   - `XHCI.ON` (**keep absent** for the first boot; the keyboard path is chosen automatically, see the table above)
   - `STRICT.ON` (**MUST BE ABSENT** — still checked in `main.sq:2242`; allows offline boot without VirtIO-net)
   - `WRITE.OK` (**removed from kernel** — no longer read; `PartitionGate` governs all disk writes, keep absent anyway)
6. **Integrity check:** Compare the SHA-256 of `<USB_ROOT>\EFI\BOOT\BOOTX64.EFI` against the `\EFI\BOOT\BOOTX64.EFI` line in `.\build\siqodos-esp.img.files.txt` (on Windows PowerShell, `Get-FileHash <USB_ROOT>\EFI\BOOT\BOOTX64.EFI -Algorithm SHA256`).
7. Use **Safely Remove Hardware and Eject Media** before unplugging the USB drive.

---

## 5. BIOS / UEFI Pre-Flight Setup and Booting from USB

1. Power on the target PC and enter **UEFI Setup** (typically `F2`, `Del`, `F10`, or `Esc`).
2. Configure these settings:
   - **Internal NVMe / SATA Drives:** **DISABLED** in UEFI Setup or physically unplugged where that is possible; on a laptop that cannot do either, `NOSTOR.ON` (Section 4.2) keeps the kernel off the drive. **Do not change the SATA mode (AHCI / RAID / Intel RST / VMD).**
   - **Secure Boot:** **OFF / Disabled** (SiqodOS `BOOTX64.EFI` is unsigned).
   - **CSM / Legacy Boot:** **OFF / Disabled** (pure 64-bit UEFI mode).
   - **Fast Boot:** **OFF / Disabled** (ensures reliable USB detection and boot-menu access).
   - **USB Legacy Keyboard Emulation:** Leave at default (read-only xHCI probe preserves BIOS SMM keyboard emulation).
3. **Photograph** the UEFI Setup pages showing:
   - Internal drives disabled/absent
   - Secure Boot disabled
   - Boot mode set to UEFI
4. Save settings and reboot into the **UEFI One-Time Boot Menu** (typically `F12`, `F11`, `F8`, or `Esc`).
5. Plug in the SiqodOS FAT32 USB drive (prefer a direct motherboard USB 2.0 or USB 3.0 port; avoid external hubs).
6. Select the **UEFI** entry for your USB drive (for example, `UEFI: SanDisk ...` or `UEFI: Generic Flash Disk`).

---

## 6. What Should Appear on Screen and Serial Port

### Exact Version / Signature Lines (Current `origin/main`)

- **Pre-exit UEFI text banner** (briefly shown on screen before `ExitBootServices`, `main.sq:2239`):
  ```text
  [0 UEFI] SiqodOS Phase 13 pre-exit: loading ESP ELFs & reserving <0x9F000 trampoline + <4G CR3
  ```
- **Kernel up / signature line** (printed to **both** GOP framebuffer and COM1 serial, `main.sq:2264`):
  ```text
  [1 INFO] SiqodOS Phase 13 kernel up (RO probes + early IDT + <4G SMP + cap-checked)
  ```

### Expected Boot Progression (Screen + COM1 `115200 8N1`)

After `ExitBootServices`, the screen clears to the SiqodOS framebuffer console and a fixed, non-scrolling **Stage Banner** appears in the **top-right corner** advancing through 10 stages. The console never reads video memory: when the text reaches the bottom it moves up by a quarter of the screen at once and the screen is drawn again from a copy of the text kept in RAM (so a burst of log lines does not crawl on a write-combined or uncached framebuffer):

| Stage Banner | Active Subsystem | Expected Result on Screen / Serial |
|---|---|---|
| `STAGE 01/10 EARLY_IDT` | Early IDT and GOP console init | `[1 INFO] SiqodOS Phase 13 kernel up (RO probes + early IDT + <4G SMP + cap-checked)`, then, on the serial port only (the screen has a fixed number of lines and the desktop checks count on them), one `GOP_CAND` line per Graphics Output handle the firmware has (mode, stride, pixel format, why a handle is unusable), `GOP_CHOSEN idx=a/b ...` (which one the console draws on: a linear framebuffer, the console-out handle first, else the largest current mode; no mode is ever set), `FB_CACHE ... effective=WC` (or `UC`: video memory that is uncached is slow to write) |
| `STAGE 02/10 PCI_ENUM` | PCI bus 0..255 enumeration | `pci:` lines listing host bridge, GPU, xHCI, NIC |
| `STAGE 03/10 ACPI_WALK` | RSDP/XSDT/MADT/FADT/HPET/MCFG/DMAR | `ACPI_MADT_CPUS=...`, `ECAM_OK vid_did=0x...`, `MEM_SUMMARY ...` |
| `STAGE 04/10 NVME_PROBE` | Read-only NVMe probe (`PartitionGate`) | `STORAGE_SKIPPED reason=NOSTOR.ON` with the marker file (nothing is touched); skipped if internal NVMe is disabled; or `NVME_RO_PROBE_OK ... gate=none bm=restored` |
| `STAGE 05/10 AHCI_PROBE` | Read-only AHCI probe (`PartitionGate`) | Skipped with `NOSTOR.ON` or if internal SATA is disabled, or `AHCI_RO_PROBE_OK ... s64a=1 bm=restored` (`[WARN] AHCI_S64A_REFUSED` = a controller limited to 32-bit DMA was left alone) |
| `STAGE 06/10 XHCI_PROBE` | i8042 probe, keyboard-path policy, every xHCI controller | `KBD_POLICY ps2=.. xhci=auto\|on\|off ... why=..`, then per controller `XHCI_CTRL n/m bdf=bb:dd.f vid=vvvv` followed by `XHCI_RO_PROBE_OK vid=0x... bar0=0x... bm=restored` or, for the controller that owns a keyboard, `XHCI_HID_KBD_OK ... bm=live_kbd ctrl=n`; then `KBD_PS2_FALLBACK_OK` or `[WARN] KBD_NONE` |
| `STAGE 07/10 APIC_CALIB` | x2APIC/xAPIC + LAPIC timer calibration | `LAPIC_CALIB_OK ticks_per_ms=...` |
| `STAGE 08/10 NET_PROBE` | VirtIO-net probe | `RNG_ENTROPY_OK`, then `[WARN] NET_NONE (no VirtIO-net found; continuing offline)` (expected on real PC) |
| `STAGE 09/10 SMP_TEST` | `<0x9F000` trampoline + `<4G` CR3 SMP | `SMP_TRAMP pa=0x... vector=0x...` (serial only; a page the firmware gave below 0x9F000; there is no fixed fallback), then `SMP_NCORE_ATOMIC_OK cpus=...` (plus `SMP_4CORE_ATOMIC_OK` when `cpus<=16`), or `[WARN] SMP_PARTIAL`; `[WARN] SMP_SKIPPED reason=...` (`no_low_page`, `no_low_cr3`, `not_loader_data`, `tramp_nx`, ...) when the other processors are left parked on purpose |
| `STAGE 10/10 USER_ENTRY` | Scheduler check + Ring 3 `init` & `shell` | `SCHED_QOS_AGING_OK`, then `SHELL_READY` |

### Interactive Checks at `SHELL_READY`

1. Type `echo hello_pc` and press Enter — verify `hello_pc` prints on screen (and COM1).
2. Type `ls` and press Enter — verify the shell responds without faulting.
3. Optional Phase 15 desktop check: type `run desktop_srv` and press Enter.
   - Expected **screen**: top trusted bar (blue open badge, green focused badge), notepad window on the left, red window on the right. Press `Tab`, type `hi`, then press `Esc` to close and return to `SHELL_READY`.
   - Expected **serial markers** (`UI_DESK` / `UI_NOTEPAD`):
     - `UI_NOTEPAD_NOCAP_OK`
     - `UI_NOTEPAD_BG_EACCES_OK`
     - `UI_DESK_FOCUS_NOTEPAD`
     - `UI_NOTEPAD_READY`
     - `UI_NOTEPAD_TEXT=hi`
     - `changed=true`
     - `UI_DESK_RO_ENFORCED_OK`
     - `UI_BAND_INERT_OK`
     - `UI_DESK_OK windows=2`
4. Wait 5 minutes without rebooting if possible to confirm UEFI watchdog disarm (`uefi.set_watchdog(0)`).
5. Power control (R65): type `reboot` (or `shutdown`) and press Enter. The kernel flushes the virtio-blk cache if one exists, stops the other CPUs and logs `POWER_REQUEST`, `POWER_FLUSH`, `POWER_CPUS_STOPPED`. `reboot` logs `REBOOT_METHOD=<acpi_reset_reg|i8042|cf9|triple_fault>` for each method it tries, in that order (the ACPI FADT reset register first, only if the FADT sets RESET_REG_SUP; the keyboard-controller pulse only if an i8042 exists; port 0xCF9; a triple fault last). `shutdown` enters ACPI S5 using the sleep types read from the DSDT `\_S5` package and logs `POWEROFF_S5_OK` just before the write; if the DSDT has no readable `\_S5` (`POWER_PLAN s5=unknown(...)` at boot) it logs `POWEROFF_S5_UNKNOWN`, prints `POWEROFF_HALT it is now safe to turn off the power` and halts, so hold the power button. The AML methods `_PTS` and `_GTS` are not run (there is no AML interpreter). Photograph the last lines if the machine does not go down.

### If Something Goes Wrong — What to Photograph

- **Red `FAULT #XX STG=0x...` box:** An early CPU exception occurred after `ExitBootServices` (`fb_draw_fault_nopanic` in `fb_console.sq`). Photograph the **entire red box** straight-on and in focus — vector `#XX`, stage `STG=0x...`, `RIP`, `CR2`, and `ERR` hex values are all needed for triage.
- **Stuck / frozen boot:** Photograph the **full monitor** so both the **top-right Stage Banner** (`STAGE XX/10 ...`) and the **last 5–10 log lines** on the console are clearly legible.
- **Garbled or skewed display / wrong resolution:** Photograph the entire screen edge-to-edge (shows GOP framebuffer width/height/stride behavior).
- **`SHELL_READY` is shown but typing does nothing, and the `KBD_POLICY` line says `ps2=1`:** the machine has a PS/2 controller (real, or emulated by the firmware through SMM), so the xHCI path stayed read-only, and the firmware may stop emulating PS/2 once the kernel runs. Power off, put an empty `\SQDIR001\XHCI.ON` on the stick (a second boot, one change) and boot again; a USB keyboard on a root port is then driven directly (`XHCI_HID_KBD_OK`).
- **Black screen or immediate reboot (<2 seconds):** Note exact elapsed seconds and photograph any brief `[0 UEFI]` text or firmware error message; try another video output (HDMI vs DisplayPort vs internal laptop panel) or another direct USB port.

---

## 7. Photos and Serial Logs to Collect

To make the first bring-up maximally useful for debugging and driver work, collect the following artifacts:

### Screen Photos (Hold Camera Flat, Full Monitor in Frame)

1. **UEFI Setup photo(s):** Showing Secure Boot OFF, CSM OFF, and internal drives disabled/unplugged.
2. **Photo 1 — Early boot:** First kernel lines (`[0 UEFI]` or `[1 INFO] SiqodOS Phase 13 kernel up...`).
3. **Photo 2 — Mid boot (~10 seconds):** Showing PCI/ACPI/probe lines and the top-right Stage Banner.
4. **Photo 3 — Final screen:** Either `SHELL_READY` (plus `echo hello_pc` output) or the exact hang / red `FAULT` screen, including the top-right Stage Banner.

### Serial Log (If Hardware COM1 Is Available)

SiqodOS mirrors all kernel logs to standard PC **COM1 (`0x3F8`)** at **`115200` baud, `8N1` (8 data bits, no parity, 1 stop bit), no flow control**.
- If your motherboard has a 9-pin COM1 header or rear RS-232 port, connect a USB-to-RS232/TTL adapter to a second PC and record the entire boot output from power-on to `SHELL_READY` into a plain `.log` file.
- If the PC has no COM1 port (common on modern laptops), the screen photos above are sufficient because `log_both()` mirrors diagnostics to the GOP framebuffer.

### Pre-Boot Hardware Inventory (From Host OS Before Disabling Drives)

Save a short text note with:
- PC/Motherboard vendor, model, and BIOS/UEFI version
- CPU model, logical core count, and total RAM (note if >4 GiB)
- PCI Vendor:Device IDs (`vvvv:dddd`) for Storage, USB xHCI, and Ethernet/Wi-Fi NIC

---

## 8. Proposal: First-Boot Telemetry Signature Line (Kernel Code Unchanged)

> **Status: Proposal only.** No kernel source files have been modified. This section specifies a single structured signature line that the kernel can print to **both the GOP framebuffer and COM1** immediately after `com1_init()` and `fb_console.fb_init()` (and optionally summarize in the `[0 UEFI]` pre-exit banner).

### Proposed Format

A single, fixed-prefix, key-value line designed to be both machine-greppable in serial logs and easy to read from a smartphone photo of the monitor:

```text
[TELEM] SIQODOS_TELEM v1 phase=15 commit=<git8> dirty=<0|1> arch=x86_64 fb=<W>x<H>@<stride> cpus=<madt> above4g_pages=<n> write_gate=<CLOSED|OPEN> xhci=<RO|OPT_IN> strict=<0|1>
```

### Concrete Example

```text
[TELEM] SIQODOS_TELEM v1 phase=15 commit=403377be dirty=0 arch=x86_64 fb=1024x768@1024 cpus=8 above4g_pages=524288 write_gate=CLOSED xhci=RO strict=0
```

### Field Definitions and Rationale

| Field | Source in Kernel | Why It Matters on First Real-PC Boot |
|---|---|---|
| `SIQODOS_TELEM v1` | Constant schema tag | Stable, greppable anchor for QEMU harnesses and log parsers. |
| `phase=<N>` | Build-time constant | Identifies the OS milestone printed in the photo. |
| `commit=<git8>` | Build-time short SHA (or `unknown`) | Ties a hardware photo/serial log unambiguously to an exact source commit. |
| `dirty=<0\|1>` | Build-time git cleanliness flag | Flags whether uncommitted local changes were present when `BOOTX64.EFI` was built. |
| `arch=x86_64` | Target architecture | Distinguishes architecture in multi-target logs. |
| `fb=<W>x<H>@<stride>` | `bi.fb` from UEFI GOP | Immediately exposes non-standard scanline stride or high-DPI resolutions if console text looks skewed. |
| `cpus=<madt>` | `acpi_sum.cpu_count` | Compares firmware MADT CPU count against physical cores before SMP starts. |
| `above4g_pages=<n>` | UEFI memory map summary | Confirms whether >4 GiB RAM paths (`<4G` CR3 and `<0x9F000` trampoline) were exercised. |
| `write_gate=<CLOSED\|OPEN>` | `PartitionGate` (`gate=none` vs active CASFS window) | Provides visible, auditable proof on screen and serial that no disk window is approved. |
| `xhci=<RO\|OPT_IN>` | `flag_xhci_on` (`\SQDIR001\XHCI.ON`) | Confirms whether xHCI ran in safe read-only mode or live handoff mode. |
| `strict=<0\|1>` | `flag_strict` (`\SQDIR001\STRICT.ON`) | Confirms whether soft-fail mode is active for real hardware without VirtIO-net. |

### Suggested Emission Point (For Future Kernel PR)

- Print the `[TELEM]` line via `log_both(fb_state, ...)` right after `ACPI_WALK` + `MEM_SUMMARY` (when `fb`, `cpus`, `above4g_pages`, and the three ESP flags are all known), **before** `STAGE 04/10 NVME_PROBE`, so the telemetry signature is already visible on screen even if a storage probe stalls on unfamiliar silicon.
