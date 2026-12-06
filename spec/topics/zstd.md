# Topic: zstd

`std.zstd`: the decoder of Zstandard (RFC 8878), no dictionary (`use std.zstd`). `zstd.decompress(data, max)` reads every frame of `data` one after the other (skippable frames make nothing), checks the content checksum of the frames that have one, and returns the bytes, or the first error. `max` is the most bytes the whole output may have: a frame whose header says it is larger, and a block that would pass it, is `TooLarge(max)` before the bytes are made, so a few bytes of data cannot ask for gigabytes. There is no encoder (`std.compress` has `gzip` and `deflate` for writing).

```siqod run
use std.zstd

fn main() {
    // "hello" in a frame of one raw block (what `zstd -c` makes for text that does not compress)
    let frame = Bytes.of([0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x05, 0x29, 0x00, 0x00, 0x68, 0x65, 0x6c, 0x6c, 0x6f])
    print(zstd.decompress(frame, 100).unwrap().text().unwrap())
    print(zstd.decompress(frame, 4).show())
    print(zstd.decompress(frame.slice(0, 9), 100).show())
}
```

```output
hello
err(TooLarge(4))
err(Truncated)
```

```
zstd.decompress(data: Bytes, max: Int) -> Res[Bytes, zstd.Err]
Err: Truncated  Bad(offset, why)  Checksum  TooLarge(max)  Unsupported(why)
zstd.MAX_BLOCK (131072)   hash.xxh64(text)  hash.xxh64_bytes(data, seed)->Int  (the checksum of a frame is its low 32 bits)
```

## What is checked

- Frames: the magic number (`28 b5 2f fd`; skippable frames `50 2a 4d 18` to `5f 2a 4d 18` and their size), the header (the reserved bit, a dictionary id other than 0 is `Unsupported`, a window descriptor, a content size of 1, 2, 4 or 8 bytes), the content size against what the blocks made (`Bad`), the checksum (`Checksum`).
- Blocks: raw, RLE and compressed; a block larger than 128 KiB (or than the window when that is smaller) is `Bad`; the reserved type is `Bad`; a frame that ends before its last block is `Truncated`.
- Compressed blocks: the literals (raw, RLE, Huffman in one stream or four, with the weights as 4-bit numbers or FSE-coded, and treeless ones that use the table of an earlier block of the frame), the sequences (the predefined tables, one symbol, a table described in the block, or the table of the block before), the three repeated offsets, matches that start before the data or past the window, a stream that is not read to its last bit. All of it is `Bad(offset, why)`; nothing is a trap (a length or offset is compared with what is left, nothing is made with room for a size read from the data, and nothing a block makes is more than 128 KiB).
- Not done: dictionaries (`Unsupported`), streaming (the whole frame must be in `data`, the whole output is built in memory: that is what `max` bounds), an encoder.

## Checked against libzstd

The tests decode 86 frames, 82 of them made by libzstd 1.5.7 (Node's `zlib.zstdCompressSync`: not our code) and four put together by hand that libzstd also reads, from texts, skewed and random bytes, runs and far copies at every level and strategy, with and without checksums, content sizes and windows (raw, RLE and compressed blocks; Huffman streams of both kinds, direct and FSE weights, treeless literals; predefined, RLE, FSE and repeated tables; two and three byte sequence counts), and 30 hostile frames that libzstd refuses too. Decoding is faster than `gunzip` of the same data (235 to 333 MB/s of output natively on Windows x86-64, 2.2 to 2.5 times what it was).
