# Audio and gamepad test

A small window program to try sound and game controllers by ear and by hand (Windows).

```
siq build src/win_main.sq -o audio_test.exe
audio_test.exe
```

Keys 1 to 9 play nine different blips, 0 a burst of noise, Space a chord, M mutes, Escape quits. The window shows the state of the audio stream
(WASAPI through `std.audio_win`: buffer size and latency, frames written, pulls, the peak of the last block) and of every game controller (XInput
through `std.input_win`): the buttons that are down, both sticks, both triggers. A, B, X and Y of a pad play blips, the shoulders a low and a high
note, and the triggers drive the rumble motors. With no audio output the window says so and stays silent; with no pad it says that.

`src/app.sq` is the program, `src/win_main.sq` its entry (the same split as the games). `cargo test --release --test window the_audio_test` (from `compiler/`) checks that it builds; `--test audio_win` plays a scripted mix through the real
stream and reads its state, and `--test input` polls XInput.
