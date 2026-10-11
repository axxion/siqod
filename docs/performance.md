# Performance

`bench/perf/run.py` compiles each workload natively and compares it with the same program in Python (best of three; Windows, this machine, 2026-10):

| workload | Siqod | Python | speedup |
|---|---|---|---|
| nested loops, 16 M iterations | 0.042 s | 1.44 s | 35x |
| `fib(32)` | 0.025 s | 0.31 s | 12.6x |
| 5 M small structs allocated and freed | 0.060 s | 1.08 s | 18x |
| 200 000 formatted strings | 0.022 s | 0.18 s | 8.3x |
| word counts over 300 000 words | 0.191 s | 0.24 s | 1.2x |
| sort 300 000 integers | 0.219 s | 0.36 s | 1.6x |

Three changes came out of measuring:

- **Allocator.** Windows called `GetProcessHeap` and `HeapAlloc` per object. It now uses size-class free lists over 1 MiB `VirtualAlloc` chunks, as Linux always did: 3.3 times faster on allocation-heavy loops.
- **Fields updated in place.** `self.items.push(x)` loaded the field (one more reference), so the push saw a shared list and copied it: quadratic, 60 000 pushes took 9.7 s, and `Map.insert` over 5 000 keys 8.3 s. A field load that is followed by a consuming update and a store back (`take_field`/`put_field`) now takes the reference over when the struct is unique and copies only when it is shared: 0.06 s and 0.19 s.
- **Interpreter.** It copied a list on every `push` because every value stayed referenced by its slot. Arguments that nothing reads afterwards are now handed over: building a 200 000-element list takes 1.2 s in a debug build instead of minutes.

The interpreter still copies on field updates (it is for checking, not for speed), and an object that dies is not yet reused for the next allocation of its size.
