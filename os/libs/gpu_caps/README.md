# `gpu_caps`

Pure, host-testable finite-state capability model for user-space GPU access in SiqodOS (`os/libs/gpu_caps`).

Zero `unsafe` code, zero capabilities required (`[caps] allow = []`), and `!nopanic` on every operation after construction (`new_system` allocates the tables and is not), arithmetic and invariant checks included. It is a model: nothing here touches hardware.

## Interface Summary

| Capability / Component | Key Operations | Guarantees |
|---|---|---|
| `MemCap` (`PoolHandle`) | `create_pool`, `derive_mem_cap`, `revoke_mem_cap` | Page-aligned subrange of a backing pool; monotone narrowing of range and rights; revoking cascades to descendants and unmaps all dependent VM mappings. Nesting of MemCaps is checked by `check_invariants`. |
| `GpuVmCap` | `create_vm`, `derive_vm_cap`, `revoke_vm_cap`, `vm_map`, `vm_unmap`, `vm_protect`, `vm_validate_access` | 4 KiB page alignment; U64 overflow-checked arithmetic (safe at 2^64 boundary); non-overlapping sorted mappings; monotone rights narrowing on `derive` and `protect`; revoking cascades to descendants and removes their mappings; `vm_unmap` and a narrowing `vm_protect` return `Busy` while a queued job needs the range. |
| `QueueCap` | `queue_create`, `queue_submit`, `queue_complete_one`, `queue_revoke`, `queue_state`, `queue_counters` | Power-of-two ring buffer mapped inside the queue's own VM (`READ \| WRITE \| EXEC_QUEUE`); unique 4 KiB doorbell page binding; per-queue max `N` pending jobs; U32 wrap-around `head`/`tail` counters; cross-VM command targets rejected; generation-tagged handles prevent post-revoke ABA reuse; `queue_complete_one` returns `FenceSignalFailed` when it retired the job but could not signal its fence. |
| `FenceCap` | `fence_create`, `fence_derive`, `fence_revoke`, `fence_signal`, `fence_wait`, `fence_poll_until` | Monotone U64 timeline semaphore; backward/duplicate signals rejected (`TimelineRegression`), at submit also against every queued value; one queue at a time has signals queued on a fence (`Busy`); `fence_wait` accepts `timeout_ticks <= MAX_FENCE_TIMEOUT_TICKS` only (`fence_poll_until` takes the deadline its caller passes); after a reset, the next wait or poll returns `FenceError` (the model keeps no waiter list and wakes no one). |
| `GpuBudgetCap` | `create_budget`, `budget_usage` | Enforces per-app quotas on mapped VRAM bytes (memory mapped twice counts twice), active queues and pending jobs; exceeding one returns `Err(Quota)` (the per-queue job limit returns `QueueFull`). |
| Reset / Recovery | `gpu_reset`, `gpu_vm_recover` | Marks VM reset, transitions all VM queues to `Dead` (`Err(Reset)` on submit), sets the error state on all VM fences, drops all VM mappings (safe-side policy), and revokes derived `GpuVmCap`s. |

## Jobs, unmapping and revocation

A queued job keeps the queue's ring and its target range: `vm_unmap` and `vm_protect` refuse to take them away (`Busy`). Revoking a `MemCap` or a `GpuVmCap` cannot be refused: a queue that loses a mapping its pending jobs need turns `Dead`, the jobs are dropped, their quota is returned and their fences get the error state. `queue_revoke` drops pending jobs without signaling or erroring their fences.

## Hardware Layer Mapping (Assumptions — Unverified on Hardware)

> **Note:** This package is a hardware-independent state model. The mappings below are architectural assumptions for future driver backends and have **not** been verified against real GPU hardware or firmware in this task.

| Model Concept | VirtIO-GPU (Venus) Backend (Assumption) | AMD User-Queue / MES Backend (Assumption) |
|---|---|---|
| `GpuVmCap` (`vm_map` / `vm_unmap` / `vm_protect`) | Host-managed guest blob / resource table (`RESOURCE_CREATE_BLOB`, `RESOURCE_ATTACH_BACKING`); guest VA isolation enforced by virtio-gpu context ID (`ctx_id`) and Venus protocol validation. | Per-process GPUVM multi-level page tables (PASID / VMID) programmed by the user-space driver domain; TLB invalidation on `unmap` / `protect` / `revoke`. |
| `MemCap` (`PoolHandle`) | Guest-allocated DMA/SHM blob pools (`virtio_gpu` host-visible memory or guest RAM pages). | VRAM / GTT contiguous or scatter-gather physical allocation pools granted via DMA/MMIO capabilities. |
| `QueueCap` (ring buffer + `doorbell_page`) | Venus SPSC shared-memory command ring (`os/libs/venus/src/ring.sq`: `head`/`tail`/`status`) with `vkNotifyRingMESA` / `SUBMIT_3D` as the logical doorbell. | Hardware user-mode ring buffer in GPUVM mapped with `EXEC_QUEUE`, registered with MES (Micro Engine Scheduler); dedicated 4 KiB doorbell BAR aperture page mapped into the owning app's address space. |
| `FenceCap` | VirtIO-GPU `fence_id` / Venus ring feedback (`extra` words) and Vulkan timeline semaphores (`VK_KHR_timeline_semaphore`). | Hardware 64-bit memory-mapped fence / MES user-queue timeline semaphore value with interrupt/eventfd notification and bounded host timer wait. |
| `GpuBudgetCap` | Driver-domain accounting per client context (`ctx_id`). | Driver-domain accounting per PASID / client capability domain before submitting MES queue creation or GPUVM page-table updates. |
| `gpu_reset` | Context teardown / virtio-gpu device reset + Venus `VK_RING_STATUS_FATAL_BIT_MESA`. | MES queue unmap / engine soft-reset / GPUVM page-table tear-down + signaling all client fences with error. |
