# `os/tools/cloud/` — Cloud & CI UEFI Boot-Test Tools

Scripts for packaging the SiqodOS UEFI GPT/ESP image (`BOOTX64.EFI` + `\SQDIR001\*.elf`) and running automated boot smoke tests in local/CI QEMU+OVMF, GCE, and AWS EC2.

> **Verification status:** None of the cloud scripts (`gce_boot_test.sh`, `aws_boot_test.sh`, `janitor.sh`) were executed against any live cloud provider when written. They were checked with `bash -n` and `DRY_RUN=1` only. `pack_gce.sh` and `ci_smoke.sh` were executed locally under WSL Ubuntu with QEMU 8.2.2 + OVMF (both TCG and KVM).

## Scripts

| Script | Purpose |
| --- | --- |
| `pack_gce.sh` | Builds (or wraps an existing) `os/tools/make_esp_image.sh` output into a 1 GiB (or `--size-gib N`) GPT `disk.raw` with relocated backup GPT and archives it as GCE-compatible `os-uefi.tar.gz` (`tar --format=oldgnu -Sczf`). Optional `--nostor` (or `SIQ_NOSTOR=1`) injects `\SQDIR001\NOSTOR.ON` to skip NVMe/AHCI/virtio-blk controller probing on cloud VMs. Optional `--keep-raw PATH` saves `disk.raw` for AWS `coldsnap` or QEMU. |
| `gce_boot_test.sh` | Wraps `gcloud` to upload `os-uefi.tar.gz` to GCS, create a `UEFI_COMPATIBLE` custom image, launch an `e2-micro` VM (`--no-address`, labeled `siqod-ci=1`), incrementally poll COM1 (`--port=1 --start=OFFSET`) for the pure-ASCII marker (`SHELL_READY`), and delete the VM, image, and GCS object via `trap` on any exit. Supports `DRY_RUN=1` / `--dry-run`. |
| `aws_boot_test.sh` | Wraps `coldsnap` and `aws ec2` to upload `disk.raw` as an EBS snapshot, register a `--boot-mode uefi` AMI, launch a `t3.nano` instance (`--no-associate-public-ip-address`, tagged `siqod-ci=1`), poll `get-console-output --latest` for `SHELL_READY`, and terminate/deregister/delete all resources via `trap` on any exit. Supports `DRY_RUN=1` / `--dry-run`. |
| `janitor.sh` | Lists orphaned `siqod-ci=1` resources across GCE and/or AWS. Dry-run is the default; pass `--delete` to actually remove resources, or `--plan` / `DRY_RUN=1` to print discovery commands without calling cloud CLIs. |
| `ci_smoke.sh` | Single QEMU+OVMF UEFI boot smoke test used locally and by `.github/workflows/qemu-smoke.yml`. Auto-selects KVM (`-enable-kvm -cpu host`) if `/dev/kvm` is accessible, otherwise TCG (`-accel tcg`). Saves sanitized pure-ASCII COM1 output and exits 0 if `SHELL_READY` appears before timeout (60s KVM / 180s TCG), else 1. |

## Required Environment Variables

No project IDs, account names, buckets, regions, or credentials are hardcoded in any script.

- **`gce_boot_test.sh`:** `GCP_PROJECT`, `GCP_ZONE`, `GCS_BUCKET` (optional: `GCE_ARCHIVE`, `GCE_MACHINE_TYPE`, `GCE_BOOT_MARKER`, `GCE_TIMEOUT_SECS`, `GCE_MAX_POLLS`, `GCE_SERIAL_LOG`, `DRY_RUN=1`)
- **`aws_boot_test.sh`:** `AWS_REGION` (optional: `AWS_RAW_IMAGE`, `AWS_INSTANCE_TYPE`, `AWS_SUBNET_ID`, `AWS_BOOT_MARKER`, `AWS_TIMEOUT_SECS`, `AWS_MAX_POLLS`, `AWS_SERIAL_LOG`, `DRY_RUN=1`)
- **`janitor.sh`:** `GCP_PROJECT` (optional: `GCP_ZONE`, `GCS_BUCKET`) for `--provider gce`; `AWS_REGION` for `--provider aws`; both for `--provider all`
- **`ci_smoke.sh`:** none required (optional: `SIQ`, `QEMU_BIN`, `OVMF_CODE`, `OVMF_VARS`, `SIQ_ACCEL`, `SIQ_SMOKE_TIMEOUT`, `SIQ_BOOT_MARKER`, `SIQ_SMOKE_LOG`, `SIQ_QEMU_LOCK`)

## Cost Warnings

- **Stopped resources still incur charges.** Stopped VMs still bill for attached persistent disks / EBS volumes; leftover custom images, EBS snapshots, and GCS objects also accrue storage charges.
- **Always delete, never merely stop.** Both `gce_boot_test.sh` and `aws_boot_test.sh` register `EXIT`/`INT`/`TERM` traps to delete the instance, image/AMI, and storage object/snapshot, and tag all created resources with `siqod-ci=1`.
- **Run `janitor.sh` after interruptions.** If a runner is hard-killed (`SIGKILL`) before the cleanup trap runs, inspect and clean up orphans with `janitor.sh --provider all` (dry-run) followed by `--delete`.
- **Unverified provider assumptions (confirm against current provider docs before live runs):** GCE `e2-micro` Always Free eligibility and `--no-address` avoiding external IPv4 charges; GCE serial port ring buffer limit (last 1 MB); AWS `get-console-output` buffer limit (last 64 KB); GCE storage presenting `virtio-scsi` rather than NVMe/virtio-blk (use `--nostor` when testing boot-only).
