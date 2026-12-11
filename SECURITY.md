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

- `siq run`, `siq test` and the `run` and `test` tools of `siq mcp` execute the program they are given with the privileges of the user who started them. That is their job: run only programs you trust, or run them in a sandbox. The effect annotations (`!fs`, `!net`, ...) and the capability check of packages are a help for review, not a sandbox. What `siq mcp` itself opens (the `path` of a tool, `output`, the files `fix` and `fmt` rewrite) is held to a workspace root and to a list of names it never writes (`.git`, `.claude`, `AGENTS.md`, `siq.toml`, ...), and an HTTP server off this machine needs a token; the program a `run` or `test` call starts is not confined by that. Whoever starts the server may set an effect ceiling (`siq mcp --allow stdio,time,rand,env:args`, or `SIQ_EFFECT_CEILING`, which can only narrow it): the programs `run` and `test` start are then refused, before anything of them runs, when their inferred effects exceed it, and `fs` is confined to the workspace root. That is a refusal as strong as the effect checker and no stronger (a hole in the checker is a hole in the ceiling, and a program that is let through still runs with the user's privileges): it is not a sandbox. The default is open.
- The private keys and certificates under `compiler/tests/h2/certs`, `compiler/tests/ws/certs` and in some tests are generated for the test suite. They protect nothing; a scanner that flags them is right and the finding is harmless.
- The cryptography in `std.crypto` and `std.tls` has not had an independent audit; do not rely on it for anything that matters without one.

## Supported versions

There is no stable release yet; fixes go into the `main` branch.
