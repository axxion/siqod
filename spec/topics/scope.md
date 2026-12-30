# Topic: scope

`with v { .. }` and `with x = v { .. }` call `v.exit()` (trait `Scope`: `fn exit(mut self)`) on every way out of the block: its end, `return`, `break`, `continue`, `?`. A trap runs no `exit`, and a cancelled task runs only the ones that cannot wait (W0026). Where a cancel stops a call that was lent a variable or a place (`mut`), they find there what it held before the call. Write `impl Scope for T` for a type of yours.

`exit` is the same on every way out. A type that must end differently after a failure also writes `fn exit_err(mut self)`: it runs just before `exit` when `return`, `?`, `break` or the block itself gives an `err`, or a cancel stops the task (not for `none`, nor for an `err` handled in the block). It has only effects that `exit` has. It notes the failure in `self`, or ends the value at once: when `exit` can wait, a cancel runs `exit_err` alone.

```siqod
struct Tx{done:Shared[Str],bad:Bool}
impl Scope for Tx{
fn exit_err(mut self){
self.bad=true
}
fn exit(mut self){
self.done.set(if self.bad{"rolled back"}else{"committed"})
}
}
```

`with x = make() { .. }` ends `x` itself. `with v { .. }` ends a copy of `v` taken at the start: the same resource for a handle. A value that changes as it is used keeps what it was then, so what `reload.Plugin`, `asset_fs.Watcher` or `asset_fs.Notifier` makes inside such a block may stay until the program ends: write `with x = v { }` and use `x`. After the block a closed `asset_fs.Notifier` is not active and reports nothing, and a closed `ffi.Lib` (a `reload.Plugin`'s too) gives no symbol.

## What leaving the block does

A copy of a handle is the same resource: after the block every copy is closed, and closing again does nothing.

| Type | `exit` |
|---|---|
| `fs.File`, `fs.BufWriter`, `sqlite.FileDb`, `sqlite.Pager` | closes; a flush or close that fails stops the program. A `Pager` drops a transaction that was not committed |
| `fs.TempFile`, `fs.TempDir` | closes and removes (failures ignored) |
| `sqlite.Rw` | closes; a transaction in progress is dropped. `sqlite.Tx` rolls back unless `commit` ran |
| `net.Conn`, `net.Listener`, `net.Udp`, `netplay.UdpTransport`, `net.Group` | closes |
| `tls.Conn`, `tls.Half`, `pg.Conn`, `http.Client`, `http.Upgraded` | says goodbye (`close_notify`, Terminate) and closes; after an `err` or a cancel it closes the socket at once, so the peer sees a stream cut short. An `http.Client` closes the connections it keeps |
| `ws.Conn` | close handshake with code 1000; after an `err` or a cancel it closes the socket at once |
| `http.Server` | stops accepting |
| `ws.Reader`, `ws.Writer`, `ws.Server` | close handshake with code 1000 (a `Writer` only sends the frame), also when the block failed; stops accepting. The result of the handshake is not reported |
| `web.Socket`, `web.Source`, `web.Watch`, `web.Element`, `web_task.Stream` | closes, stops, releases the handle, aborts what has not ended |
| `proc.Child` | ends the program if it runs |
| `task.JobPool` | waits for the jobs and joins the workers |
| `mmap.Mapped`, `gguf.Gguf`, `safetensors.Model`, `reload.Plugin`, `asset_fs.Watcher`, `asset_fs.Notifier` | gives the mapping, library or notifier back |
| `ffi.Lib`, `ffi.Image`, `perf.Counters`, `steam.Api`, `audio_win.Audio` | unloads, frees, closes, shuts down, stops |
| `gpu.Buffer`, `gpu.Texture`, `vulkan.Device`, `gpusort.VkSort` | destroys (what a device made is destroyed inside its block) |

Copies of a `tls.Conn` or `ws.Conn` may be used by several tasks: what each sends goes out whole, what arrives goes to one reader. A `pg.Conn` runs one operation at a time: another task's is refused (`Err.Param`) while one runs. Copies of an `http.Client` have settings of their own and share the kept connections; an `https` one is used again only under the `tls_options` it was made with, an HTTP/2 one also only under the same `h2_options` and `max_body`.

Not a `Scope`: `netplay.Client` counts its packets in the value, so ending an old copy would seal twice with one nonce; `lightgpu.Lit` replaces its images as it renders, so an old copy would destroy them twice. Close them by their own name: `defer c.disconnect()`, `defer lit.destroy()`. On purpose: `http.Writer.end` and a `task.Channel` or `Hub` `close` say that the output is complete, which a block left by `?` must not say; a `web.Abort` cancels; `uefi.File` and `uefi.MemoryMap` have no guard against a second close, and the map outlives `exit_boot_services`.

```siqod
use std.net
fn hello(host:Str)->Res[(),net.Err]!net{
with c=net.connect(host,7)?{
c.write_line("hello")?
}
ok(())
}
```
