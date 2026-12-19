# SiqodOS QEMU+OVMF Donanım Matrisi (`HARDWARE_MATRIX.md`)

Bu rapor, gerçek x86-64 UEFI PC çeşitliliğini QEMU+OVMF altında **ağsız (`-nic none`)** taklit eden [matrix_test.sh](file:///d:/projeler/siqod-ag2b/os/tools/matrix_test.sh) harness'inin çalıştırma sonuçlarını ve gözlemlenen sınırlamaları kaydeder.

> **Kısıtlar:** Çekirdek kaynak kodunda **hiçbir değişiklik yapılmadı**. Mevcut dosyalara dokunulmadı; yalnızca `os/tools/matrix_test.sh` ve `os/HARDWARE_MATRIX.md` oluşturuldu.

---

## 1. Test Ortamı ve Sabit Referans Hash'leri

- **Commit:** `a5369b06` (`origin/main`)
- **ESP imajı:** `build/siqodos-esp.img` (`37748736` bayt, `snapshot=on`)
  - SHA-256: `ae015df7bf6488675438867dab369940ae65e31d81e939f3b8ce303b2838693a`
- **Boş NVMe referans diski (`4 MiB` sıfır dolu):**
  - SHA-256 (önce): `bb9f8df61474d25e71fa00722318cd387396ca1736605e1248821cc0de3d3af8`
- **Yabancı GPT AHCI/SATA referans diski (`mkgpt.sh <file> 4 foreign` — Windows basic-data + CASFS):**
  - SHA-256 (önce): `53c22459347bd72208ae76255a6f893c0f69571326f78e2f1ef4847362439cd4`
- **Eksenler:**
  - Makine: `pc` (`i440fx`), `q35`
  - Bellek: `512M`, `1024M`, `2048M`, `4096M`, `8192M`
  - CPU: `1`, `2`, `4`
  - GOP çözünürlüğü: `800x600`, `1024x768`, `1280x800`, `1920x1080` (`-device VGA,edid=on,xres=<W>,yres=<H>,vgamem_mb=32`, `screendump` PPM ile doğrulandı)
  - Depolama: `esp-only`, `esp-virtio` (`mkdisk.sh`, 9 ELF — Faz 15 tam `UI_DESK` etkileşimli testi), `esp-nvme-empty`, `esp-ahci-foreign`
  - Girdi: `ps2`, `xhci` (`-device qemu-xhci,id=xhci0 -device usb-kbd,bus=xhci0.0`)
  - Ağ: `-nic none` (çevrimdışı)

---

## 2. Özet Sonuçlar

| Küme | Toplam | PASS | FAIL | Disk Hash Bütünlüğü (`hash_ok`) |
|---|---|---|---|---|
| 12 Temsilci Kombinasyon (`M01`–`M12`) | 12 | **9** | 3 | **12/12** (`100%` değişmedi) |
| Genişletilmiş Köşe Kombinasyonları (`E01`–`E08`) | 8 | **4** | 4 | **8/8** (`100%` değişmedi) |
| **Toplam** | **20** | **13** | **7** | **20/20** (`100%` değişmedi) |

- **PS/2 girdi (`ps2`):** **13/13 PASS (`qemu-exit: 49`)** — `pc` ve `q35`, `512M`–`8192M`, `1`/`2`/`4` CPU, `800x600`–`1920x1080` ve dört depolama modunun tamamı geçti.
- **xHCI USB klavye (`xhci`):** **0/7 PASS (`qemu-exit: 124`)** — 7 kombinasyonun tamamı çekirdek açılışını, GOP çözünürlüğünü, SMP testini, `XHCI_READY_OK` kontrolünü ve disk bütünlüğünü geçti; ancak `SHELL_READY` sonrasında etkileşimli klavye girdisi (`echo mat_ok`) ulaşmadığı için zaman aşımına uğradı.
- **Yabancı / boş disk koruması (`PartitionGate`):** Hiçbir kombinasyonda `esp-nvme-empty` veya `esp-ahci-foreign` diskinin tek bir baytı dahi değişmedi (SHA-256 önce == sonra).

---

## 3. Temsilci 12 Kombinasyon (`M01`–`M12`)

| ID | Makine | RAM | CPU | GOP (İstenen / Gerçek) | Depolama | Girdi | Durum | `rc` | `boot` | `shell` | `ui_desk` | `input` | `smp` | `hash` | Not |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| M01 | `q35` | `512M` | 1 | `800x600` / `800x600` | `esp-only` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` |
| M02 | `q35` | `1024M` | 2 | `1024x768` / `1024x768` | `esp-only` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` |
| M03 | `q35` | `2048M` | 4 | `1280x800` / `1280x800` | `esp-virtio` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (tam Faz 15 `UI_DESK_OK windows=2`) |
| M04 | `q35` | `4096M` | 4 | `1920x1080` / `1920x1080` | `esp-nvme-empty` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (`NVME_RO_PROBE_OK`, SHA-256 aynı) |
| M05 | `q35` | `8192M` | 4 | `1280x800` / `1280x800` | `esp-ahci-foreign` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (`AHCI_RO_PROBE_OK`, SHA-256 aynı) |
| M06 | `q35` | `1024M` | 2 | `1024x768` / `1024x768` | `esp-only` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `XHCI_READY_OK`, `SHELL_READY` sonrası tuş zaman aşımı |
| M07 | `pc` | `512M` | 1 | `800x600` / `800x600` | `esp-only` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` |
| M08 | `pc` | `1024M` | 2 | `1024x768` / `1024x768` | `esp-virtio` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (tam Faz 15 `UI_DESK_OK windows=2`) |
| M09 | `pc` | `2048M` | 4 | `1280x800` / `1280x800` | `esp-nvme-empty` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (`NVME_RO_PROBE_OK`, SHA-256 aynı) |
| M10 | `pc` | `4096M` | 4 | `1920x1080` / `1920x1080` | `esp-ahci-foreign` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (`AHCI_RO_PROBE_OK`, SHA-256 aynı) |
| M11 | `pc` | `2048M` | 2 | `1024x768` / `1024x768` | `esp-only` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `XHCI_READY_OK`, `SHELL_READY` sonrası tuş zaman aşımı |
| M12 | `q35` | `8192M` | 4 | `1920x1080` / `1920x1080` | `esp-ahci-foreign` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `XHCI_READY_OK`, `SHELL_READY` sonrası tuş zaman aşımı; SHA-256 aynı |

---

## 4. Genişletilmiş 8 Köşe Kombinasyonu (`E01`–`E08`)

| ID | Makine | RAM | CPU | GOP (İstenen / Gerçek) | Depolama | Girdi | Durum | `rc` | `boot` | `shell` | `ui_desk` | `input` | `smp` | `hash` | Not |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| E01 | `q35` | `512M` | 4 | `1920x1080` / `1920x1080` | `esp-only` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (düşük RAM + FullHD) |
| E02 | `q35` | `8192M` | 1 | `1024x768` / `1024x768` | `esp-nvme-empty` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (>4 GiB + tek CPU + boş NVMe) |
| E03 | `pc` | `8192M` | 4 | `1280x800` / `1280x800` | `esp-nvme-empty` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `missing_shell_or_echo,missing_esp_uidesk,qemu_rc=124`; SHA-256 aynı |
| E04 | `pc` | `512M` | 2 | `1280x800` / `1280x800` | `esp-ahci-foreign` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (`i440fx` + düşük RAM + yabancı AHCI) |
| E05 | `q35` | `4096M` | 2 | `800x600` / `800x600` | `esp-virtio` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `missing_shell_or_echo,missing_phase15_uidesk,qemu_rc=124` |
| E06 | `pc` | `4096M` | 1 | `1920x1080` / `1920x1080` | `esp-virtio` | `ps2` | **PASS** | 49 | 1 | 1 | 1 | 1 | 1 | 1 | `ok` (`i440fx` + 1 CPU + FullHD + VirtIO Faz 15) |
| E07 | `q35` | `1024M` | 4 | `800x600` / `800x600` | `esp-ahci-foreign` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `missing_shell_or_echo,missing_esp_uidesk,qemu_rc=124`; SHA-256 aynı |
| E08 | `pc` | `1024M` | 4 | `1920x1080` / `1920x1080` | `esp-only` | `xhci` | **FAIL** | 124 | 1 | 0 | 0 | 1 | 1 | 1 | `missing_shell_or_echo,missing_esp_uidesk,qemu_rc=124` |

---

## 5. Başarısızlık Analizi ve En Küçük Kombinasyonlar

### 5.1 Gerçek Çekirdek / Bring-Up Sınırlaması: xHCI USB Klavye Girdisi (`rc=124`)

- **En küçük başarısız kombinasyon:** `M06` — `q35, 1024M, 2 CPU, 1024x768, esp-only, xhci` (ve `pc` karşılığı `M11` — `pc, 2048M, 2 CPU, 1024x768, esp-only, xhci`).
- **Gözlenen log (`M06` / `M11`):**
  ```text
  XHCI_READY_OK slot=1 ports=1 scratch=0 bm=restored
  ...
  SHELL_READY
  ```
- **Belirti:** Açılış, GOP, SMP ve `XHCI_READY_OK` kontrolleri sorunsuz geçer; `SHELL_READY` yazdırılır. Ardından QEMU monitor `sendkey` ile gönderilen tuşlar kabuğa (`echo mat_ok`) ulaşmaz ve `timeout 180` (`rc=124`) ile sonlanır.
- **Neden:** `os/kernel/src/xhci_live.sq`, QEMU xHCI (`VID=0x1B36`) gördüğünde `USBLEGSUP` devrini ve `Enable Slot` başlatmasını yapıp denetleyiciyi durdurur (`bm=restored`), ancak çalışan bir HID interrupt-ring klavye sürücüsü kurulu değildir.
- **Gerçek PC çıkarımı:** İlk fiziksel PC denemesinde `\SQDIR001\XHCI.ON` dosyasını **oluşturmayın** ve BIOS'ta USB Legacy / PS/2 klavye öykünmesini açık bırakın.

### 5.2 İlk Çalıştırmada Düzeltilen Harness Hataları (Çekirdek Hatası Değil)

1. **`M03` / `M08` (`esp-virtio`, ilk koşuda `rc=29`):**
   - `build_virtio_disk` ilk sürümünde `build/esp_files/SQDIR001/` içindeki **19** ELF'i `disk.img`'e paketledi. `os/kernel/src/elf_disk.sq:487` sektör 32 (`SQDIR001`) için `1 <= count <= 15` sınırı koyduğundan `[ERR] init ELF64 disk load failed: invalid SQDIR001 entry count` döndü.
   - `phase15_test.sh`'teki gibi tam **9** program paketlenecek şekilde düzeltildi; yeniden koşuda `M03` ve `M08` **PASS** verdi.
2. **`M05` / `M12` (`q35` + `esp-ahci-foreign`, ilk koşuda `rc=1`, boş log):**
   - `q35` üzerinde varsayılan `-drive format=raw,file=$ESP_IMG,snapshot=on` `ide.0` yuvasını doldurduğu için `-device ide-hd,drive=ah0,bus=ide.0` çakıştı (`Can't create IDE unit 1, bus supports only 1 units`).
   - `q35` için `bus=ide.1` olarak düzeltildi; yeniden koşuda `M05` **PASS** verdi (`M12` ise yalnızca yukarıdaki `xhci` sınırlaması nedeniyle `rc=124` verdi).

---

## 6. Yeniden Çalıştırma Komutları

```sh
# 12 temsilci kombinasyon:
wsl -d Ubuntu -- bash -lc "cd /mnt/d/projeler/siqod-ag2b && bash os/tools/matrix_test.sh --suite 12"

# Genişletilmiş 8 köşe kombinasyon:
wsl -d Ubuntu -- bash -lc "cd /mnt/d/projeler/siqod-ag2b && bash os/tools/matrix_test.sh --suite expanded"

# Tekil kombinasyon tekrarı (örnek: M06):
wsl -d Ubuntu -- bash -lc "cd /mnt/d/projeler/siqod-ag2b && bash os/tools/matrix_test.sh --suite 12 --only M06"
```
