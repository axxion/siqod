# netplay_pong

A lockstep game over `std.netplay`, headless: two sides run the same rules and exchange only their inputs, tagged with the frame they are for, four frames ahead.

| File | What it is |
|---|---|
| `src/game.sq` | The rules, in whole numbers (two sides fed the same inputs stay equal): `siq test src/game.sq`. |
| `src/main.sq` | The host and a guest over a simulated network that loses 10% of the datagrams and jitters by 60 ms: both reach frame 600 in the same state and with the same history (a hash of every frame's state): `siq run src/main.sq`. |
| `expected.txt` | The three lines it prints, the same on the interpreter and in a native program (`compiler/tests/netplay_pong.rs`). |

Frame numbers are the game's business: the library carries bytes. A real game replaces `main.sq` with its window loop, builds the transport with `netplay.udp(..)` instead of `netplay.sim(..)` and keeps the rest. Rolling back and predicting (rather than waiting for the inputs) is a game's own code over the same channels.
