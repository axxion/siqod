# Topic: zstd

`std.zstd`: the decoder of Zstandard (RFC 8878), with dictionaries and a streaming decoder (`use std.zstd`). `zstd.decompress(data, max)` reads every frame of `data` one after the other (skippable frames make nothing), checks the content checksum of the frames that have one, and returns the bytes, or the first error. `max` is the most bytes the whole output may have: a frame whose header says it is larger, and a block that would pass it, is `TooLarge(max)` before the bytes are made, so a few bytes of data cannot ask for gigabytes. `zstd.decompress_with(data, max, dict)` is the same for frames made with a dictionary. `zstd.Decoder` takes the input in pieces and gives the output as it is made. There is no encoder (`std.compress` has `gzip` and `deflate` for writing).

```siqod run
use std.zstd

fn main() {
    // "hello" in a frame of one raw block (what `zstd -c` makes for text that does not compress)
    let frame = Bytes.of([0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x05, 0x29, 0x00, 0x00, 0x68, 0x65, 0x6c, 0x6c, 0x6f])
    print(zstd.decompress(frame, 100).unwrap().text().unwrap())
    print(zstd.decompress(frame, 4).show())
    print(zstd.decompress(frame.slice(0, 9), 100).show())
    // a frame made with the raw content "the quick brown fox " as its dictionary (`zstd -D`): its first match points into the dictionary
    let dict = "the quick brown fox ".to_bytes()
    let framed = Bytes.of([0x28, 0xb5, 0x2f, 0xfd, 0x24, 0x32, 0xa5, 0x00, 0x00, 0x58, 0x6a, 0x75, 0x6d, 0x70, 0x73, 0x20, 0x6f, 0x76, 0x65, 0x72, 0x20, 0x02, 0x00, 0x42, 0x25, 0x7e, 0xf4, 0x0c, 0x02, 0x4b, 0x91, 0x4e, 0x58])
    print(zstd.decompress_with(framed, 100, dict).unwrap().text().unwrap())
    print(zstd.decompress(framed, 100).show())
}
```

```output
hello
err(TooLarge(4))
err(Truncated)
the quick brown fox jumps over the quick brown fox
err(Bad(23, "a match that starts 20 bytes back, before the start of the data or the window"))
```

```
zstd.decompress(data: Bytes, max: Int) -> Res[Bytes, zstd.Err]
zstd.decompress_with(data: Bytes, max: Int, dict: Bytes) -> Res[Bytes, zstd.Err]   zstd.dict_id(dict) -> Int (0: raw content)
zstd.Decoder.new(max, window_limit) -> Decoder   zstd.Decoder.with_dict(max, window_limit, dict) -> Res[Decoder, Err]
d.feed(chunk: Bytes) -> Res[Bytes, Err]   d.finish() -> Res[(), Err]   hash.Xxh64.new(seed) .update(data, from, to) .digest()
Err: Truncated  Bad(offset, why)  Checksum  TooLarge(max)  Unsupported(why)
zstd.MAX_BLOCK (131072)   hash.xxh64(text)  hash.xxh64_bytes(data, seed)->Int  hash.xxh64_range(data, lo, hi, seed)  (the checksum of a frame is its low 32 bits)
```

## What is checked

- Frames: the magic number (`28 b5 2f fd`; skippable frames `50 2a 4d 18` to `5f 2a 4d 18` and their size), the header (the reserved bit, a dictionary id other than 0 is `Unsupported` unless `dict` has it, a window descriptor, a content size of 1, 2, 4 or 8 bytes), the content size against what the blocks made (`Bad`), the checksum (`Checksum`).
- Blocks: raw, RLE and compressed; a block larger than 128 KiB (or than the window when that is smaller) is `Bad`; the reserved type is `Bad`; a frame that ends before its last block is `Truncated`.
- Compressed blocks: the literals (raw, RLE, Huffman in one stream or four, with the weights as 4-bit numbers or FSE-coded, and treeless ones that use the table of an earlier block of the frame), the sequences (the predefined tables, one symbol, a table described in the block, or the table of the block before), the three repeated offsets, matches that start before the data or past the window, a stream that is not read to its last bit. All of it is `Bad(offset, why)`; nothing is a trap (a length or offset is compared with what is left, nothing is made with room for a size read from the data, and nothing a block makes is more than 128 KiB).
- Dictionaries: `dict` is a dictionary in the zstd format (magic `37 a4 30 ec`, id, the Huffman table, the offset, match length and literal length tables, three repeated offsets, content: the tables and offsets start every frame, matches may point into the content) or else raw content (any bytes: id 0, the content only). A frame that names another id than `dict`'s is `Unsupported`; one with no id is read with `dict` (as libzstd does); a dictionary that is cut short or whose tables or offsets are wrong is `Truncated` or `Bad` (the offset is in the dictionary). A frame made with a dictionary is made in a buffer of its own and appended when it is checked.
- Streaming: `feed(chunk)` decodes every block that is whole and returns the bytes it made (a block waits for its last byte; a skippable frame is skipped as it arrives), `finish()` is `Truncated` unless the input ended at the end of a frame (and there was one). It holds the window of the frame being read (and a block; the dictionary of a frame until the frame has made a window) and the pieces of input it waits on, nothing else: `max` bounds all the output (`TooLarge(max)` as in `decompress`) and `window_limit` the window a frame may ask for (`TooLarge(window_limit)`; a window is up to about 4 TB in a header). The checksum is a running `hash.Xxh64`. After an error every call gives it again; the offsets in `Bad` count from the first byte the decoder still holds.
- Not done: an encoder.

## Checked against libzstd

The tests decode 86 frames, 82 of them made by libzstd 1.5.7 (Node's `zlib.zstdCompressSync`: not our code) and four put together by hand that libzstd also reads, from texts, skewed and random bytes, runs and far copies at every level and strategy, with and without checksums, content sizes and windows (raw, RLE and compressed blocks; Huffman streams of both kinds, direct and FSE weights, treeless literals; predefined, RLE, FSE and repeated tables; two and three byte sequence counts), and 30 hostile frames that libzstd refuses too. Dictionaries: 15 frames made by libzstd's `zstd` command (a trained dictionary, one with another id, a raw one; levels 1 to 19, with and without the id, small windows, 170 KB in two blocks; Node reads them back with the dictionary too) and one made by Node with a raw dictionary of 560,000 bytes that the frame points far back into, decoded to the length and CRC-32 it was given, and every cut and every wrong dictionary refused. The same frames fed in pieces of 1 byte to 4 KiB give the bytes and the errors of `decompress` (and two 517 KB frames with windows of 1 KiB and 8 KiB, kept to the window). Decoding is faster than `gunzip` of the same data (235 to 333 MB/s of output natively on Windows x86-64, 2.2 to 2.5 times what it was).
