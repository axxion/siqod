# Siqod Language & Tooling Friction Log (`os/`)

Observations collected while writing hardware-independent OS packages under `os/libs/`.
Classes: `gap` (missing language/stdlib capability), `sheet` (missing/unclear spec sheet info), `diag` (poor diagnostic), `slip` (minor inconsistency), `note` (ergonomic observation).
Rule: Every new entry must be verified with a minimal probe on the current `bin/siq.exe` before logging.

---

## F-001 (`gap` -> CLOSED / FALSE REPORT): Hex formatting on `U64`
- **Status:** Closed (false report).
- **Resolution:** Verified directly on `bin/siq.exe`: `U64.hex()` works natively for values above `Int.max` (e.g., `(0xFFFFFFFF80000000).to[U64]().hex()` produces `"ffffffff80000000"`). `os/libs/kernel_core/src/pf.sq` has been updated to use `cr2.hex()` directly.

## F-002 (`sheet` -> CLOSED / FALSE REPORT): `prop` parameter types for `U8`/`U16`/`U32`/`U64`
- **Status:** Closed (false report).
- **Resolution:** Verified directly on `bin/siq.exe`: `prop` supports `U8`, `U16`, `U32`, and `U64` parameters natively. `arch_x86`, `boot_parse`, `hw_model`, and `kernel_core` property tests have been updated to take typed unsigned parameters directly without `Int` masking workarounds.

## F-003 (`note`): `std.bytebuf` and `Buf[U8]` vs `List[U8]` for unsigned 64-bit binary structs
- **Status:** Open note (adopted `std.bytebuf` / `Buf[U8]` in new packages such as `os/libs/klog`, `os/libs/hw_model/src/virtio_blk.sq`, and `os/libs/fs`).
- **Observation:** `std.bytebuf` and `Buf[U8]` provide O(1) 1-byte-per-byte builders and in-place `put_u16_le`/`put_u32_le`/`put_i64_le` + `u16_le`/`u32_le`/`i64_le` readers, which we now use for packed byte buffers (e.g. GOP framebuffer, VirtIO-blk headers, CAS filesystem blocks). Existing `arch_x86`/`boot_parse`/`ipc`/`virtqueue`/`elf_loader` modules keep `List[U8]` where APIs directly operate on `U64` addresses above `Int.max` (`>= 2^63`), since `Buf[U8].i64_le` / `put_i64_le` operate on signed `Int` rather than `U64`.

## F-004 (`gap`): Unsigned integer `.to[U8/U16/U32/U64]()` conversions are not `!nopanic`
- **Status:** Open (verified on current `bin/siq.exe` during Phase 3 `os/kernel` build).
- **Minimal example:**
  ```siqod
  use std.x86
  @interrupt(128)
  fn handler(p:U64)!ring0!unsafe!noalloc!nopanic{
    unsafe{
      let port=(p&0xFFFF).to[U16]()   // E0513: `to` is not `!nopanic`
      let v=x86.in32(port).to[U64]()  // E0513: `to` is not `!nopanic`
    }
  }
  ```
- **Observation:** Both lossless widening (`U8/U16/U32 -> U64`) and masked/wrapping narrowing (`U64 -> U8/U16/U32`) fail `E0513` inside `!nopanic` `@interrupt` handlers. Providing `!nopanic` lossless widening or `trunc_u8`/`trunc_u16`/`trunc_u32` (or `wrap_to`) would eliminate the need to reinterpret `Ptr[U16]`/`Ptr[U32]` slots in syscall dispatchers.

## F-005 (`diag`): `@arena(N)` below `1 MiB` on `--target x86_64-none` compiles cleanly but OOMs on the first allocation
- **Status:** Open (verified on current `bin/siq.exe` during Phase 6 `os/user/shell.sq` QEMU run).
- **Minimal example:**
  ```siqod
  use std.bytebuf
  @arena(65536)
  fn main() {
    let _b = bytebuf.new() // runtime trap: `error: out of memory`
  }
  ```
- **Observation:** The freestanding/`x86_64-none` allocator carves `CHUNK = 1 << 20` (`1 MiB`) on the first small allocation, so any `@arena(N)` with `0 < N < 1048576` compiles without warning but traps with `out of memory` at runtime. Emitting a compile-time warning or error when `0 < arena_bytes < CHUNK` (or clamping `CHUNK` to `arena_bytes`) would prevent silent runtime OOMs in small Ring 3 binaries.

---

## 3. tur bulgulari durumu

| Bulgu | Konu | Durum | Dosya ve Reddetme Testi |
|---|---|---|---|
| **F-006** | IPv4 birleştirme boşluk/örtüşme (RFC 5722 + RFC 791 `(src, dst, id, proto)`) | **DUZELTILDI** | `os/libs/net_stack/src/ipv4_icmp.sq` — `"F-006: IPv4 reassembly rejects duplicate/overlapping fragments and never completes with gaps"` |
| **F-007** | ARP önbellek zehirleme (isteksiz yanıt, hedef IP uyumsuzluğu, statik kayıt koruması) | **DUZELTILDI** | `os/libs/net_stack/src/eth_arp.sq` — `"F-007: ARP cache blocks unsolicited replies, wrong-target packets, and static entry overwrites"` |
| **F-008** | TCP kaynak port / 4-lü eşleştirme ve RFC 5961 RST/ACK | **DUZELTILDI** | `os/libs/net_stack/src/tcp.sq` & `os/kernel/src/net_live.sq` — `"F-008: TCP enforces 4-tuple matching and RFC 5961 RST/ACK validation"` |
| **F-009 / F-010** | `cas_fs` format (eski slot B temizliği) ve süperblok A/B (ilk commit tek geçerli süperbloku ezmez; bozuk kök indekste geri dönüş) | **DUZELTILDI** | `os/libs/fs/src/cas_fs.sq` — `"F-009, F-010, U-3: format wipes stale slot B, first commit survives power cut, corrupt root index falls back"` |
| **F-011** | Virtqueue used-ring doğrulama (sınır dışı head, döngüsel zincir, in-flight olmayan veya zincir başı olmayan iç tanımlayıcı) | **DUZELTILDI** | `os/libs/hw_model/src/virtqueue.sq` — `"F-011: virtqueue pop_used rejects cyclic chains, out-of-range heads, and non-in-flight descriptors"` |
| **F-013** | ELF64 yükleyici `p_align` kongrüansı, 4 KiB sayfa örtüşmesi ve sıfır sayfa (`0 < vaddr < 4096`) eşleme reddi (sıfır sayfa açığı Faz 8'de kırmızı testle doğrulanıp kapatıldı) | **DUZELTILDI** | `os/libs/kernel_core/src/elf_loader.sq` — `"F-013: ELF64 rejects page-rounded segment overlap, invalid p_align, and zero-page mapping"` |
| **F-014** | `spawn_from_elf` sayfa hizalı aralık ve sayfa-içi ofset kopyalama | **DUZELTILDI** | `os/libs/proc_vm/src/proc.sq` & `os/kernel/src/elf_disk.sq` — `"F-014: spawn_from_elf copies segment bytes and maps all pages for cross-boundary unaligned segments"` |
| **F-015** | Tek kaynaklı sistem çağrısı doğrulama tablosu (`validate_raw_syscall` == `decode_syscall`) | **DUZELTILDI** | `os/libs/kernel_core/src/syscall.sq` & `os/kernel/src/main.sq` — `"F-015: validate_raw_syscall and decode_syscall agree on every defined syscall"` |
| **F-021** | DHCP sunucu kimliği (Option 54/`siaddr`, `yiaddr`, `chaddr`, `op == 2` doğrulaması) | **DUZELTILDI** | `os/libs/net_stack/src/udp_dhcp.sq` — `"F-021: DHCP client rejects ACK from wrong server, wrong address, wrong MAC, or op=1"` |

## 4. Tur Bulguları Durumu (R4-F-011..F-019 — Faz 12)

| Bulgu | Konu | Durum | Dosya ve Reddetme / Doğrulama Testi |
|---|---|---|---|
| **R4-F-011** | IPC sayfasına sınırsız çekirdek yazımı (ops 1, 2, 5, 7, 9) | **DUZELTILDI** | `os/libs/kernel_core/src/syscall.sq` (`clamp_ipc_out` + prop), `os/kernel/src/phase6_ipc.sq` (`write_ipc_clamped`), `os/user/sec_bad.sq` (`SEC_BAD_IPC_CLAMP_OK`) |
| **R4-F-012** | ELF yükleyici tek pencere / `pml4[0]` ezilmesi | **DUZELTILDI** | `os/libs/kernel_core/src/elf_loader.sq` (`plan_elf_mappings` + test), `os/kernel/src/elf_disk.sq` |
| **R4-F-013** | VirtIO kuyruk boyutuna kör güven | **DUZELTILDI** | `os/libs/hw_model/src/virtqueue.sq` (`virtq_layout` + test/prop), `os/kernel/src/elf_disk.sq`, `os/kernel/src/net_live.sq`, `phase12_test.sh` (`queue-size=1024` reddi) |
| **R4-F-014** | Kapı zilinde yetenek denetimi yok / `load_cspace_from_policy` etkileri düşürüyor | **DUZELTILDI** | `os/libs/cap/src/{cspace,policy}.sq` (`op_required`, `cap_kind_to_kernel`, `derive_child_caps`), `os/kernel/src/main.sq` (süreç başına CSpace), `os/user/sec_nocap.sq` (`SEC_NOCAP_DENIED_OK`, `PER_PROC_CSPACE_OK`) |
| **R4-F-015** | `SYS_IPC_SEND` ABI uyuşmazlığı (uzunluktan hak devri) ve kanal üstüne yazma | **DUZELTILDI** | `os/libs/kernel_core/src/syscall.sq` (`syscall_abi_spec`, `ERR_EAGAIN`), `os/kernel/src/main.sq` (gerçek nesil tutamacı + `EAGAIN` geri basınç, `HANDLE_GEN_CHECK_OK`, `IPC_NOOVERWRITE_OK`) |
| **R4-F-016** | Başarısız `exec` ve ağ işlemlerinde 2 MiB dilim sızıntısı | **DUZELTILDI** | `os/libs/mm/src/slice.sq` (`alloc_slice_bit`/`free_slice_bit` + prop), `os/kernel/src/main.sq`, `os/user/sec_bad.sq` (`SLICE_CONSERVED_OK`) |
| **R4-F-017** | `SYS_DMA_ALLOC`/`INFO` boyutu yok sayıyor / çekirdek DMA paylaşımı | **DUZELTILDI** | `os/kernel/src/main.sq` (ayrık 64-sayfa DMA havuzu + opak tutamaç) |
| **R4-F-018** | `cas_fs` süperblok nesil taşması ve `decode_index` sınır denetimi | **DUZELTILDI** | `os/libs/fs/src/cas_fs.sq` — `"R4-F-018: mount rejects Int.max superblock generation and out-of-bounds/oversized index entries"` |
| **R4-F-019** | Kabuk `exit` taşması + ELF `PF_R` salt-okunur bayrağının yok sayılması | **DUZELTILDI** | `os/user/shell.sq` (`parse_small_uint` 0..255 sınırı), `os/libs/arch_x86/src/pml4.sq` (`user_ro`), `os/kernel/src/elf_disk.sq`, `os/user/sec_ro.sq` (`ELF_RO_ENFORCED_OK`) |
