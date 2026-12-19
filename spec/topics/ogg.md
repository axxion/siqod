# Topic: ogg

`std.ogg`: Ogg Vorbis for music and long sounds, decoded in Siqod (no library, no codec in the browser): the samples are the same on the interpreter, natively (any thread count) and on wasm. Vorbis I as the encoders write it: floor type 1, residue types 0 to 2, both block sizes, channel coupling, any number of channels; a whole file is `ogg.decode(bytes)` (an `audio.Sound`), a long one is a `Stream` read a block at a time, `ogg.play` gives a stream to an `audio.Mixer` voice.

```siqod
fn music(file: Bytes, mixer: audio.Mixer) -> Res[audio.Voice, ogg.Err] {
    let s = ogg.open(file)?.with_loop_tags()
    ok(ogg.play(mixer, s, 0.7, 0.0))
}

fn jingle(file: Bytes) -> Res[audio.Sound, ogg.Err] {
    ogg.decode(file)
}

fn peak(file: Bytes) -> Res[Int, ogg.Err] {
    var s = ogg.open(file)?
    var best = 0
    loop {
        let block = s.read(4096)?
        if block.len() == 0 {
            break
        }
        for i in 0..block.len() {
            best = max(best, abs(block[i].to[Int]()))
        }
    }
    ok(best)
}
```

```
open      ogg.open(bytes) -> Res[Stream, Err]   ogg.open_with(bytes, check_crc)   reads the three headers (identification, comments, setup); the stream is at the first sample
          ogg.decode(bytes) -> Res[audio.Sound, Err]   ogg.decode_pcm(bytes) -> Res[Pcm {channels, rate, samples: Buf[I16]}, Err]   (loop points are not used)
read      s.read(frames) -> Res[Buf[I16], Err]   frames * channels interleaved samples (rounded, cut at full scale); fewer at the end, none when it is over
          s.read_float(frames) -> Res[Buf[F64], Err]   1.0 is full scale   s.position()   s.finished()   s.rewind()   s.channels()   s.rate()
info      s.info() -> Info {channels, rate, bitrate, vendor, comments: [(NAME, value)], frames (-1 if unknown), loop_start, loop_end (-1 if none)}
loop      s.with_loop(start, end)   s.with_loop_tags()   (tags LOOPSTART with LOOPEND or LOOPLENGTH, in frames)   after frame `end` it goes on at frame `start`; the frames before `start` play once
mixer     ogg.play(mixer, stream, volume, pan) -> audio.Voice   decodes as the mixer asks (inside Mixer.render); more than two channels are mixed down; the voice ends with the stream (a loop plays until stopped)
          audio.Mixer.play_pull(rate, channels, volume, pan, |n| -> Buf[I16]) -> Voice   any source: n frames wanted, an empty buffer ends the voice
err       Bad(why) (not Ogg)  NotVorbis (Opus, FLAC, ...)  Unsupported(why)  Truncated (in the headers)  Checksum(page)  Setup(why)  Audio(why)
```

- A stream is a value: a copy continues where the stream was, so a loop is a copy kept at `start`. Reading in blocks of any size gives the same samples; blocks that end inside a packet are held until asked for.
- Decoding is IEEE binary64 in a fixed order (`std.math`'s `sin` and `cos`, an FFT-based inverse MDCT): the same bits everywhere. libvorbis computes in single precision; the 16-bit samples are at most 1 apart from its (and from ffmpeg's own decoder), and the length is the granule position of the last page (the end is cut there, as the format says).
- Speed: natively a second of stereo takes about 60 milliseconds (Windows x64, a whole file with its setup), on the interpreter some seconds. For a game, decode on a task (`std.task`) or in advance (`ogg.decode`) rather than inside the audio callback of a slow device.
- Every page is checked (CRC-32) unless `open_with(bytes, false)` or `with_crc(false)`: a damaged page is `Checksum`, a cut file ends at the cut (headers cut: `Truncated`). Nothing traps on a bad file. Not supported: floor type 0 (no encoder writes it), chained streams (decoding ends at the first end of stream), several logical streams (the first is read), Vorbis versions other than 0.
- Loop points are the convention of games (RPG Maker, Ogg tags `LOOPSTART`, `LOOPLENGTH`/`LOOPEND`); a gapless loop needs an encoder that does not change the samples near the loop (the file is decoded exactly as stored).
- Made with `ffmpeg -c:a libvorbis -q:a 4 in.wav out.ogg` (or `oggenc`); `siq topic audio` for the mixer, `siq topic save` for settings and saves.
- Tested against libvorbis and ffmpeg's native decoder on files of both encoders (`compiler/tests/ogg`: `tools/check_ogg.py`), the same samples on all targets.
- Limits: the codebooks of one file are at most `ogg.MAX_BOOKS` (2^25) entries and values together, and `decode_pcm` and `decode` return at most `ogg.MAX_PCM_SAMPLES` (2^28) samples; a file that asks for more is `Unsupported` (a header of a few bytes cannot make a gigabyte).
