# Topic: uefi (`std.uefi`: the firmware's tables, for `--target uefi-x86_64`)

A loader or a first kernel asks the firmware for memory, the screen, the keyboard and the machine's tables, then leaves it. `use std.uefi` links only into `siq build --target uefi-x86_64` (`siq topic targets`); any other target and `siq run` refuse it with `E0218`. Every call returns the `EFI_STATUS` as a `Res[T, uefi.Status]` (`e.name()`, `e.code`; `Show` is `EFI_NOT_FOUND`). Effect: `!unsafe` (a call through a firmware pointer is that; a ceiling without it refuses the module; no `!uefi` effect, the target already says it). Test: `compiler/tests/uefi_std.rs` (fake firmware in the process) and `uefi_qemu.rs` (QEMU and OVMF).

```siqod
use std.uefi
@arena(0)
fn main()!unsafe{
match uefi.gop(){
ok(g)=>{
g.fb.fill(0x202020)
g.fb.fill_rect(10,10,100,50,0xFF0000)
io.print("{g.fb.width}x{g.fb.height} format {g.fb.format}")
}
err(e)=>io.print("no screen: {e}")
}
match uefi.wait_for_key(){
ok(k)=>io.print("key {k.unicode}")
err(e)=>io.print("{e}")
}
}
```

## Views

`@layout(c)` structs copy what the firmware holds (the offsets are the specification's, checked against a transcription of it): `uefi.system_table()` (`SystemTable`: `hdr`, `con_in`, `con_out`, `boot_services`, `runtime_services`, `number_of_table_entries`, `configuration_table`), `boot_services()` (44 function pointers, `Ptr[U8]`, `.addr()` is the address), `runtime_services()`, `TextInput`, `TextOutput`, `GraphicsOutput`, `GopMode`, `GopInfo`, `LoadedImage`, `SimpleFileSystem`, `ConfigurationTable`, `Time`, `InputKey`. Addresses are `U64`. `image_handle()`, `system_table_address()`, `loaded_image()`, `handle_protocol(handle, guid)`, `locate_protocol(guid)` (the first handle's), `locate_handles(guid)` (every handle that has the protocol, the buffer freed for you) (`uefi.guid("9042a9de-23dc-4a38-96fb-7aded080516a")` makes a `Guid`; `gop_guid()`, `loaded_image_guid()`, `acpi20_guid()` are there). Calls use the Microsoft x64 convention through one compiler primitive (a `@fnptr` call; `uefi.sys_call`).

## Memory

- `allocate_pages(n, kind)`, `allocate_pages_below(limit, n, kind)`, `allocate_pages_at(addr, n, kind)`, `free_pages(addr, n)`; kinds `LOADER_DATA` (kept across the exit) and the rest of `EFI_MEMORY_TYPE`.
- **The heap.** By default the heap is the 16 MiB arena in the image (`@arena(bytes)` on `main` changes it). `@arena(0)` takes none: the image is small and the heap is taken from `AllocatePages` (`LOADER_DATA`, zeroed by the runtime) in regions of at least 4 MiB when the one in use is full (`heap_is_pool()`, `heap_regions()`: at most sixteen are listed). The pages stay the program's after `exit_boot_services`; the heap then takes no more (`out of memory`), so leave room first.
- `get_memory_map()` gives a `MemoryMap` (`len`, `get(i)`, `entries()`, `bytes()`, `key`, `desc_size`, `free()`): the records are `desc_size` bytes apart (48 in OVMF, not 40). The buffer is made with room for the allocation itself and made again, larger, on `BUFFER_TOO_SMALL`. The key is good until the next allocation of pages.
- `exit_boot_services()` is the loop the specification asks for: map, call with its key, on a stale key map again (eight tries), no allocation between a map and its call. It sets the word the runtime checks. **Afterwards**: allowed are running, memory the program owns, the framebuffer, the configuration tables, the runtime services (`get_time`, `reset_system`, variables); not allowed are boot services, the console and the keyboard: the calls here give `UNSUPPORTED`; `io.print` goes to COM1 (below). The firmware's stack is memory the OS may take: move to your own soon.

## Screen, keys, tables

- `gop()` finds the Graphics Output Protocol of the first handle (`gop_of(handle)` that of one handle, with `locate_handles(gop_guid())` every screen: a laptop with two graphics chips has two): `g.fb` is a `Framebuffer` (`base`, `size`, `width`, `height`, `stride` in pixels, `format` `PIXEL_RGBX` 0 or `PIXEL_BGRX` 1 (`PIXEL_BIT_MASK` is packed by its masks; `PIXEL_BLT_ONLY` has no linear store: use `blt_*`), masks). `put_pixel(x,y,0xRRGGBB)`, `pixel`, `fill_rect` (clipped), `fill`, `checksum()`. It is the card's memory read and written by address, not a `Buf`. `g.set_mode(n)` gives a new `Gop`; `g.query_mode(n)` says what mode `n` is (`ModeInfo`) without setting it.
- **Blt** (any mode, `BLT_ONLY` too; colors are `0xRRGGBB`): `g.blt_fill(rgb,x,y,w,h)`, `blt_to_video(pixels,w,h,x,y)`, `blt_from_video(x,y,w,h)->List[Int]`, `blt_video(sx,sy,dx,dy,w,h)`. A `BIT_MASK` pixel is packed by the masks of the mode (a channel of fewer than 8 bits holds the high bits, one of more is scaled so that 255 is full).
- `read_key()` (`some(key)` or `none`), `wait_for_key()` (`WaitForEvent` on `ConIn`); a `Key` has `scan_code` and `unicode`. `stall(us)`, `set_watchdog(0)`, `get_time()`, `reset_system(RESET_SHUTDOWN, 0)`.
- `acpi_rsdp()` (the ACPI 2.0 entry, else 1.0), `config_table(guid)`, `read_bytes(addr, n)`.
- `boot_info()` and `exit_with_boot_info()` give a `BootInfo` of plain data: `map_bytes` (the records as the firmware wrote them, `desc_size` apart: the layout `os/libs/boot_parse` parses), `desc_size`, `desc_version`, `map_key`, `entries` (`kind`, `phys_start`, `virt_start`, `num_pages`, `attr`), `fb: Opt[Framebuffer]`, `rsdp`.

## The stack

The firmware's stack is about 128 KiB with no guard page; the application starts some way into it. Each function that calls something compares `rsp` with a limit set at the entry (`stack_budget()`, 64 KiB below the entry's stack pointer) and traps with `stack overflow: recursion too deep for the firmware's stack` (status 0x65 with the error bit) instead of writing over the firmware. `stack_left()`, `set_stack_budget(bytes)` (at least 8 KiB). The limit starts relative to the entry's stack pointer; after the kernel moves to a stack of its own (`x86.fn_addr` and `x86.enter_user`) it sets `set_stack_limit(low_end + margin)` first (`set_stack_budget` would measure from the entry again; `stack_budget()` does not follow) (the exact `rsp` below which a call traps; give 8 KiB of room under it), reads it with `stack_limit()`, or turns the check off with `disable_stack_check()` (the limit is 0). A kernel that does not switch stacks changes nothing. Cost: a `cmp` and a branch per call-making function. Interrupt stacks: `siq topic stack`.

## Files, events, variables

- **Files** (the volume the image came from, the EFI system partition): `open_volume()` gives the root `File`; `f.open(path, mode)` (`OPEN_READ`, `OPEN_WRITE`, `OPEN_CREATE`; `\` or `/` separates), `f.info()` (`FileInfo`: `file_size`, `attribute`, `name`, `is_directory()`), `f.size()`, `f.read(n)`, `f.read_all()`, `f.read_to(addr, n)` (into pages from `allocate_pages`: a program loaded where it will run), `f.write(bytes)`, `f.position()`, `f.set_position(p)`, `f.close()`. `uefi.read_file("kernel.bin")` does all of it in one call. Not here: listing a directory, `Delete`, `SetInfo`.
- **Events and timers**: `create_event(EVT_TIMER)`, `set_timer(ev, TIMER_RELATIVE, ticks_100ns)`, `timer_event(ms, periodic)`, `check_event(ev)` (`ok(true)` signaled), `wait_for_events([ev, ...])` (the index), `signal_event`, `close_event`. No notification functions: the firmware would call into the program at a raised priority in its own convention, which a function of this language cannot be given yet; poll or wait.
- **Variables** (runtime services, so after the exit too; the firmware decides what it lets a runtime write: OVMF takes a non-volatile variable, not a volatile one): `get_variable(name, vendor)` (two calls inside: size, then data; `Variable{attributes, data}`), `set_variable(name, vendor, attrs, data)` (empty data deletes), `global_variable_guid()`, `VARIABLE_NON_VOLATILE | VARIABLE_BOOTSERVICE_ACCESS | VARIABLE_RUNTIME_ACCESS`.
- **`set_virtual_address_map(m)`** (once, after the exit; `UNSUPPORTED` before): `m` is the exit's map with `m.set_virtual_start(i, addr)` called for every entry that has `MEMORY_RUNTIME`; `set_virtual_address_map_identity(m)` keeps virtual = physical. A remap needs page tables the kernel has made and loaded first (its work, not the library's).

## Text after the exit

`io.print` and `io.write` go to COM1 (0x3F8) once `exit_boot_services` has succeeded: the 16550 is programmed at the first byte (115200 baud, 8N1), each line feed is sent as carriage return and line feed, each byte waits for the transmitter at most 65536 polls (a machine with no port loses the text and does not stop). `uefi.set_serial_after_exit(false)` writes nothing after the exit (default `true`). Cost: 240 bytes of code in every UEFI image that prints (8445 to 8685 for one `io.print`); before the exit nothing changes. `use std.serial` writes the same port by hand (`siq topic x86`), also from a handler.
