# SiqodOS QEMU+OVMF Donanım Matrisi (`HARDWARE_MATRIX.md`)

Bu belge, gerçek x86-64 UEFI PC çeşitliliğini QEMU+OVMF altında **ağsız (`-nic none`)** taklit eden `os/tools/matrix_test.sh` harness'inin kapsadığı kombinasyonları, beklenen işaretçileri, gözlemlenen sonuçları ve gerçek-PC hazırlık bulgularını kaydeder.

---

## 1. Kapsanan Donanım Eksenleri

- **Makine / Yonga Seti:** `q35` (ICH9/PCIe), `pc` (`i440fx`/PIIX4), `hpet=off`, `i8042=off`, `smm=off`, `max-ram-below-4g=3G`
- **CPU Modelleri:** `qemu64,+smep,+smap`, `Haswell`, `Skylake-Client`, `EPYC`, `Nehalem` (AVX/SMEP/SMAP yok), `Conroe` (SSE4.1/SSE4.2/AVX/x2APIC/SMEP/SMAP yok — SSE2 tabanı), `-x2apic`, `+x2apic`
- **SMP Topolojisi:** `1..8` çekirdek, tek soket (`sockets=1,cores=8`), çok soketli (`sockets=2,cores=4`, `sockets=2,cores=3`), seyrek/hotplug MADT (`cpus=4,sockets=4,cores=2,maxcpus=8`)
- **Bellek:** `256M`, `512M`, `1024M`, `2048M`, `3584M` (3–4 GiB PCI deliği bölünmesi), `4096M`, `8192M`, `16384M` (16 GiB)
- **UEFI GOP Çözünürlük ve Kipleri:** `640x480`, `800x600`, `1024x768`, `1280x800`, `1920x1080`, `2560x1600` (`vgamem_mb=64`, OVMF `QemuVideoDxe` doğrusal GOP üst sınırı), `bochs-display,edid=off` (az GOP kipi)
- **Depolama ve Yabancı Disk Koruması:** `esp-only`, `esp-virtio`, `esp-nvme-empty`, `esp-nvme-foreign`, `esp-ahci-foreign`, `esp-virtio-foreign` (her boş/yabancı diskin SHA-256 özeti QEMU öncesi ve sonrası karşılaştırılır; tek bayt değişiminde `hash_ok=0` ile anında düşer)
- **Girdi / USB Topolojileri:** `ps2`, `xhci` (`usb-kbd`), `xhci-kbd-mouse` (port 1 fare + port 2 klavye), `xhci-tablet-kbd` (port 1 tablet + port 2 klavye), `xhci-hub-kbd` (`usb-hub` arkasında klavye), `headless-nokbd` (`i8042=off`, klavyesiz açılış)
- **Ağ:** `-nic none` (çevrimdışı, `NET_NONE` yumuşak devam)

---

## 2. Gerçek-PC Hazırlık Matrisi (`--suite realpc`, `M13`–`M40`, 28 Yeni Satır)

Her satırda beklenen temel ölçütler:
- Açılış: `[1 INFO] SiqodOS Phase 13 kernel up`
- Kabuk & `std.ui`: `SHELL_READY`, `echo mat_ok`, `run desktop_srv` (`CLIENT_RED_OK`, `UI_DESK_FOCUS_NOTEPAD`, `UI_NOTEPAD_READY`, `esc` ile kapanış, `exit 24` -> `rc=49`); hub-arkası satırda (`M35`) `SHELL_READY` + temiz monitor `quit` (`rc=0`); klavyesiz satırda (`M36`) kabuk girdi bulamayıp kendi yoklama bütçesini bitirince `exit 80` ile kapanır (`rc=161`), `screendump` bu yüzden `KBD_NONE` görülür görülmez alınır
- SMP: tek çekirdekte `SMP_SKIPPED single_cpu`, çok çekirdekte `SMP_NCORE_ATOMIC_OK cpus=<N>`
- Yabancı diskler (`M23`, `M37`, `M38`): SHA-256 önce == sonra (`hash=1`) ve `NVME_RO_PROBE_OK ... gate=none`

| ID | Makine | CPU Modeli | RAM | SMP | GOP (İstenen / Gerçek) | Depolama | Girdi | Beklenen Özel İşaretçi | Durum |
|---|---|---|---|---|---|---|---|---|---|
| M13 | `q35` | `Haswell` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | AVX2/SMEP CPU + `std.ui` | **PASS** |
| M14 | `q35` | `Skylake-Client` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | SMEP/SMAP CPU + `std.ui` | **PASS** |
| M15 | `q35` | `EPYC` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | AMD EPYC + `std.ui` | **PASS** |
| M16 | `q35` | `Nehalem` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | AVX/SMEP/SMAP yok + `std.ui` | **PASS** |
| M17 | `pc` | `Conroe` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | SSE4/AVX/SMEP/SMAP yok + FADT Rev 1 | **PASS** |
| M18 | `q35` | `qemu64,+smep,+smap` | `2048M` | `8` (`1x8x1`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | `SMP_NCORE_ATOMIC_OK cpus=8` | **PASS** |
| M19 | `q35` | `qemu64,+smep,+smap` | `2048M` | `8` (`2x4x1`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | Çok soketli 2x4 `cpus=8` | **PASS** |
| M20 | `pc` | `qemu64,+smep,+smap` | `2048M` | `6` (`2x3x1`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | Çok soketli 2x3 `cpus=6` (`pc`) | **PASS** |
| M21 | `q35` | `qemu64,+smep,+smap` | `256M` | `1` | `800x600` / `800x600` | `esp-only` | `ps2` | Düşük RAM (`256M`) + `std.ui` | **PASS** |
| M22 | `q35,max-ram-below-4g=3G` | `qemu64,+smep,+smap` | `3584M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | 3–4 GiB PCI deliği (`above4g_pages>0`) | **PASS** |
| M23 | `q35` | `qemu64,+smep,+smap` | `16384M` | `4` | `1280x800` / `1280x800` | `esp-nvme-empty` | `ps2` | 16 GiB RAM + NVMe RO + SHA-256 | **PASS** |
| M24 | `q35,hpet=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `ACPI_HPET_BASE=0x0` + PM Timer + `LAPIC_CALIB_OK` | **PASS** |
| M25 | `pc,hpet=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `pc` HPET yok + `-rtc clock=vm,driftfix=none` | **PASS** |
| M26 | `q35,i8042=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci` | `I8042_ABSENT_ACPI` + `XHCI_HID_KBD_OK` | **PASS** |
| M27 | `q35` | `qemu64,-x2apic,+smep,+smap` | `1024M` | `4` | `1024x768` / `1024x768` | `esp-only` | `ps2` | `XAPIC_OK` + MMIO LAPIC SMP-4 | **PASS** |
| M28 | `q35` | `qemu64,+x2apic,+smep,+smap` | `1024M` | `4` (`4x2x1,max=8`) | `1024x768` / `1024x768` | `esp-only` | `ps2` | Seyrek çok soketli MADT `ACPI_MADT_CPUS=4` | **PASS** |
| M29 | `pc,smm=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `ps2` | SMM kapalı `pc` + FADT Rev 1 | **PASS** |
| M30 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `640x480` / `640x480` | `esp-only` | `ps2` | En küçük GOP çözünürlüğü `640x480` | **PASS** |
| M31 | `q35` | `qemu64,+smep,+smap` | `2048M` | `2` | `2560x1600` / `2560x1600` | `esp-only` | `ps2` | Yüksek çözünürlüklü GOP (`vgamem_mb=64`) | **PASS** |
| M32 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `bochs-display` / `1280x800` | `esp-only` | `ps2` | Az GOP kipli (`edid=off`) GPU | **PASS** |
| M33 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci-kbd-mouse` | Port 1 fare, Port 2 klavye (`XHCI_HID_KBD_OK`) | **PASS** |
| M34 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci-tablet-kbd` | Port 1 tablet, Port 2 klavye (`XHCI_HID_KBD_OK`) | **PASS** |
| M35 | `q35` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci-hub-kbd` | USB hub arkasında klavye (`XHCI_HID_KBD_OK` + sıfırdan farklı `route=`, `hubs=1`) | **PASS** |
| M36 | `q35,i8042=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `headless-nokbd` | `I8042_ABSENT_ACPI` + `[WARN] KBD_NONE` + `SHELL_READY` | **PASS** |
| M37 | `q35` | `qemu64,+smep,+smap` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-virtio-foreign` | `ps2` | Yabancı GPT VirtIO diski: SHA-256 değişmez | **PASS** |
| M38 | `q35` | `qemu64,+smep,+smap` | `2048M` | `2` | `1024x768` / `1024x768` | `esp-nvme-foreign` | `ps2` | Yabancı GPT NVMe diski: `NVME_RO_PROBE_OK`, SHA-256 değişmez | **PASS** |
| M39 | `q35,i8042=off` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci2-kbd2` | Two xHCI controllers, mouse on the first, keyboard on the SECOND: `XHCI_CTRL 2/2` + `XHCI_HID_KBD_OK ... ctrl=2` (no flag file, no PS/2) | **PASS** |
| M40 | `pc` | `qemu64,+smep,+smap` | `1024M` | `2` | `1024x768` / `1024x768` | `esp-only` | `xhci2-kbd2` | Same two controllers on a PS/2 machine (FADT rev 1): `ctrl=2` | **PASS** |

> **QEMU/OVMF Sınırlamaları (dürüstlük notu):**
> - **x2APIC MSR kipi (`M28`):** QEMU TCG (KVM olmadan) `CPUID.01H:ECX[21]` (`x2apic`) bitini öykünmez; `M28` QEMU TCG altında seyrek çok soketli MADT + xAPIC SMP-4'ü doğrular. x2APIC MADT girdi ayrıştırması ve geçersiz yayın ID (`0xFF` / `0xFFFFFFFF`) filtrelemesi `os/libs/boot_parse/src/acpi.sq` birim testleriyle doğrulanmıştır.
> - **4K (`3840x2160`) doğrusal GOP (`M31`):** Ubuntu 24.04 OVMF 4M (`QemuVideoDxe`) doğrusal GOP tablosu en yüksek `2560x1600` çözünürlüğünü destekler (`3840x2160` EDID verildiğinde OVMF `1280x800`'e düşer; çekirdek her iki durumda da sorunsuz açılır). `M31` gerçek `2560x1600` (16 MiB tampon) GOP kipini `screendump` PPM ile doğrular.
> - **ACPI RSDP v0 / XSDT yokluğu:** OVMF her zaman ACPI 2.0 RSDP+XSDT üretir; çekirdekteki `RSDT` yedeği (`acpi_live.sq`) ve `parse_rsdt` / `parse_rsdp(rev=0)` ayrıştırıcısı `boot_parse` birim testleriyle doğrulanmıştır.
> - **USB Hub arkasında klavye (`M35`):** xHCI sürücüsü hub'ları numaralandırır (route string, TT bilgisi); `M35` hub arkasındaki klavyenin `XHCI_HID_KBD_OK ... route=0x<sıfırdan farklı>` ile bağlandığını ve `hubs=1` raporlandığını doğrular.

> **QEMU/OVMF Sınırlamaları (dürüstlük notu):**
> - **x2APIC MSR kipi (`M28`):** QEMU TCG (KVM olmadan) `CPUID.01H:ECX[21]` (`x2apic`) bitini öykünmez; `M28` QEMU TCG altında seyrek çok soketli MADT + xAPIC SMP-4'ü doğrular. x2APIC MADT girdi ayrıştırması ve geçersiz yayın ID (`0xFF` / `0xFFFFFFFF`) filtrelemesi `os/libs/boot_parse/src/acpi.sq` birim testleriyle doğrulanmıştır.
> - **4K (`3840x2160`) doğrusal GOP (`M31`):** Ubuntu 24.04 OVMF 4M (`QemuVideoDxe`) doğrusal GOP tablosu en yüksek `2560x1600` çözünürlüğünü destekler (`3840x2160` EDID verildiğinde OVMF `1280x800`'e düşer; çekirdek her iki durumda da sorunsuz açılır). `M31` gerçek `2560x1600` (16 MiB tampon) GOP kipini `screendump` PPM ile doğrular.
> - **ACPI RSDP v0 / XSDT yokluğu:** OVMF her zaman ACPI 2.0 RSDP+XSDT üretir; çekirdekteki `RSDT` yedeği (`acpi_live.sq`) ve `parse_rsdt` / `parse_rsdp(rev=0)` ayrıştırıcısı `boot_parse` birim testleriyle doğrulanmıştır.
> - **USB Hub arkasında klavye (`M35`):** xHCI sürücüsü hub'ları numaralandırır (route string, TT bilgisi); `M35` hub arkasındaki klavyenin `XHCI_HID_KBD_OK ... route=0x<sıfırdan farklı>` ile bağlandığını ve `hubs=1` raporlandığını doğrular.

---

## 3. Çekirdekte Bulunan ve Düzeltilen Gerçek-PC Hataları (G7)

1. **[P0] ACPI 1.0 FADT Revizyon 1 (`IAPC_BOOT_ARCH = 0`) Üzerinde PS/2 Klavyenin Kapanması (`M17`, `M20`, `M25`, `M29`):**
   - **Kök neden:** `IAPC_BOOT_ARCH` alanı (ACPI 6.5 §5.2.9.3, Tablo 5.9 ofset 109) FADT Revizyon 1 ve 2'de tanımlı değildir (0 okunur); 6.5 metni bu revizyon kuralını yazmaz, kural ACPICA (`FADT2_REVISION_ID = 3`) ve Linux uygulamasını izler. `pc` (`i440fx` PIIX4) ve eski BIOS'lu gerçek PC'ler FADT Rev 1 ürettiğinden, `i8042_acpi_allows_probe` bit 1 = 0 görünce `I8042_ABSENT_ACPI` döndürüp `ui_live` PS/2 klavye okumasını kapatıyordu.
   - **Düzeltme:** `boot_parse/src/acpi.sq` (`FadtInfo.fadt_revision`), `hw_model/src/xhci.sq` (`i8042_acpi_allows_probe_rev`), `acpi_live.sq` ve `ui_live.sq` güncellendi: `fadt_revision >= 3` ise `IAPC_BOOT_ARCH` bit 1 bağlayıcıdır (`q35,i8042=off` hâlâ `0x64`'e hiç dokunmadan `I8042_ABSENT_ACPI` döner); `fadt_revision < 3` ise yalnızca kayan veriyolu (`0xFF`) korumasıyla güvenli yoklama yapılır.
2. **[P0] xHCI Çoklu Port Taraması Eksikliği (`M33`, `M34`):**
   - **Kök neden:** `xhci_live.sq` yalnızca ilk bağlı kök-hub portunu yoklayıp klavye değilse `kbd=none` diyerek çıkıyordu; port 1'de fare (`usb-mouse`) veya tablet (`usb-tablet`) varsa port 2'deki `usb-kbd` bulunamıyordu.
   - **Düzeltme:** `xhci_live.sq` tüm bağlı kök-hub portlarını sırayla tarar, klavye olmayan aygıtların slotunu `Disable Slot` (TRB 10) ile serbest bırakır, USB hub (`bDeviceClass == 9`) sayısını (`hubs=N`) raporlar ve sonraki porttaki `usb-kbd`'yi bağlar.
3. **[P1] Klavyesiz Açılışta Yanıltıcı `KBD_PS2_FALLBACK_OK` Mesajı (`M36`):**
   - **Kök neden:** `main.sq`, `ps2_present == false` ve `xhci_kbd_state_pa == 0` iken bile `KBD_PS2_FALLBACK_OK` yazdırıyordu.
   - **Düzeltme:** `main.sq` artık PS/2 yokken ve hiçbir xHCI klavye bağlanmamışken (xHCI denetleyici yok, yoklama hatası, ya da denetleyici var ama klavye yok) açıkça `[WARN] KBD_NONE (no PS/2 i8042 and no xHCI HID keyboard detected)` yazdırır.
4. **[P1] Eski CPU'larda `CPUID(7,0)` Korunmasız Okuması (`main.sq`) ve RSDP v0 / XSDT Yokluğu (`acpi_live.sq`, `boot_parse`):**
   - `CPUID(0,0).eax >= 7` kontrolü eklendi; `walk_acpi` artık `rsdp.revision == 0` veya `xsdt_addr == 0` olduğunda `parse_rsdt` ile 32-bit `RSDT` tablosuna düşer; `parse_madt` geçersiz yayın APIC kimliklerini (`0xFF` ve `0xFFFFFFFF`) yoksayar.

---

## 4. Temel 12 Kombinasyon (`--suite 12`, `M01`–`M12`) ve Köşe Kombinasyonları (`E01`–`E08`)

- `--suite 12` (`M01`–`M12`): Kapı alt kümesi `M01,M03,M06,M11,M12` dahil xHCI (`M06`, `M11`, `M12`) ve PS/2 satırları aktif çekirdekte yeşil geçer.
- `--suite expanded` (`E01`–`E08`): Ek düşük RAM / yüksek RAM / `pc` / `q35` köşe kombinasyonları.

---

## 5. Yeniden Çalıştırma Komutları

```sh
# Kapı donanım matrisi (5 çekirdek satır):
bash os/tools/matrix_test.sh --suite 12 --only M01,M03,M06,M11,M12 --work-dir "$(mktemp -d)"

# Gerçek-PC hazırlık matrisi (28 yeni satır: M13..M40):
bash os/tools/matrix_test.sh --suite realpc --work-dir "$(mktemp -d)"

# Tekil veya grup koşusu (örnek: USB ve yabancı diskler):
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

```sh
bash os/tools/devpolicy_test.sh                       # all scenarios (builds the staged ESP tree itself)
bash os/tools/devpolicy_test.sh --only S1,S2          # storage skip and its control
```

The decision table of the keyboard path itself (every combination of FADT revision/bit, PS/2 probe result, flag files, controller vendor) is covered by host tests in `os/libs/hw_model/src/dev_policy.sq`; QEMU can only reach the silicon branch through `XHCI.TST`.
