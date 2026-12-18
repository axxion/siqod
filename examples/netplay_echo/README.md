# netplay_echo

An echo service over `std.netplay`: a server and a client in one package, and the same exchange in one process over the simulated network.

| File | What it is |
|---|---|
| `src/server.sq` | The server: `siq run src/server.sq -- 7777` listens on UDP port 7777 and sends every message back on its channel. |
| `src/client.sq` | The client: `siq run src/client.sq -- 127.0.0.1:7777 hello world` connects, sends each word on the reliable channel, prints the echoes, disconnects. |
| `src/main.sq` | Both in one process over `netplay.sim` (20 ms of latency, 5% loss, jitter), the same output every run: `siq run`. |

The programs call `poll_now()` every 2 ms; a game calls it once a frame, and `send` queues a message for the next `poll`.
UDP sockets need a native program: build with `siq build src/server.sq` and `siq build src/client.sq` and run the executables (the interpreter has no UDP until its next release; the simulator runs anywhere, also in a page).
