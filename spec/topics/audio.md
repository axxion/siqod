# Topic: audio

`std.audio`: sounds made in code or read from WAV, and a mixer that gives the mix in blocks. Pure Siqod on `Float`, the same samples on every target (the tests compare them byte for byte on the interpreter, natively and on wasm). Samples are 16 bits. A browser plays the mix through `std.audio_web` and Windows through `std.audio_win` (WASAPI), both under `!audio`; the other systems (CoreAudio, ALSA, AAudio, AVAudioEngine) are planned, so there a program takes blocks with `render` and writes them somewhere (a WAV file).

```siqod run
let m = audio.Mixer.new(8000)
let coin = audio.blip(600.0, 1200.0, 0.1)
print(coin.frames())
let v = m.play_with(coin, 0.8, -0.5, false)
let block = m.render(4)
print(block.to_list())
print(m.playing())
v.stop()
print(m.playing())
let wav = audio.tone(440.0, 0.01).to_wav()
print(wav.len())
match audio.Sound.from_wav(wav) {
    ok(s) => print("{s.rate} Hz, {s.channels} channel, {s.frames()} frames")
    err(e) => print("{e}")
}
match audio.Sound.from_wav(Bytes.of([1, 2, 3])) {
    ok(_) => print("read")
    err(e) => print("{e}")
}
```

```output
4410
[0, 0, 248, 143, 496, 287, 745, 430]
1
0
926
44100 Hz, 1 channel, 441 frames
Truncated
```

```
sounds    audio.tone(freq,secs) sine | square(freq,secs) | noise(freq,secs) fading | blip(from,to,secs) square that slides -> Sound (44100 Hz mono)
synth     audio.Synth.new(audio.Wave.Square|Sine|Triangle|Saw|Noise, freq, secs) .slide_to(freq_end) .with_volume(0.0..1.0) .with_duty(0.0..1.0)
          .adsr(attack,decay,sustain,release) (seconds, a level) .sound() | .render(rate) -> Sound; secs includes the release
files     audio.Sound.from_wav(bytes) -> Res[Sound, audio.Err{Bad(Str) Unsupported(Str) Truncated}]   sound.to_wav() -> Bytes (16 bits)
          reads PCM 8 (unsigned), 16, 24, 32, float 32 and 64, mono or stereo, extensible, odd chunks; sound.rate .channels .frames() .seconds() .scaled(gain)
mixer     m = audio.Mixer.new(rate)   v = m.play(sound) | m.play_with(sound, volume, pan -1.0..1.0, looped) | m.play_loop(sound) | m.tone(freq,secs)
          v.stop() v.is_playing() v.set_volume(x) v.set_pan(x)   m.set_volume(x) m.stop_all() m.playing()   at most 32 voices, the oldest give way
          m.play_pull(rate, channels, volume, pan, |n| -> Buf[I16]) -> Voice: a voice fed by a source (n frames wanted, an empty buffer ends it); music files: `siq topic ogg` (`ogg.play`)
          m.render(frames) -> Buf[I16] interleaved left,right (a voice that ends is removed); audio.wav_bytes(rate, 2, buf) / audio.pcm_bytes(buf)
world     l = audio.listener2(x, y) | audio.listener(x, y, z) (its right ear is +x)   l.at(x,y,z)  l.facing_right(rx,ry,rz) (= audio.cross(forward, up))  l.moving(vx,vy,vz, doppler 0.0 off, 1.0 real)  speed of sound l.speed (343.0)
          e = audio.emitter2(x, y) | audio.emitter(x, y, z)   e.with_falloff(audio.Falloff.Flat|Inverse|Squared|Linear, ref_dist, max_dist)  e.moving(vx,vy,vz)  e.at(x,y,z)   field e.factor (fall speed, 1.0)
          m.set_listener(l)   v = m.play_at(sound, volume, looped, e)   v.set_emitter(e) (move it between blocks)   au.play_at(..) au.set_listener(l) on the browser's and Windows' handles
          audio.hear(l, e) -> Heard{left, right, pitch, distance}   audio.mix_positional([audio.source(sound, e) | audio.Source{sound, at, start, volume, looped}], l, frames, rate) -> Buf[I16]: pure, the same bytes on every target
browser   use std.audio_web   au = audio_web.start() !audio   au.play(sound) au.play_with(..) au.play_loop(..) au.tone(f,s) au.set_volume(x) au.stop_all() au.ready() au.playing()
windows   use std.audio_win   au = audio_win.start() !audio (never fails: no device = silent handle)  audio_win.open() -> Res[Audio, Str]  audio_win.silent(why)
          same play/play_with/play_loop/tone/set_volume/stop_all/playing as the browser's; au.is_live() au.why() au.close()
          numbers of the stream: au.frames_written() frames_played() pulls() padding() buffer_frames() latency_ms() peak()
```

- A `Mixer` is a handle: a copy is the same mixer. `render` is the only thing a backend needs; blocks of any size give the same samples (a sound that starts between two blocks starts at the next one).
- Browser: the page keeps silent until the person's first key press, click or tap (browsers require it); `au.play` before then drops the sound. Start sounds from handlers (`web.window_on("keydown", ...)`, `web.frame_loop`; a handler may perform `!web` and `!audio`, any other effect in it is E0488), never wait for the sound to end. The package lists `audio` (and `web`) in `[caps]`, and `main` is `!web !audio`. `M` muting is `au.set_volume(0.0)`. In the page `window.siq.audio` has `state`, `mode` (`worklet` or `script`), `pulls`, `frames`, `peak`, `time` for tools that look. It is `--target wasm --web` only: on the interpreter or natively the call is refused.
- Windows: `audio_win.start()` opens the default output in WASAPI shared mode, event driven, on a thread of its own that pulls blocks from the `Mixer` (a `Mixer` is locked, so `play` from the program's thread is safe while the audio thread pulls); the system converts 16-bit stereo at 44100 Hz to the device's format, and the buffer is 30 ms (`latency_ms()`). With no output device (a server, a busy device, no endpoint) `start` gives a silent handle (`is_live()` false, `why()` says why, `play` drops the sound) so a game runs silently; `open` answers `err`. Call `au.close()` before the program ends if it should stop the stream itself (the process ending does too). Handlers of `std.window` may not play (`!ui` only): note the event, play in the frame closure. The package lists `audio` in `[caps]`; `examples/audio_test` plays nine blips on the number keys.
- Sounds for games need no files: `audio.Synth.new(audio.Wave.Square, 440.0, 0.1).slide_to(880.0).with_volume(0.3).sound()` is a coin; `audio.noise(900.0, 0.3)` a thud (low `freq`) or hiss (high); a falling `Saw` slide a lost life. Make each `Sound` once (at start) and `play` it many times (a `Sound` is cheap to copy).
- Volume is a factor, 1.0 is the sound as it is; several loud voices add up and the mix is cut at full scale (keep voices at 0.2 to 0.5). Pan -1.0 is all left, 1.0 all right (equal power). A sound is resampled by linear interpolation when its rate is not the mixer's.
- Positional sound (5.12n): the side is `dot(to the emitter, right ear) / distance` through the equal-power pan, the volume the fall model (full volume inside `ref_dist`, none below `max_dist` for `Linear`, `Inverse` is `ref / (ref + factor (d - ref))`), the pitch the Doppler shift of OpenAL (kept between 1/4 and 4). Only sums, products and square roots are used (no `sin`), so the bytes are the same everywhere; the golden scene `world` pins them. A voice's gains are worked out once for each `render` block and held (as `set_pan` is): move the listener and the emitters between blocks, in blocks of about a frame. A sound behind the listener sounds as one in front (two ears do not tell). No reverb, occlusion or HRTF. The device backends play `render` as before; hearing it is the person's check.
- The tests never touch a sound card; hearing is the user's check. `siq test`-style tests of a game's sounds look at the events of the rules (breakout's `g.sfx`), not at the mixer.
- Limits: a block of a mix (`Mixer.render`, `mix_positional`) or a synthesized sound is at most `audio.MAX_FRAMES` (2^26) frames and traps for more; `audio.wav_bytes` takes a rate of 1 to `audio.MAX_RATE` (768000, as `from_wav` reads) and 1 or 2 channels.
