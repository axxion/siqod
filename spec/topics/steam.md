# Topic: steam (Steam peer-to-peer as a netplay transport)

`std.steam` (task 5.12f, game id C4): `std.netplay` over Steam's networking messages (`ISteamNetworkingMessages`), with no compile-time dependency on the Steamworks SDK. The SDK is not in the repository and nothing of it is copied: `steam_api64.dll`, `libsteam_api.so` or `libsteam_api.dylib` is opened when the program runs, so a machine without Steam gets an `Err`, never a failed start. Native only for the real Steam (the interpreter cannot call C); the fake Steam runs on the interpreter, natively and in wasm. The effect is `!net` (the module stands for the C calls, as `std.window` stands for `!ui`).

```siqod
use std.netplay
use std.steam

fn main() !net !io {
    match steam.open() {
        err(e) => print(e.text())          // no library, no Steam client, another SDK version
        ok(api) => {
            // Both sides use the same Steam channel number (3 here); a guest connects to the host's SteamID
            // with netplay.connect(steam.net(api, 3), steam.addr(host_id, 3), netplay.config()).
            var srv = netplay.listen(steam.net(api, 3), netplay.config())
            let events = srv.poll_now()        // once a frame, as over UDP
            print("{events.len()} events")
        }
    }
}
```

## What is there

- `steam.Backend`: what the transport needs from Steam: `local_id`, `pump` (callbacks), `send(to_id, channel, bytes)`, `receive(channel)`, `now_ms`, `random`.
- `steam.net(backend, channel) -> steam.Net[B]`: a `netplay.Transport`. Everything of netplay (three channels, reliability, fragments, encryption, tokens) runs on top; Steam only carries unreliable datagrams (`k_nSteamNetworkingSend_UnreliableNoNagle` + `AutoRestartBrokenSession`), so a lost one is netplay's to resend. One channel per connection, the same number on both sides (a reply goes to the channel the peer listens on).
- `steam.addr(id, channel)` is the `net.Addr` of a peer: host `steam#<SteamID64>`, port the channel; `steam.id_of(addr)` reads it back (`none` for an IP address). It is never an IP address, so nothing sends it to a socket; `server.addr_of(n)` shows who a client is.
- `steam.open() -> Res[steam.Api, steam.Err]` and `steam.open_library(name)`. `steam.library_name()` is the file name for the system. `steam.Err`: `NoLibrary(why)` (not found or not loadable), `MissingSymbol(name)` (the library has no such function: another SDK version), `NoSteam(why)` (Steam refused to start: no client running, no app id, no license). `e.text()` is a line for the log.
- `api.take_callbacks() -> List[(Int, Bytes)]`: Steam callbacks that are not session requests (id and parameter bytes, at most 256 kept). `api.shutdown()` ends Steam's API.

## What it calls

Flat C functions, each looked up by name with `ffi.open` and `Lib.symbol` and called through `@fnptr`: `SteamAPI_InitFlat` (SDK 1.59 and later; `SteamAPI_Init` before), `SteamAPI_ManualDispatch_Init`, `SteamAPI_GetHSteamPipe`, `SteamAPI_ManualDispatch_RunFrame`, `_GetNextCallback`, `_FreeLastCallback`, `SteamAPI_Shutdown`, `SteamAPI_SteamUser_v0NN` (the newest of v023 to v020 the library has) with `SteamAPI_ISteamUser_GetSteamID`, `SteamAPI_SteamNetworkingMessages_SteamAPI_v002` with `SteamAPI_ISteamNetworkingMessages_SendMessageToUser`, `_ReceiveMessagesOnChannel`, `_AcceptSessionWithUser`, and `SteamAPI_SteamNetworkingMessage_t_Release`. Structures are written and read at their byte offsets (`ffi.Image`): `SteamNetworkingIdentity` (136 bytes: type 16 = SteamID at 0, size 8 at 4, the SteamID64 at 8), `SteamNetworkingMessage_t` (data at 0, size at 8, the sender's identity at 16), `CallbackMsg_t` (user, id, parameter, size).

A first message from a peer you have no session with is held by Steam until the session request (callback 1251, `SteamNetworkingMessagesSessionRequest_t`) is answered: `pump` accepts every request, and the transport pumps whenever nothing waits, so a listening server needs only `poll`. The module dispatches callbacks itself (manual dispatch): do not also call `SteamAPI_RunCallbacks`; take the others with `take_callbacks`.

## Tests without Steam

`steam.fake() -> steam.FakeHub`: a Steam in memory with a virtual clock. `hub.user(id)` is a `Backend`; `hub.advance(ms)`, `hub.set_latency(ms)`, `hub.set_drop_every(n)` (every nth message lost), `hub.refuse(id, true)` (that player refuses sessions), `hub.counts()`, `hub.sessions()`. A message to a player who has not accepted the sender waits for that player's `pump`. The same program prints the same lines on every target (`compiler/tests/shipped/steam_fake.sq`).

```siqod
use std.netplay
use std.steam

fn frame(hub: steam.FakeHub, c: netplay.Client[steam.Net[steam.Fake]], s: netplay.Server[steam.Net[steam.Fake]]) !net {
    var cc = c
    var ss = s
    let _a = cc.poll(hub.now())
    let _b = ss.poll(hub.now())
    hub.advance(5)
}

fn main() !net !io {
    let hub = steam.fake()
    let s = netplay.listen(steam.net(hub.user(1), 0), netplay.config())
    let c = netplay.connect(steam.net(hub.user(2), 0), steam.addr(1, 0), netplay.config())
    frame(hub, c, s)
    print(hub.counts().0 >= 0)
}
```

## With the real Steam (what you do)

Install the Steamworks SDK yourself (it needs a Steamworks partner login and acceptance of Valve's terms; Siqod never downloads it) and put its redistributable next to the executable (`redistributable_bin/win64/steam_api64.dll`, `linux64/libsteam_api.so`, `osx/libsteam_api.dylib`). Run the game through Steam, or put `steam_appid.txt` (480 is Valve's test app, Spacewar) beside the executable with Steam running. A guest needs the host's SteamID64 (a lobby, an invite, or typed in). Two accounts on two machines are needed; the manual list is in `docs/tasks.md` (5.12f). Not done: achievements, stats, cloud saves, lobbies, overlay, rich presence (follow-ups).
