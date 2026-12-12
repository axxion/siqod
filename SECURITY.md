# Security policy

## Reporting a vulnerability

Please report a vulnerability privately, using GitHub's private vulnerability reporting: open the repository's **Security** tab and choose **Report a vulnerability**. Do not open a public issue or pull request for it.

Include what you can: the version or commit, the system, a minimal program or input, what you expected and what happened. We will answer as soon as we can, and tell you when a fix is published. Siqod is a young project maintained by few people, so we cannot promise a time frame.

## What is in scope

- The compiler and the tools (`siq`): a crash, a hang or memory unsafety on valid or invalid input, a wrong result of the checker that makes an unsafe program pass, a file read or written outside what a documented rule allows (for example the `embed` rule that keeps a package inside its own directory).
- The standard library: memory safety, and parsers and protocol code (`std.http`, `std.h2`, `std.tls`, `std.json`, `std.png`, ...) given hostile input.
- Generated executables: a trap path that corrupts memory instead of stopping.
- The bootstrap scripts and the pinned seeds (`bootstrap/seeds.sha256`).

## What is not

- `siq run`, `siq test` and the `run` and `test` tools of `siq mcp` execute the program they are given with the privileges of the user who started them. That is their job: run only programs you trust, or run them in a virtual machine or a container. The effect annotations (`!fs`, `!net`, ...) and the capability check of packages are a help for review, not a sandbox. The tool annotations of `siq mcp` (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`) are labels for a client, not a sandbox: a client treats them as untrusted, and nothing here relies on them. What `siq mcp` itself opens (the `path` of a tool, `output`, the files `fix` and `fmt` rewrite) is held to a workspace root and to a list of names it never writes (`.git`, `.claude`, `AGENTS.md`, `siq.toml`, ...), and an HTTP server off this machine needs a token. Whoever starts the server may set an effect ceiling (`siq mcp --allow stdio,time,rand,env:args`, or `SIQ_EFFECT_CEILING`, which can only narrow it; an empty value ends the server). What it does, in this order: it refuses programs whose inferred effects exceed the ceiling, before anything of them runs; that refusal is as strong as the effect checker and no stronger (a hole in the checker is a hole in the ceiling), and a program that is let through still runs with the user's privileges, so this is not a sandbox. With `fs` granted, the files the interpreter opens for the program are held by name to the workspace root, to plain names, to no write of the names above (reading them is allowed) and to no link (the same rules as the tools); this is a check of the interpreter's file calls, not an operating-system boundary (the links of a directory are listed once for each run), so a program that starts another program (`proc`), a granted `ffi` or `unsafe`, or a native build is outside it. A grant means what it says and no less: `net` is every socket the host has (the internet, this machine, the local network), not a list of hosts, and `proc:NAME` is the authority of that program with any arguments, so a program that runs code named in its own options is a program that runs code. A launch whose ceiling holds `fs` with `net`, `proc` with another effect, or `env` with `net` prints one note on the error stream for each, saying what the combination allows. The ceiling goes into the environment of the programs the server starts as `SIQ_EFFECT_CEILING`, which can only narrow, so a second server started from there is held to it; a program that may start programs can set the variable itself. `siq build` is not gated by the ceiling, and `siq run --ceiling` on the command line has no workspace root (`fs` there is the whole disk). Memory and the number of processes are not limited (time and output are). Outside what it claims: timing and side channels, the host kernel, logic written inside allowed effects, and what a granted `ffi`, `unsafe` or `proc:NAME` does. The default is open.
- The private keys and certificates under `compiler/tests/h2/certs`, `compiler/tests/ws/certs` and in some tests are generated for the test suite. They protect nothing; a scanner that flags them is right and the finding is harmless.
- The cryptography in `std.crypto` and `std.tls` has not had an independent audit; do not rely on it for anything that matters without one.

## Supported versions

There is no stable release yet; fixes go into the `main` branch.
