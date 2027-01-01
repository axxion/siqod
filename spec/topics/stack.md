# Topic: stack

The stack of the x86-64 images without an operating system (`freestanding`, `x86_64-none`, `uefi-x86_64`). No page under it faults, so the compiler checks it: every function that calls something compares its frame with a **limit**, one word of the image, and traps with `stack overflow: recursion too deep for the stack of the image` (`... for the firmware's stack` under UEFI), the trace and status 101, before it writes below. A large frame is compared before it is taken. (`freestanding-riscv32` has the same check; `freestanding-riscv64` has a guard region and traps with the same words.)

| target | the stack | its size |
|---|---|---|
| `freestanding` | the image's own: the entry leaves the caller's and comes back to it | 1 MiB |
| `x86_64-none` | the program's own, in its zero-filled segment: what the kernel gives is not used | 128 KiB |
| `uefi-x86_64` | the firmware's (`siq topic uefi`) | 64 KiB below the entry |

The report runs on a stack of its own, so it needs nothing of the full one. An overflow of an interrupt stack (below) has the message and the status; its trace may be missing. Recursion of 10,000 small calls fits 1 MiB, not the other two.

## Another stack

`std.x86` has the limit (`!ring0 !unsafe !noalloc !nopanic`; `freestanding` and `uefi-x86_64`; under UEFI it is the word of `uefi.set_stack_limit`):

- `stack_limit() -> U64`.
- `set_stack_limit(lowest:U64)`: call it before going on on another stack (`enter_user`), with the new stack's low end plus 8192: the room for what is not checked (a frame up to 256 bytes, a routine of the runtime, the registers of an interrupt). Without it a stack below the old one traps at the first call and one above it is not checked.
- `set_stack_limit(0)` turns the check off: for stacks with an unmapped page under them, and for an image that runs on several processors at once (the word is one for all).

```siqod
use std.x86

fn on_new_stack() !ring0 !unsafe {
unsafe {
x86.out8(0xF4, 21)
}
}

fn switch_to(base:U64, size:U64) !ring0 !unsafe {
unsafe {
x86.set_stack_limit(base + 8192)
x86.enter_user(x86.fn_addr(on_new_stack), base + size - 8, x86.read_rflags(), x86.read_cs().to[U64](), x86.read_ss().to[U64]())
}
}
```

## Interrupts

An `@interrupt` handler on the interrupted stack has its limit. When the processor changes stacks (an entry of the interrupt stack table, or `rsp0` from another ring), the compiler's entry sees it and gives the handler a limit of its own until it returns: that stack is taken to be 4096 bytes, less 1 KiB of room.

- `set_interrupt_stack(bytes:U64)` says how large those stacks are (the smallest, when they differ). A handler that goes deeper than about 2.5 KiB on a larger stack needs it, or it traps. `0xFFFFFFFFFFFFFFFF` turns the check off in such handlers.
- A limit of 0 stays 0 in a handler. A `@naked` entry is not checked and sets no limit: what it calls is held to the limit in force.
