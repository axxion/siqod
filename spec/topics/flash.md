# Topic: flash

`std.flash` (`use std.flash`): the pure part of a flash tool for the ESP32-C3 and the RP2040: bytes in, bytes or a typed error out, no port, no file, no device. The layer that talks to a serial port or a USB volume (and the reset sequence of a board) comes later and calls this one; a fake loader for tests is written with `response_packet` and `slip_encode`. Four parts: the ROM serial protocol, the ESP application image and partition table, UF2 for the RP2040, and the CRCs.

```siqod run
use std.flash

fn main() {
    let sync = flash.request_frame(flash.sync_request()).unwrap()
    print("{sync.len()} bytes, starts {sync.slice(0, 9).hex()}")
    let rr = flash.request_frame(flash.read_reg_request(0x40001000).unwrap()).unwrap()
    print(rr.hex())
    let image = Bytes.of([1, 2, 3, 4, 5, 6, 7, 8])
    let uf2 = flash.rp2040_uf2_from_segments([flash.Segment { addr: 0x10000000, data: image }], true).unwrap()
    let info = flash.rp2040_uf2_check(uf2, true).unwrap()
    print("{uf2.len()} bytes, {info.blocks} blocks, ends at 0x{info.hi.radix(16)}")
    print(flash.crc32_mpeg2("123456789".to_bytes()).radix(16))
}
```

```output
46 bytes, starts c00008240000000000
c0000a04000000000000100040c0
8192 bytes, 16 blocks, ends at 0x10001000
376e6e7
```

```
slip_encode(payload)->Res[Bytes, Err] (empty: SlipEmptyFrame)  slip_decode(frame)->Res[Bytes, Err]  slip_verify(frame)  slip_split(stream)->Res[SlipStream{frames, rest, skipped}, Err]  ohai_frame()
Loader: Rom Stub        status_len() 4 or 2        Request{op, checksum, data}   Response{op, value, data, status, error}
sync_request() read_reg_request(a) write_reg_request(a, v, mask, delay_us) spi_attach_request(loader, conn) spi_set_params_request(id, total, block, sector, page, mask)
flash_begin_request(loader, erase, packets, packet_size, offset, encrypted)  flash_defl_begin_request(..)   5 words for Rom, 4 for Stub (encrypted with Stub: Err.StubEncrypted)
flash_data_request(seq, data) flash_defl_data_request mem_data_request   checksum = data_checksum(data) = 0xEF xor the bytes of the data only
flash_end_request(run_user_code) flash_defl_end_request mem_begin_request mem_end_request(execute_flag, entry) change_baudrate_request(loader, new, current) spi_flash_md5_request(a, n) get_security_info_request()
request_packet(r)->Res[Bytes, Err]  request_frame(r) (SLIP)  request_parse(packet)    response_parse(packet, loader)  response_packet(r, loader)  response_ok(r)  response_select(packets, loader, op)
md5_of_response(r, loader)->16 bytes (Rom: 32 hex digits, Stub: 16 raw)   security_info_parse(data)   flash_blocks(image, size)->padded with 0xFF   op_name op_in_rom op_in_secure_download rom_error_text  e.text()->Str (what is required and what was given: "an ESP image needs at least 24 bytes (its header), got 3")
EspRules{magic, chip_id, checksum_seed, max_segments}  EspHeader{..24 bytes..}  esp_header_parse(b, rules)  esp_image_parse(b, rules)->EspImage{header, segments, checksum, hash, length, tail}  esp_image_write(h, segs, rules)  esp_layout(lens)  esp_image_checksum(segs, seed)
PartEntry{name, ptype, subtype, offset, size, encrypted, readonly}  part_table_validate(es, table_offset)  part_table_fits(es, flash_size)  part_type_name part_subtype_name  part_entry_decode (Err.Todo)
Uf2Block{flags, addr, block_no, num_blocks, family, payload, md5, tags}  uf2_block_decode(b)  uf2_block_encode(blk)  uf2_decode(file)->Uf2File  uf2_encode(blocks)  uf2_segments(f)->List[Segment{addr, data}]  uf2_from_segments(segs, family, payload, sector)
rp2040_uf2_check(file, whole_sectors)->Rp2040Info  rp2040_uf2_from_segments(segs, whole_sectors)  boot2_crc(code)  boot2_verify(256 bytes)->Res[Int, Err]  boot2_seal(252 bytes)  rp2040_uf2_boot2(file)  rp2040_check_boot2_and_app(boot2, app, whole_sectors)
crc32_ieee(d)  crc32_mpeg2(d)  crc32_mpeg2_range(d, lo, hi)  data_checksum(d)        Err: Slip* Todo(what) ...  (Show, Eq)
```

- **SLIP.** A frame starts and ends with 0xC0; inside, 0xC0 is 0xDB 0xDC and 0xDB is 0xDB 0xDD, after the size and checksum are counted. `slip_decode` takes exactly one frame and says where it is bad (`SlipStray(i)`, `SlipBadEscape(i)`, `SlipTruncatedEscape`, `SlipNoStart`, `SlipNoEnd`, `SlipEmpty`, `SlipEmptyFrame`). `slip_split` is for bytes read from a port: whole frames, the open frame (`rest`, put it before the next read) and the bytes before a frame (a boot message) counted in `skipped`; two 0xC0 in a row are the end of one frame and the start of the next.
- **Packets.** A request is direction 0, the command, the size of the data (16 bits), a checksum (32 bits, 0 except for the three `_DATA` commands), the data; a response is direction 1, the command, the size, a value (the register a `READ_REG` read), the data, and at its end the status bytes: 4 for the ROM loader (status, error, two reserved), 2 for the stub loader. Every field is little endian; a word that does not fit 32 bits is `WordRange(index)`, data over 65,535 bytes `TooLong`. After a request, read packets until one has the command you sent (`response_select`); a SYNC is answered several times. The ROM loader has no read of the flash, no erase command and no `RUN_USER_CODE` (`op_in_rom`), and in Secure Download Mode only eight commands (`op_in_secure_download`).
- **The ESP image.** 24 bytes of header, then each segment as a header of 8 bytes (load address, length) and its data, then padding up to the last byte of a 16 byte block, which is the checksum byte (xor of the segments' data with a seed), then, when `hash_appended` is 1, the SHA-256 of everything before it. The module checks every field it reads and writes the same bytes back. **What the written sources do not give is not guessed**: the magic byte, the chip id, the seed of the checksum and the most segments are fields of `EspRules` the caller sets (the tests use 0xE9, 5, 0xEF and 16 as test values only), the value of the padding is not checked, and which half of the speed-and-size byte is which is not decoded.
- **The partition table.** The rules the description gives (95 entries, names of 15 bytes, offsets of 4 KiB, an app at 0x10000 and of whole 4 KiB, nothing in the sector of the table, no overlap) are `part_table_validate`; the binary layout of an entry is not in those sources, so `part_entry_decode` and `part_table_decode` return `Err.Todo`.
- **UF2.** A block is 512 bytes: five words of header, address, payload size, block number, count, family id, 476 bytes of data, the last magic. `uf2_decode` refuses a file that is not whole, blocks out of order, a wrong count, mixed families (some with and some without), a block with an unknown flag, a payload that is not a multiple of 4 or too big, a bad tag list; a file container is `Uf2Unsupported`. Extension tags and the MD5 field are read and written.
- **The RP2040.** Family 0xE48BFF56, payload 256, flash 0x10000000 up to 0x11000000 at multiples of 256, or one of the RAM windows; flash and RAM are not mixed and no two blocks cover the same bytes. **RP2040-E14:** a sector of 4 KiB that is only partly written may be written wrongly unless it is the one of the highest address, so `rp2040_uf2_from_segments(segs, true)` starts each piece at a multiple of 4 KiB and pads it with zeros to whole sectors, and `rp2040_uf2_check(file, true)` refuses a file with a sector that is not whole except that of its last block (this is a conservative reading of the erratum, a check you may leave off with `false`). The second stage boot loader is 256 bytes at 0x10000000 whose last four bytes are the CRC-32/MPEG-2 of the first 252, little endian; `boot2_verify` checks it and `rp2040_uf2_boot2` finds it in a file. A file is copied to the volume the board shows in boot mode, not written to the device block by block.
- **Never traps.** A size that would overflow (a partition table, a sector, a `Segment`) is an `Err`, and a magic or seed outside 0..255 is `ByteRange`, never cut to a byte.  Every decoder returns an `Err` for bad input; the checks that need no value built are declared `!nopanic` (`slip_verify`, `uf2_header_verify`, `boot2_verify`, the CRCs, `data_checksum`); the others cannot be, because `Bytes.slice`, `Bytes.of` and the builder are not `!nopanic` in the library, and 10,000 random and mutated inputs each stand for it in the tests.
- **Tests.** `compiler/tests/flash`: the frames of the written protocol traces byte for byte, the 137,312 byte layout of the written image example, the boot loader image (CRC 0x7A4EB274), a second implementation of every builder (`compiler/tests/tools/gen_flash_vectors.py`), every truncation and every changed byte of the images, round trips with seeded random data, 10,000 inputs per decoder.
