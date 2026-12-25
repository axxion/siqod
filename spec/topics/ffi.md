# Topic: ffi (C interop, raw memory)

```siqod
@link("m")
extern"c"{
fn cbrt(x:Float)->Float
}
@layout(c)
struct Pair{
a:I32
b:I32
}
fn foreign(x:Float)->Float!ffi!unsafe{
unsafe{
let p:Ptr[Pair]=Ptr.alloc(1)
p.write(Pair{a:1,b:2})
let sum=p.read().a+p.read().b
p.free()
cbrt(x)+sum.to[Float]()
}
}
```

- `extern "c" { fn name(..)->T }` declares C functions with the symbol's spelling; a trailing `...` makes one variadic (the extra arguments are numbers, `Bool`, `Char` or `Ptr`; `E0438` otherwise). `@link("name")` picks the library (`name.dll`, `libname.so`); the default is the C runtime. The types are numbers, `Bool`, `Char`, `Ptr[T]`, `@layout(c)` structs and `Opt[Ptr[T]]`, a pointer that may be null (`none` is null, as a result and as an argument); any other is E0476.
- Calls need `unsafe { }` and `!ffi !unsafe` in the caller. Foreign calls and `Ptr.of` need a native build (`siq build`): the interpreter (`siq run`) refuses them. The checks of `Ptr` (a read or write out of range, a use after `free`) exist only in the interpreter: a native build does what the machine does. A `@fnptr` function is declared inside `extern "c" { }`, without a body. Linux programs that call C are dynamic executables.
- `Ptr[T]`: `Ptr.null()`, `Ptr.alloc(n)`, `p.read()`, `p.write(v)`, `p.offset(n)`, `p.free()`, `p.is_null()`, `p.addr()`. `s.to_c()` and `Str.from_c(p)` copy text across and trap on a NUL inside or bad UTF-8; for any bytes `b.to_c()`, `Bytes.from_c(p)` (`.text()`, `.text_lossy()`). `T` is a number, `Bool`, `Char`, `Ptr` or a `@layout(c)` struct (`@packed` removes padding).
- `@layout(c)` structs (fields: numbers, `Bool`, `Char`, `Ptr` or other `@layout(c)` structs, laid out inline; a C array `T a[3]` is the field `a: Array[T, 3]`) cross by value as arguments and results of `extern "c"` functions and `@fnptr` calls, and as parameters and results of `@export(c)` functions, with the registers, stack and copies the platform's C convention uses (Win64, System V, AAPCS64 on Linux, Android and Darwin; verified against `cl`, `gcc` and `clang` on random shapes). Not `@packed` structs and not through a variadic function (checked when built).
- `@export(c)` makes a Siqod function callable from C (any number of parameters; `Ptr.of(f)` is its address). `siq bind header.h` writes bindings (`siq topic cheader`). On `--target wasm` an `@export` function is an export of the module for any host (numbers, `Bool`, `Char`, `Str`, `Bytes`; `Ptr` and structs are `E0527`): `siq topic targets`.
- **The floating-point environment is the default whenever Siqod code runs.** A library or a driver may leave flush-to-zero, denormals-are-zero or another rounding mode set (MXCSR, FPCR); the program checks after every foreign call (and `ffi.open`), at the entry of a callback and at start, and sets the default again if it differs (about 4 ns a call), so subnormals and roundings are the same bits as on the interpreter. What the library set is not given back to it. `wasm` and RISC-V have nothing to guard.
- Attributes: `@layout(c)`, `@packed`, `@align(N)`, `@inline`, `@cold`, `@interrupt`, `@export` (`@no_mangle` and `@section` are refused, E0531: a name a C program looks up is `@export(c)`).
- `wasm` refuses C calls and `Ptr`, `freestanding` and `uefi-x86_64` refuse C calls and `Ptr.of` (`E0218`; `Ptr.alloc`, `Ptr.from_addr` and the reads and writes work there); an Android app may link only the NDK's public libraries (libc, libm, libdl, liblog, libandroid, libz).
- Example with a real library: `examples/sqlite.sq` (Windows `@link("winsqlite3")`, Linux `libsqlite3.so.0`).

## `std.ffi`: libraries found at run time, unions

```
match ffi.open("vulkan-1") {                      // Res[ffi.Lib, Str]: err("cannot load `vulkan-1`: ...") when it is not there
    ok(lib) => match lib.symbol("vkCreateInstance") {   // Opt[Ptr[U8]]
        some(p) => call_create(p, ...)            // a `@fnptr` function takes the address first
        none => ...
    }
    err(e) => print(e)
}
```

- `ffi.open(name)` and `lib.symbol(name)` are `!ffi !unsafe`; `lib.close()` unloads (`LoadLibraryA`/`GetProcAddress`, `dlopen`/`dlsym`: a name `"user32"`, `"libvulkan.so.1"`, `"libvulkan.1.dylib"` or a path). A library named by `@link` is static: a missing one fails the start.
- A C union is a byte image: `let img = ffi.Image.new(16)`, `img.set_f32(0, r)`, `img.set_u32(4, n)`, `img.f32(0)`, `u8 u32 i32 i64 u64 f32 f64` (byte offsets; outside traps), `img.ptr()` is its `Ptr[U8]`, `img.free()`. Inside a `@layout(c)` struct a union is a field of the array type of its widest member (`raw: Array[U32, 4]`) read and written with `F32.bits()` / `F32.from_bits(n)` and `Float.bits()` / `Float.from_bits(n)`.

## A library of your own: `siq build --lib`

`siq build lib.sq --lib` writes a shared library of the `@export(c)` functions: `--target windows` a DLL, `linux` a shared object (`ET_DYN`, `.so`), `macos` a dynamic library (`.dylib`, signed ad hoc as executables are); the host's own by default. A file or package with no `main` is fine (`main` is left out). Any program loads it (`LoadLibrary`, `dlopen`, Python `ctypes`, `ffi.open`) and calls the exports by name with the C convention.

```siqod
@export(c)
pub fn scale(x: Float, k: Float) -> Float {
    x * k
}
```

- **What crosses.** What `@export(c)` takes (E0476): numbers, `Bool`, `Char`, `F32`, `Ptr[T]`, `@layout(c)` structs by value; no `Str`, `List`, `Opt` or closure. The name is the last part of the function's name; two with one name, or `siq_trap_count`, `siq_trap_message`, `siq_live_objects`, are errors. The library may call C (`extern "c"`, bound when it loads).
- **Who allocates, who frees.** A library has its own runtime (allocator, counts, scheduler). Memory it makes (`Ptr.alloc` in an export) is freed by the library, by an export you write (`release(p)`), never by the host's `free`; a buffer of the host is filled through a `Ptr[U8]` and a length, and the library keeps no pointer to it after the call. State that must outlive a reload lives in the host, in a `@layout(c)` struct both import from one file, passed in as `Ptr[State]`. Output (`print`) goes to the host's standard output.
- **Loading and unloading.** Attach does nothing (the arena is taken when first used); a library has no arguments or environment. Unloading (`FreeLibrary`, the last `dlclose`) gives the allocator's chunks back; blocks over 64 KiB still alive then are not, and macOS gives nothing back yet (not implemented).
- **A trap does not end the host** (x86-64 Windows and Linux). The entry of each export is a step that contains traps (as `--contain-traps`, always on in a library): an overflow, a division by zero, a failed index or `panic` in the call makes it return 0 (0.0, `false`) and the library records it: `siq_trap_count() -> Int` (since load) and `siq_trap_message() -> const char*` (the last, until the next). Compare the count before and after a call whose 0 is a possible answer. After a trap the library is suspect (its frames were not released): unload it and load it again. A stack overflow, a wild `Ptr` or out of memory still end the process (101 and the message), and on macOS (translated code) every trap does.
- **Threads.** One caller at a time: the entry takes an owner word (the same thread may enter again from a callback; another waits), so two host threads cannot share the allocator by mistake. A library cannot start threads (`par_map`, a pool: E0218): the thread is the host's. `siq_live_objects() -> Int` counts the heap objects alive (a leak test: equal before and after).
- **Two copies** load at once under two names, each with its own state. `--check-leaks` is refused (use `siq_live_objects`).

**Code reload without a restart.** The host loads a copy of the library and loads the next copy when the build writes the file again (Windows will not write over a loaded DLL; the build writes the original, nothing holds it). `reload.Plugin` (`std.reload`, effects `!fs !ffi !unsafe`) does it:

```
var logic = reload.Plugin.new("target/{reload.plugin_file("logic")}", 250)   // logic.dll, liblogic.so, liblogic.dylib
let _first = logic.load()                              // Res[(), Str]: err if the file is not there yet
match logic.poll_secs(dt) {                            // each frame: Res[Bool, Str]
    ok(true) => step = logic.symbol("step")            // a new version: take the addresses again
    err(e) => title(e)                                 // new file does not load (yet): the old one stays
    ok(false) => {}
}
```

Copies are in `.siq-reload` next to the library, one at a time; `close()` removes the last, and `load()` the ones a crashed host left. The same bytes are not loaded twice, a file half written is `err` and read again at the next look. Call the symbols through `@fnptr` functions; the state is the host's `Ptr[State]`. `examples/hotlib` is a host with the logic as a library; its test builds the logic 20 times while it runs.
