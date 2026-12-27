# Topic: cheader (C headers into Siqod declarations)

`siq bind FILE.h [-o OUT.sq] [--link LIB] [--os linux|macos|windows] [-D NAME[=VALUE]]... [-I DIR]...` reads a C header and writes the Siqod that declares it: `extern"c"` functions, `@layout(c)` structs, type aliases and constants (`std.cheader`, pure Siqod: no C compiler, no C library). A construct Siqod cannot declare is skipped and reported with its line, never written as something else: the notes are `//` lines at the top of the output and the error output. Check the result with `siq check`; the text is in the layout of `siq fmt`.

```siqod run
use std.cheader

fn main() {
    let header = "#define MAX_PTS 8\ntypedef struct pt \{ int x, y; } pt;\nenum mode \{ FAST, SAFE = 4 };\nint area(pt p, enum mode m);\nvoid *grow(void *p, size_t n);\nlong double precise(void);\n"
    let out = cheader.bindings(header, cheader.options("linux"))
    for line in out.text.lines() {
        if not line.starts_with("//") {
            print(line)
        }
    }
    print(cheader.notes_text(out))
}
```

```output
pub const MAX_PTS:I32=8
pub const FAST:I32=0
pub const SAFE:I32=4
pub type Mode=I32
@layout(c)
pub struct Pt{
pub x:I32
pub y:I32
}
extern"c"{
pub fn area(p:Pt,m:Mode)->I32
pub fn grow(p:Ptr[U8],n:U64)->Ptr[U8]
}
line 6: `long double` has no Siqod type: skipped
```

Use the file as a module (`siq bind zlib.h --link z -o src/zlib.sq`, then `use pkg.zlib`) or paste it. Structs, aliases and constants are items of the module (`zlib.ZStream`, `zlib.Z_OK`); the extern functions are global, called by name.

```siqod
@link("z")
extern"c"{
pub fn crc32(crc:U64,buf:Ptr[U8],len:U32)->U64
}
fn checksum(text:Str)->U64!ffi!unsafe{
unsafe{
let p=text.to_bytes().to_c()
let sum=crc32(0,p,text.byte_len().to[U32]())
p.free()
sum
}
}
```

## C to Siqod

| C | Siqod |
|---|---|
| `char`, `unsigned char`; `signed char` | `U8`; `I8` (plain `char` is the text byte) |
| `short`, `int`, `long long` (and `unsigned`) | `I16 U16`, `I32 U32`, `I64 U64` |
| `long`, `unsigned long`; `wchar_t` | `I64 U64` (`I32 U32` on `--os windows`); `I32` (`U16` on windows) |
| `size_t`, `ssize_t`, `ptrdiff_t`, `intptr_t`, `int32_t`, `bool`, `_Bool` | `U64`, `I64`, `I64`, `I64`, `I32`, `Bool` (the names of `stdint.h`, `stddef.h`, `stdbool.h` are known) |
| `float`, `double` | `F32`, `F64` |
| `T *`, `T a[]` parameter | `Ptr[T]` |
| `void *`, `char *`, `FILE *` | `Ptr[U8]` |
| a function pointer `R (*)(A, B)` | `Ptr[\|A,B\|->R]`; `Ptr[U8]` if variadic, `()` (parameters left open) or a type that cannot be passed by value |
| `T a[N]` member; `T a[M][N]` | `Array[T,N]`; `Array[T,M*N]` (noted) |
| `struct s { .. }`, `typedef struct { .. } s` | `@layout(c) pub struct S`, members in order; `@packed` for `packed` and `#pragma pack(1)` |
| `struct s;` (incomplete), `typedef struct s *h` | `@layout(c) pub struct S{}` (an opaque type of its own), `pub type H=Ptr[S]` |
| `union u { .. }` | a struct with `raw: Array[U32,n]` of the union's size and alignment (`siq topic ffi`: `F32.bits()`) |
| `enum e { A, B = 4 }` | `pub type E=I32`, `pub const A:I32=0`, `pub const B:I32=4` |
| `typedef int (*cb)(int)` | `pub type Cb=Ptr[\|I32\|->I32]` and `@fnptr pub fn call_cb(f:Ptr[\|I32\|->I32],a0:I32)->I32` |
| `int f(int, ...)` | `pub fn f(a0:I32,...)->I32` |
| `#define N 3`, `(1<<4)`, `0xFFu`, `'a'`, `1.5`, `"text"` | `pub const N:I32=3` (the type C gives it: `U32`, `I64`, ...), `Float` or `F32`, `Str` |

Pointers are typed, so mixing them is `E0400`: each opaque struct is a type of its own (a `Ptr[U8]` or another handle is not taken for it). A callback is an `@export(c)` function, `Ptr.of(f)`, and `f` must have the parameters and result of the pointer it is passed as; a `Ptr[U8]` there (C's `void *`) may be declared as any `Ptr[T]`. `Ptr.null()` fits every pointer. An address that arrives as another pointer (`lib.symbol`, a `void *`) is converted on purpose: `Ptr.from_addr(p.addr())`.

```siqod
@layout(c)
pub struct Db{}
extern"c"{
pub fn db_visit(db:Ptr[Db],f:Ptr[|Ptr[U8],I32|->I32],arg:Ptr[U8])->I32
}
@export(c)
fn count(total:Ptr[I64],n:I32)->I32!unsafe{
unsafe{
total.write(total.read()+n.to[Int]())
}
0
}
pub fn visit(db:Ptr[Db],total:Ptr[I64])->I32!ffi!unsafe{
unsafe{
db_visit(db,Ptr.of(count),Ptr.from_addr(total.addr()))
}
}
```

Names: types are `PascalCase` of the C name (`z_stream` is `ZStream`), constants `SCREAMING_CASE`, members and parameters `snake_case` (a keyword gets a `_`: `type_`). A function whose name is a Siqod keyword or a module (`abs`, `log`, `time`, `type`) is declared as `name_c` with `@symbol("name")`. Two C names that become one are not both written (a note says which). An unnamed parameter is `a0`, `a1`; `f()` is taken as no parameters (noted).

## What is skipped (with its line)

Bit-fields, flexible array members, `aligned` or `#pragma pack(2)` structs, members with attributes (the struct is not declared; a pointer to it is `Ptr[U8]`); `long double`, `_Complex`, `__int128`, `typeof`, `_Atomic(T)`, `va_list`; a union or a packed struct passed by value (the function is skipped; a pointer is fine); variables (data symbols), functions with a body, `static` functions, assembler labels, `__vectorcall`, attributes that change the call or the layout (`vector_size`, `ms_abi`); an unknown type name (a type from a header that is not read: `-D NAME=int` or a typedef); a macro with arguments (it is expanded where it is used) or with `#`/`##`; a macro that is not an integer, float or string constant (`((void*)0)`, `1<<40` on an `int`: C's own rules, overflow is an error). A damaged declaration is skipped up to its `;` and the reading goes on.

## Preprocessor

`#define` (object-like and function-like, `__VA_ARGS__`), `#undef`, `#if`/`#elif`/`#ifdef` with `defined` and integer expressions (C's widths and signs: `1u<<31` is `U32`, an undefined name is 0), `#pragma pack`. What cannot be worked out (`#if FN(2)`, `__has_include`) is reported and the first branch kept. Defined: `__STDC__`, `__STDC_VERSION__`, `_WIN32 _WIN64`, `__linux__ __unix__ __LP64__`, `__APPLE__` by `--os` (default: this system), never `__cplusplus` or `__GNUC__`. `-D 'OF(a)=a' -D ZEXTERN=extern` stand for the macros a library's configuration header defines. `#include "x.h"` and `<x.h>` are read when `x.h` is beside the header or in a `-I` directory (`zlib.h` finds its `zconf.h`); other includes are ignored with a note. Notes of an included file say its name.

## From a program

`cheader.bindings(text, opts)` gives `Output{text, notes, functions, types, constants, skipped}`; `Options{os, lib, defines, includes, name}` from `cheader.options(os)` (`includes` are `(name, text)` pairs). `cheader.preprocess(text, opts)` shows the tokens after the preprocessor, `cheader.eval(expr, os)` a constant expression (`"2147483648 U32"`), `cheader.includes_of(text)` the files a header asks for. `std.cheader` reads no files and gives the same text on the interpreter, natively and on `wasm`; `cheader_cli.cli(args)` is `siq bind` as a function (it needs `std.fs`).
