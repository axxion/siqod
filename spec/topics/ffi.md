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
- Calls need `unsafe { }` and `!ffi !unsafe` in the caller. Linux programs that call C are dynamic executables.
- `Ptr[T]`: `Ptr.null()`, `Ptr.alloc(n)`, `p.read()`, `p.write(v)`, `p.offset(n)`, `p.free()`, `p.is_null()`, `p.addr()`. `"text".to_c()` and `Str.from_c(p)` copy text across. `T` is a number, `Bool`, `Char`, `Ptr` or a `@layout(c)` struct (`@packed` removes padding).
- `@layout(c)` structs (fields: numbers, `Bool`, `Char`, `Ptr` or other `@layout(c)` structs, laid out inline; a C array `T a[3]` is the field `a: Array[T, 3]`) cross by value as arguments and results of `extern "c"` functions and `@fnptr` calls, and as parameters and results of `@export(c)` functions, with the registers, stack and copies the platform's C convention uses (Win64, System V, AAPCS64 on Linux, Android and Darwin; verified against `cl`, `gcc` and `clang` on random shapes). Not `@packed` structs and not through a variadic function (checked when built).
- `@export(c)` makes a Siqod function callable from C (any number of parameters; `Ptr.of(f)` is its address). `siq bind header.h` writes bindings.
- Attributes: `@layout(c)`, `@packed`, `@align(N)`, `@inline`, `@cold`, `@no_mangle`, `@section`, `@interrupt`, `@export`.
- `wasm` and `freestanding` refuse C calls and `Ptr` (`E0218`); an Android app may link only the NDK's public libraries (libc, libm, libdl, liblog, libandroid, libz).
- Example with a real library: `examples/sqlite.sq` (Windows `@link("winsqlite3")`, Linux `libsqlite3.so.0`).
