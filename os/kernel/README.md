# `os/kernel` (`siqodos_kernel`)

Phase 6 bare-metal x86-64 microkernel (`--target uefi-x86_64`) for SiqodOS: SMP-4, 4-QoS Tickless LAPIC, `@naked` LSTAR with full callee-saved context save, hardware SMEP/SMAP, VirtIO-blk + `cas_fs`/VFS persistence, VirtIO-net (`ARP`/`ICMP`/`DHCP`/`DNS`/`TCP`), PS/2 keyboard input, and real compiled `--target x86_64-none` Ring 3 userland ELF64s (`init`, `shell`, `ls`, `cat`, `ping`, `dns`, `tcp`, `sec_bad`, `hello`).

## Disk Image Layout (`os/tools/mkdisk.sh`)
The VirtIO-blk raw disk image (`256 KiB` = `512` sectors of `512` bytes) uses a deterministic, non-overlapping layout:
- **Sectors `0..1`:** `cas_fs` dual copy-on-write superblocks (Superblock A / B, alternating generation).
- **Sectors `2..31`:** `cas_fs` content-addressed file data and directory index blocks (`30` sectors).
- **Sector `32` (`SQDIR001`):** Packed ELF64 directory header:
  - Bytes `0..7`: ASCII magic `"SQDIR001"`
  - Bytes `8..11`: `U32` little-endian program count (`1..15`)
  - Bytes `32 + i*32`: up to 15 entries, each `32` bytes (`name[16]` NUL-padded ASCII, `start_sector: U32 LE`, `byte_len: U32 LE`, `reserved[8]`)
- **Sectors `33..N`:** Contiguous `--target x86_64-none --base 0x8000400000` compiled ELF64 images packed on 512-byte sector boundaries.

Build the disk image from compiled userland ELF64s in WSL:
```sh
bash os/tools/mkdisk.sh disk.img \
  init=init.elf shell=shell.elf ls=ls.elf cat=cat.elf \
  ping=ping.elf dns=dns.elf tcp=tcp_cli.elf sec_bad=sec_bad.elf hello=hello_user.elf
```

Or run the complete single-command end-to-end Phase 6 harness (builds all 9 ELF64s, kernel EFI, disk image, pure-Siqod TCP echo server, and runs Boot 1 + Boot 2 interactive `sendkey` verification in QEMU+OVMF):
```sh
bash os/tools/phase6_test.sh
```

## OVMF PXE/HTTP Boot Delay Workaround (`virtio-net-pci`)
When `virtio-net-pci` is attached, OVMF's built-in `VirtioNetDxe` attempts PXEv4/PXEv6/HTTPv4/HTTPv6 boot (~150s+ delay) before falling back to the UEFI Shell. To boot immediately (~2s):
1. Pass `romfile=` on the VirtIO-net device (`-device virtio-net-pci,netdev=n0,disable-modern=on,romfile=`) and `-boot menu=off`.
2. Place `KERNELX64.EFI` at `\EFI\BOOT\BOOTX64.EFI` on the `fat:rw:` ESP drive (or increase the QEMU timeout when booting via the UEFI Shell).

## What Phase 6 Verifies Live in QEMU+OVMF
1. **Hardened Kernel & Hardware Tests:** `CR4.SMEP | CR4.SMAP` (`0x300668`), `@naked fn lstar_entry()`, `NET_ARP_ICMP_DHCP_OK`, `SMP_4CORE_ATOMIC_OK`, `SCHED_QOS_AGING_OK`, and Ring 3 fault isolation (`PROC1_FAULT_ISOLATED`). Unimplemented syscalls (including `SYS_VMO_MAP`, `SYS_VMO_UNMAP`, `SYS_CAP_DERIVE`, `SYS_CAP_REVOKE`, `SYS_SLEEP_NS`) are validated by the single-source `kernel_core.syscall.validate_raw_syscall` table and explicitly return `ERR_ENOSYS` (no silent no-ops).
2. **`init` + `sec_bad` Security Negative Suite (`INIT_ELF64_UP`, `SEC_BAD_INPUTS_REJECTED_OK`):** Kernel loads `init.elf` from `SQDIR001`; `init` spawns `sec_bad.elf`, which deliberately sends path traversal (`../../etc/passwd`), oversized paths/payloads, unknown IPC ops, and missing-file reads — all rejected cleanly.
3. **Interactive PS/2 `sendkey` Shell (`SHELL_READY`, `merhaba`):** `init` spawns `shell.elf`; QEMU monitor sends `"echo merhaba\n"` via `sendkey`, decoded by `console_shell.ps2_kbd` + `line_edit` and echoed as `merhaba`.
4. **Real Compiled ELF64 Utilities & `cas_fs`/VFS Persistence:**
   - **Boot 1 (`PHASE6_BOOT1_PASS`, `qemu-exit: 49`):** `echo x > a.txt` (persisted to VirtIO-blk Sectors `0..31`), `ls` (`LS_OK:a.txt`), `cat a.txt` (`CAT_OK:x`), `run hello` (`ELF64_DISK_EXEC_OK`), `ip` (`IP_OK:10.0.2.15/24 gw=10.0.2.2`), `ping` (`PING_ELF_OK`), `dns` (`DNS_ELF_OK`, UDP 53 to `10.0.2.3`), and `tcp` (`TCP_ECHO_ELF_OK`, TCP echo against `os/tools/tcp_echo_srv.sq` at `10.0.2.2:18080`).
   - **Boot 2 (`PHASE6_BOOT2_PASS`, `qemu-exit: 51`, same `disk.img` after reboot):** Confirms `a.txt` (`"x"`) persisted across reboot via `ls.elf` (`LS_OK:a.txt`) and `cat.elf` (`CAT_OK:x`).
