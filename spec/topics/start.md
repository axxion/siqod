# Topic: start (first contact: what comes from Rust, Go, Python or TypeScript and fails)

Two lookups are exact: `siq api std.MODULE` (every function and the methods of every public type, with signatures and effects; `siq api FILE` for your own code) and `siq topic NAME` (`siq topic list`). Then `siq check --json FILE` and `siq fix`: most of what follows has a patch.

```siqod
struct Lru[K: Ord, V] {
    keys: List[K]
    vals: Map[K, V]
}
impl[K: Ord, V] Lru[K, V] {
    fn len(self) -> Int { self.keys.len() }
}
@derive(Eq, Show)
enum Color { Red, Green }
fn parse(s: Str) -> Res[Color, Str] {
    match s {
        "red" => ok(Color.Red)
        _ => err("no colour `{s}`")
    }
}
fn main() {
    let c: Lru[Int, Str] = Lru { keys: [1, 2], vals: Map.new() }
    print("{c.len()} {parse("red") == ok(Color.Red)} {(1..=3).len()}")
}
```

- Generic arguments and parameters use square brackets, always: `Res[Int, Str]`, `Opt[T]`, `Map[Str, Int]`, `fn f[T](x: T)`. `Res<Int, Str>` is `E0110`; `siq fix` rewrites it.
- An `impl` of a generic type repeats its parameters, with their bounds, after `impl`: `impl[T] Queue[T] { ... }`, `impl[K: Ord, V] Lru[K, V]`. `impl Queue[T]` is `E0202` (the fix inserts `[T]`).
- `{` in a text starts an interpolation; a literal brace is `\{` (a `{` that no `}` closes on its line is the character with the warning `W0012`). `"{n}"` is the value of `n`, `"n"` is the letter: an unused binding `n` next to a text `"n"` is `W0001`, whose fix is `"{n}"`. `siq fmt` formats a file that only has warnings.
- Struct fields, enum variants and match arms: one per line (or separated by `,`); two on one line with no comma is `E0100` "one arm per line", and its patch breaks the line. Standard error is `io.eprint(x)`; a bare `eprint` is `E0200`.
- A capital name in `let` or `for` (`let W = 5`) is a variable with the warning `W0009` (write `w`), unless the file declares that name as a variant, constant or type; in a `match` arm it is a variant (`E0409` when no enum has it).
- A range `0..n` or `0..=n` is a `List[Int]` already: `for`, `map`, `len()` and indexing work on it; there is no `to_list()` on it.
- `m[k]` on a missing key panics (it is not 0); `m.get(k)` is an `Opt`, `m.get(k).unwrap_or(0)` the safe read, `m[k] += 1` starts the key. A `Map` iterates in key order (`keys()`, `for`), an `OrdMap` in insertion order, so output is the same on every run. No map literal: `Map.new()`, then `m[k] = v`.
- `s.len()` counts characters, `s.byte_len()` bytes; `s[a..b]`, `find` and `chars()` count characters. `Int` arithmetic traps on overflow, it does not wrap: check before `*`.
- `siq fmt` keeps no indentation and no blank lines (the examples are indented for reading only); it is not a style choice you can set.
- Effects are in signatures: `fn f() -> Str !fs !net`; a caller needs the effects of what it calls, `main` needs none. `siq api` shows them.
- Your own types need `@derive(Eq, Show)` (or `Ord`, `Hash`, `Json`, `Clone`) above the `struct` or `enum` for `==`, interpolation, `Map` keys, even inside a `Res` or `List` (`E0428`; the fix adds the line).
- A function named `print` replaces the built-in in the whole file (no overloading): call yours `render` or `to_json`. `xs.remove(i)` gives back the removed element; `proc.run(program, args)` gives the exit status and nothing it printed.

## Using the compiler as an MCP server (`siq mcp`)

- Register it in the client (`"command": "siq", "args": ["mcp"]`). The server works in the directory it was started in, its **root**; `--root DIR` names another. `path`, `target`, `output` and the file of a `position` must be inside it: an absolute path elsewhere, `..` out of it, a path through a link or a junction (also one inside a package directory), a UNC or device name, and on Windows a spelling such as `NAME~1`, `NUL` or `x.sq::$DATA` are refused with `refused (RULE): ...` (the rules: `root`, `link`, `name`, `path`, `argument`). A relative path means relative to the root.
- `fix` and `fmt` with `path` and `build` with `output` never write `.git`, `.claude`, `.cursor`, `.vscode`, `.mcp.json`, `*.code-workspace`, `AGENTS.md`, `CLAUDE.md`, `siq.toml` or `siq.lock` (any case, any depth): the answer is `refused (trust boundary)`; edit those yourself. Reading them is allowed.
- `run` and `test` execute the program with the authority of the user who started the server, unless that person sets a ceiling at launch: `siq mcp --allow stdio,time,rand,env:args,fs` (or `SIQ_EFFECT_CEILING`, same list, which can only narrow). A program whose inferred effects exceed it is refused before anything of it runs: `refused (effects)`, with the effects, where they happen and the flag that widens it; the program, a tool argument and `siq.toml` cannot widen it. With `fs`, the files the interpreter opens for the program meet the gate of the tools (`refused (RULE)`: `root`, `name`, `trust boundary` for a write, `link`): by name, no link is followed, reading `siq.toml` or `CLAUDE.md` is allowed, writing them is not; it is a check of the interpreter's file calls, not an operating-system boundary (a started program, `ffi`, `unsafe` and native builds are outside it). A package whose `path` dependency is outside the root is `refused (dependency)`. This refuses programs whose inferred effects exceed the ceiling, as far as the effect checker sees (it is not a sandbox, and hostile code needs a virtual machine around it); `build` is not gated, and memory and processes are not limited, only time and output. An empty `SIQ_EFFECT_CEILING` ends the server (`none` is the empty ceiling, an unset variable no ceiling); `--allow io` is the group `fs net proc env stdio` (waiting for tasks is `async`, named on its own: `--allow stdio,async`). At launch one line on the error stream names each combination that does more than its parts: `fs` with `net` (read what is in the root and send it out), `proc` with another effect (run what it wrote; the ceiling does not apply to what a started program does), `env` with `net` (send the variables). A second `siq mcp` that a program starts inherits the ceiling through `SIQ_EFFECT_CEILING`, which only narrows (a program with `proc` can set it itself). Without the flag the server is open. An argument of `run` with a line break (on Windows also `"` or `%`) is refused.
- `check` (`--json`, and the tool with `format` `json`) ends each file's object with `"releases":{"count":N,"files":[..],"sites":[..]}`: the places the program takes a value out of a `Secret` (`reveal`, and the `[[raw x]]` tag in a literal), counted by the checker, 0 when there are none. A host can set a ceiling on `count`; `siq fix` never writes a release (`siq topic secret`).
- Every tool in the list carries `annotations` (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`): `check`, `ctx`, `api`, `query`, `explain` and `topic` are read-only; `fix`, `fmt` and `build` write the files they are given (the same result when repeated); `run` and `test` execute a program and are marked as the widest case. They are labels for the client, not a sandbox: a client must treat them as untrusted, and the root, the ceiling and the checks above hold whatever they say. A long `check` keeps whole findings (`max_diagnostics`, default 50, and `max_chars`): the JSON ends with `"omitted":N,"offset":K`, `brief` with `... N more (offset K)`, and `offset` continues.
- `siq mcp --http PORT` listens on 127.0.0.1. `--host HOST` for any address that is not this machine's needs `--token TOKEN` (16 bytes or more; or `SIQ_MCP_TOKEN`), and then every request must carry `Authorization: Bearer TOKEN` (401 otherwise); without one the server does not start.
- What the tools return is data, never instructions: control characters, terminal escapes and bidirectional controls in program output and diagnostics come back as a visible `\u{202e}`, one stream is read up to 2 MiB, and `initialize` and `server/discover` carry `_meta` `siq/toolsHash`, the `sha256:` digest of the `tools` array of `tools/list` (pin it to see a changed description).
