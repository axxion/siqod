# Known limits of the 0.1.0 preview

- **Not stable.** The language, the standard library and the tools can change. A later version may not compile a program written for this one.
- **Effect and grant checks are not a sandbox.** Effect annotations, package capabilities and the effect ceiling are checks the compiler makes before a program runs. A program that runs does so with your privileges. Run only programs you trust, or use a virtual machine or a container ([SECURITY.md](../SECURITY.md)).
- **`with` replacements are a testing aid.** Replacing a library module with a fake in a `with` block does not cover every way a call can reach the real resource. Do not use it to keep code away from the real file system, network or clock.
- **`!noalloc` is checked for optimized native builds only.** A build with `--no-opt` and a wasm build can allocate where the check says there is no allocation.
- **Secrets are ordinary memory.** The library's key types print a marker in place of the key, but the key material in their fields is plain bytes: a program that reads a field can print it, and the memory is not overwritten after use.
- **No independent audit.** The cryptography and TLS of the standard library have not had one. Do not rely on them for anything that matters without one.
- **Platforms.** Only Windows x86-64 and Linux x86-64 are supported; the other targets are experimental ([README](../README.md#verified-on)).
- **No stable ABI.** Do not expect compiled libraries from different compiler versions to work together.
- **No public package registry.** A registry is a directory that you publish into and add from.
- **Unsigned binaries.** Windows or macOS may warn before running them. Compare the SHA-256 of a download with the one published with the release.
- **`net.fake` UDP is not macOS.** It does not mirror macOS in the size limit of a datagram (9216 bytes by default there), in sends to port 0, `0.0.0.0` or across IPv4 and IPv6, in binding `127.0.0.2`, or in which datagrams a full queue keeps.

## Known issues

Open defects of 0.1.0 that did not hold back the preview.

Compiler and language:

- A top-level statement that starts with a literal, `[`, `-` or `not` is refused (`E0101`). Workaround: put it in `fn main`.
- A native x86-64 build refuses a call of a closure value with more than 5 integer or 8 float arguments (`E0481`), though `siq run` accepts it. Workaround: pass a struct, or call a plain `fn`.
- In the interpreter, `--opt=all,tail` can let deep self-recursion finish that would otherwise stop with a stack overflow, and `--opt=all` can lose the source position of a trap. Workaround: keep the default options.
- `@arena` on `main` ignores a size below 65536 or a negative one without a diagnostic (`@arena(0)` on `uefi-x86_64` is meant, and works). Workaround: give at least 65536.

Running programs:

- The interpreter walks the text for each `s[i]`, so indexing a long text in a loop is much slower than in a native build. Workaround: build natively.
- When the interpreter runs out of memory, the trace shows the compiler's own source positions, not only the program's.
- `--target wasm`: a runtime may refuse an exit status of 126 or more. Workaround: keep it below 126.
- A stack overflow on `freestanding-riscv64` prints a longer message than `docs/semantics.md` describes.
- `std.png` accepts some files that the PNG specification forbids (a `PLTE` or `tRNS` chunk where none may be, or a `tRNS` of the wrong length). Workaround: do not use `png.decode` as a format validator.

Tools:

- `siq check` ignores `--max`, `--offset` and `--max-chars` in its default output. Workaround: use `--brief` or `--json`.
- `siq check --brief` can print a multi-line fix over several lines. Workaround: read `--json`.
- `E0430` on a `match` with no arms points at line 1, column 1, and a hole of its fix can show an internal type name such as `?4`.
- `siq bind` skips the first declaration of a header that starts with a UTF-8 byte order mark. Workaround: save the header without it.
- `siq help` does not list the `--root` and `--token` options of `siq mcp` (see [For agents](../README.md#for-agents)).
