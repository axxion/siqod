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

- `extern "c" { fn name(..)->T }` declares C functions with the symbol's spelling; a trailing `...` makes one variadic (the extra arguments are numbers, `Bool`, `Char` or `Ptr`; `E0438` otherwise). `@link("name")` picks the library (`name.dll`, `libname.so`); the default is the C runtime.
- Calls need `unsafe { }` and `!ffi !unsafe` in the caller. Foreign calls and `Ptr.of` need a native build (`siq build`): the interpreter (`siq run`) refuses them. The checks of `Ptr` (a read or write out of range, a use after `free`) exist only in the interpreter: a native build does what the machine does. A `@fnptr` function is declared inside `extern "c" { }`, without a body. Linux programs that call C are dynamic executables.
- `Ptr[T]`: `Ptr.null()`, `Ptr.alloc(n)`, `p.read()`, `p.write(v)`, `p.offset(n)`, `p.free()`, `p.is_null()`, `p.addr()`. `"text".to_c()` and `Str.from_c(p)` copy text across. `T` is a number, `Bool`, `Char`, `Ptr` or a `@layout(c)` struct (`@packed` removes padding).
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
