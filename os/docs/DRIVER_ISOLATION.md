# SiqodOS — Ring 3 Driver Isolation Architecture (`virtio-blk` Server)

> **Status:** Phase 3 (First Step) — Isolated `virtio-blk` Ring 3 driver server with Ring 0 `PartitionGate` and Ring 0 fallback parity.
> **Scope:** Establishes the capability model, page-table isolation, synchronous block IPC bridge, fault-recovery path, and explicit security boundaries for user-space device drivers in SiqodOS.

---

## 1. Motivation

SiqodOS's microkernel architecture (`ARCHITECTURE.md`, `ROADMAP.md` Phase 3) places device drivers in isolated Ring 3 address spaces rather than Ring 0. Until now, live storage and peripheral drivers (`fs_live`/`elf_disk`, `ahci_live`, `nvme_live`, `xhci_live`) executed in Ring 0.

This document specifies the minimal, real-hardware first step toward closing that architectural debt: moving the live `virtio-blk` data path into a Ring 3 driver server (`os/user/virtio_blk_srv.sq`) while preserving:
- Ring 0 `PartitionGate` enforcement (no Ring 3 code decides partition boundaries or foreign-disk write eligibility),
- Ring 0 fallback parity until the Ring 3 path is proven across all storage and matrix suites, and
- Least-privilege CSpace enforcement with negative security tests.

---

## 2. Driver Server Capability Model

Every Ring 3 device driver receives only the capabilities required for its single bound device, minted by the kernel from root policy and attenuated via `os/libs/cap`:

### 2.1. Device MMIO Window — `KIND_MMIO(range)`
- **Tag:** `KIND_MMIO = 15`, object id = deterministic range tag `mmio_range_tag(bar_base, bar_size)` (never `OBJ_ANY` for a driver).
- **Mapping (`OP_DRV_MMIO_MAP`, op 63):**
  - Requires `(KIND_MMIO, RIGHT_READ | RIGHT_WRITE)`.
  - The kernel validates that the caller's CSpace holds `KIND_MMIO` for the device's exact PCI BAR physical range.
  - Only the exact 4 KiB pages covering that PCI BAR are mapped into the driver's private PML4 at `USER_DRV_MMIO_VA` (`0x00000080C0000000`).
  - **Page attributes:** `USER | WRITABLE | NO_EXECUTE (NX) | PAGE_CACHE_DISABLE (PCD) | PAGE_WRITE_THROUGH (PWT)` (strong uncached MMIO semantics, never executable).
  - **Guard pages:** Both the page immediately below `USER_DRV_MMIO_VA` and the page immediately above `USER_DRV_MMIO_VA + mapped_size` are guaranteed unmapped (`PTE = 0`). Any out-of-window access triggers a hardware `#PF` (`PROC_FAULT_ISOLATED`).

### 2.2. DMA Buffer Pool — `KIND_DMA(pool)`
- **Tag:** `KIND_DMA = 16`, object id = deterministic pool tag `dma_pool_tag(pool_base, pool_pages)`.
- **Allocation (`OP_DRV_DMA_ALLOC`, op 64):**
  - Requires `(KIND_DMA, RIGHT_READ | RIGHT_WRITE)`.
  - The kernel allocates a zeroed, physically contiguous 4 KiB-aligned DMA pool (16 KiB = 4 pages for `virtio-blk` descriptor table, avail ring, used ring, request header, sector data buffer, and status byte) from a dedicated Ring 3 driver DMA region disjoint from kernel memory.
  - Maps the pool into the driver's PML4 at `USER_DRV_DMA_VA` (`0x00000080C1000000`) with `USER | WRITABLE | NX` and an unmapped trailing guard page.
  - Returns `(user_va, phys_pa, size_bytes)` to the driver so it can program VirtIO split-virtqueue descriptors with real physical addresses.
- **Explicit Security Boundary (NO IOMMU):**
  - **Without a hardware IOMMU (Intel VT-d / AMD-Vi), `KIND_DMA` is NOT a hardware containment boundary against a malicious or compromised bus-mastering driver.**
  - Because PCI Bus Mastering (`Command.BME = 1`) allows the device to DMA to any physical address programmed into its virtqueue descriptors by the Ring 3 driver, a compromised driver could program arbitrary physical addresses outside its allocated pool and corrupt kernel or sibling memory.
  - Therefore, `KIND_DMA` currently provides **least-privilege accounting, virtual-address isolation, and accidental-bug containment** (the CPU cannot dereference arbitrary physical RAM from Ring 3), **not** defense against a malicious DMA-capable driver.
  - Hardware DMA containment requires enabling VT-d/AMD-Vi per-BDF I/O page tables restricting each device to its `KIND_DMA` pool; this is tracked as future work (ACPI `DMAR` discovery is already present in `acpi_live`).

### 2.3. IRQ / Doorbell Delivery
- Initial bring-up uses **bounded polling** of the VirtIO-blk used ring (`used_idx`) inside Ring 3 (consistent with the existing Ring 0 driver and avoiding interrupt-routing complexity during Phase 3 step 1).
- Future steps will bind a `KIND_IRQ` / Phase 19 badged notification (`notify`) handle so the driver sleeps in `OP_NTF_WAIT` until MSI/MSI-X or IOAPIC delivery.

### 2.4. Scoped PCI Configuration Access — `KIND_PCI_DEV(bdf)`
- **Tag:** `KIND_PCI_DEV = 17`, object id = encoded PCI BDF `(bus << 8) | (dev << 3) | func`.
- **Config Access (`OP_DRV_PCI_CFG`, op 65):**
  - Requires `(KIND_PCI_DEV, RIGHT_READ)` for 32-bit reads, and `(KIND_PCI_DEV, RIGHT_WRITE)` for writes.
  - The kernel checks `cspace_has(pid, KIND_PCI_DEV, bdf, req_rights)`. Any attempt to read or write a different PCI BDF fails with `IPC_ERR_EACCES`.
  - Writes are further restricted to the PCI Command register (`offset 0x04`, low 3 bits: I/O, MMIO, Bus Master) so a driver cannot reprogram BARs or corrupt bridge/MSI configuration.

### 2.5. Rule of Two & Least Privilege
- All three driver capabilities (`Mmio`, `Dma`, `PciDev`) classify as `egress_or_mutate = true` in `cap.policy.check_rule_of_two`, matching `Device`.
- The `virtio_blk_srv` process holds **only** `KIND_CONSOLE`, `KIND_PCI_DEV(virtio_bdf)`, `KIND_MMIO(bar_range)`, and `KIND_DMA(pool)`. It holds **zero** `KIND_FS`, `KIND_NET`, `KIND_EXEC`, `KIND_FB`, `KIND_INPUT`, `KIND_SURFACE`, `KIND_CLIPBOARD`, or `KIND_AGENT_*` capabilities.

---

## 3. Block Device IPC Architecture (`fs_live` <-> `virtio_blk_srv`)

```text
Ring 3 Client (shell / cat / ls / echo)
   │  doorbell op 1/2/3 (FS_LS / FS_READ / FS_WRITE)
   ▼
Ring 0 Kernel (fs_live + PartitionGate + cas_fs2)
   │  1. PartitionGate validates GPT/raw window & LBA bounds (Ring 0 TCB)
   │  2. drv_live.blk_ipc_call(REQ_READ | REQ_WRITE | REQ_FLUSH, lba, data)
   │     - writes request into server's shared IPC page
   │     - saves kernel call frame, switches CR3 -> srv_cr3, sysretq -> Ring 3
   ▼
Ring 3 Driver Server (virtio_blk_srv.sq)
   │  3. Reads request from USER_IPC_VA
   │  4. Programs split virtqueue in USER_DRV_DMA_VA (using dma_pa)
   │  5. Rings VirtIO modern MMIO doorbell in USER_DRV_MMIO_VA (uncached, NX)
   │  6. Polls used_idx until completion, copies 512B sector to USER_IPC_VA
   │  7. Calls OP_BLK_DRV_REPLY (op 67) -> kernel resumes Ring 0 drv_live
   ▼
Ring 0 Kernel returns sector data / flush status to cas_fs2 -> Client
```

### 3.1. IPC Message Format (Shared Page at `USER_IPC_VA`)
- `ipc[0]` (`+0`): Doorbell op (`66` = register, `67` = reply)
- `ipc[1]` (`+8`): Status / return code (`0` = OK, non-zero = error)
- `ipc[2]` (`+16`): Request opcode from kernel:
  - `1` = `BLK_REQ_READ` (read 1 sector at `lba`, returns 512 bytes at `+512`)
  - `2` = `BLK_REQ_WRITE` (write 512 bytes at `+512` to `lba`)
  - `3` = `BLK_REQ_FLUSH` (issue `VIRTIO_BLK_T_FLUSH` when `VIRTIO_BLK_F_FLUSH` is advertised)
  - `4` = `BLK_REQ_READ_4K` (read 8 contiguous sectors = 4096 bytes? Or 8x512B batched / per-sector loop)
  - `5` = `BLK_REQ_INJECT_PF` (deliberate Ring 3 fault injection for crash/restart verification)
- `ipc[3]` (`+24`): `lba` (64-bit logical block address)
- `ipc[4]` (`+32`): `count` (number of sectors, 1..6; payload at `+512`, up to 3584 bytes in the 4 KiB IPC page, or 4 KiB via 2 calls / 8-sector loop)
- `+512..+1023`: 512-byte sector data buffer (device-read output or device-write input)

### 3.2. Fault Isolation & Supervisor Restart
- If `virtio_blk_srv` triggers a `#PF` (e.g., deliberate fault injection or out-of-window MMIO write):
  1. The hardware `#PF` handler (`on_pf`) detects `GS_DRV_IN_CALL == 1` (or active driver server PID).
  2. The kernel logs `PROC_FAULT_ISOLATED` and `VIRTIO_BLK_SRV_FAULT`, marks the driver server inactive (`active = 0`, `fault_count += 1`), releases its memory slice, and unwinds cleanly back to the Ring 0 caller with `ERR_DRV_CRASHED`.
  3. The kernel and all other Ring 3 processes (`init`, `shell`, etc.) continue running unaffected.
  4. `init` (or the supervisor/test harness) detects the crash via `OP_BLK_DRV_STATUS` (op 68) and respawns `virtio_blk_srv` via `OP_EXEC` (op 4). The newly started server re-maps MMIO/DMA, resets and re-initializes the VirtIO queue, re-registers (`op 66`), and resumes serving block I/O.

### 3.3. Ring 0 Fallback Parity
- The existing Ring 0 `elf_disk.virtio_blk_sector_io` / `virtio_blk_flush` path remains intact in `fs_live`.
- When no Ring 3 driver server is registered (`active == 0`), or when Ring 3 mode is toggled off via `OP_BLK_DRV_CTRL` (op 69) for A/B latency comparison, `fs_live` uses the Ring 0 path directly.
- Legacy-only VirtIO devices without modern PCI MMIO capabilities automatically fall back to the Ring 0 I/O-port path.
