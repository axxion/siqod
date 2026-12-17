# `os/tools/`

Host and WSL build/test helper scripts for SiqodOS.

## `mkdisk.sh`
Builds a `256 KiB` VirtIO-blk raw disk image containing a `SQDIR001` ELF64 directory at Sector `32` and packed `--target x86_64-none` binaries starting at Sector `33` (leaving Sectors `0..31` clean for `cas_fs`):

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
