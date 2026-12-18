# SiqodOS Real-Hardware & VM Bring-Up Checklist

> **STOP. Read this first.** Phase 11 was proven only under QEMU. On a real PC the NVMe probe writes sectors 0..31 of the first NVMe drive (this destroys a real partition table), the AHCI probe only skips disks whose first sector ends with 55 AA, and a missing virtio network card ends the boot before the shell. **Do not boot this image on any machine that holds data you care about, with any internal disk attached.** Use a machine with no internal disk, or remove every other drive, until the "no destructive default" fix (read-only probing by default) has landed and this notice is removed.


Run these steps **only after** `bash os/tools/phase11_test.sh` passes under QEMU+OVMF.
Do **not** write any image to a system disk; always double-check target device size and model before writing.

---

## 1. First Real x86-64 PC (UEFI, 2015+ Intel or AMD)

1. **Build the reproducible GPT image (in WSL Ubuntu):**
   ```sh
   bash os/tools/mkimage.sh siqodos.img
   ```
   Confirm `mkimage.sh` reports both Partition 1 (`FAT32 ESP` with `\EFI\BOOT\BOOTX64.EFI` and `\SQDIR001\*.elf`) and Partition 2 (`cas_fs` + `SQDIR001`). Do not convert unless testing a VM below.
2. **Identify the spare USB stick and write the raw image:**
   - **Windows:** Check disk number and exact size in Disk Management or PowerShell `Get-Disk`. Unplug any other USB drives. Write `siqodos.img` with Rufus (**DD Image** mode) or Win32DiskImager.
   - **Linux:** Verify with `lsblk -o NAME,SIZE,MODEL,TRAN` (target `/dev/sdX`, **no partition number**), unmount partitions, and run:
     ```sh
     sudo umount /dev/sdX* 2>/dev/null || true
     sudo dd if=siqodos.img of=/dev/sdX bs=4M status=progress conv=fsync
     sync
     ```
3. **Configure UEFI firmware on the test PC:**
   - Disable **Secure Boot** (image is unsigned; Secure Boot refusal is expected and verified separately).
   - Disable **CSM / Legacy Boot** (pure UEFI 64-bit mode).
   - Open the one-time boot menu (`F12`, `F8`, `F9`, or `Esc`) and select `UEFI: <USB stick name>`.
4. **Record initial boot observations (take a photo of the screen):**
   - Does the firmware splash hand off to the dark slate 8×16 SiqodOS GOP console?
   - What is the **last visible line** on screen (e.g. `ACPI_MADT_CPUS=...`, `SMP_OK`, `ESP_ELF_LOAD_OK`, `SHELL_READY`)?
   - Does the machine reach `SHELL_READY`, hang, or reboot (triple fault)?
   - Note the native GOP resolution printed/observed.
5. **If the screen stays black after the first line:**
   - Retry on another display output (HDMI vs DisplayPort vs internal laptop panel) and record which output works.
6. **Record target hardware inventory (from Windows Device Manager or Linux `lspci -nn`):**
   - Machine maker, model, and BIOS/UEFI version.
   - CPU model and physical/logical core count.
   - Storage controller (NVMe vs SATA/AHCI PCI IDs).
   - NIC chip (e.g. Intel I219/I225/82574 vs Realtek RTL8111/8125).
   - Keyboard attachment (internal PS/2 i8042 vs USB HID) and xHCI controller name.
7. **Verify SMP & input on silicon:**
   - Compare `ACPI_MADT_CPUS=<N>` and the SMP online count against the CPU's real core count.
   - Type `echo merhaba` and `ls` on the keyboard and confirm output appears on the GOP console.
8. **Optional xHCI DbC:**
   - Only if serial/GOP debugging is insufficient and a second PC + USB 3 A-to-A debug cable + DbC-capable chipset are available; otherwise rely on the GOP console and COM1 header.

---

## 2. Virtual Machine Platforms (Fresh VM: 2–4 CPUs, 1–4 GiB RAM, UEFI, Secure Boot OFF)

- **Proxmox / KVM (`virt-manager` / `qm`):**
  - Machine `q35`, OVMF UEFI, default **modern** `virtio-blk` and `virtio-net` (tests R35-a2 modern VirtIO-PCI transport).
- **VirtualBox 7:**
  - Convert: `VBoxManage convertfromraw siqodos.img siqodos.vdi` (or `qemu-img convert -f raw -O vdi siqodos.img siqodos.vdi`).
  - Settings → System → **Enable EFI**; Storage → SATA (AHCI) controller (tests AHCI + ESP boot).
- **VMware Workstation / Player:**
  - New VM with firmware type **UEFI**, disk type **NVMe** or **SATA**, NIC `e1000e`.
- **Hyper-V Generation 2 (Windows 11 Pro):**
  - Convert: `qemu-img convert -f raw -O vhdx -o subformat=dynamic siqodos.img siqodos.vhdx`.
  - Disable Secure Boot (or switch template to Microsoft UEFI Certificate Authority). Attach `.vhdx` to SCSI controller; boots to GOP shell via pre-exit ESP ELF loading (R35-a1) without needing VMBus storage.
- **Cloud (AWS / GCP / Azure):**
  - Deferred until cloud NIC drivers (ENA/gVNIC/netvsc) exist; do not deploy yet.
