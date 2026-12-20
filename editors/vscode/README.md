# Siqod for VS Code

A declarative extension for the Siqod language (`.sq` files). It is a folder of JSON files: there is no JavaScript in it, no `node_modules`, and nothing to install or build.

## What it gives

- **Syntax highlighting** (`syntaxes/siqod.tmLanguage.json`, a TextMate grammar): keywords, effects (`!io`, `!fs`, `!net`, ...), attributes (`@derive`, `@sim(clean)`, `@export(c)`, ...), builtin types, constants, numbers (`0xFF`, `0b101`, `1.5e-3`), character literals, comments and doc comments (`//`, `///`), strings with escapes (`\n`, `\{`, `\u{1F600}`) and `{expr}` interpolation.
- **Language configuration**: line comments, bracket matching, auto-closing of `{}`, `[]`, `()` and `"`, and indentation after `{`.
- **Snippets**: `fn`, `pubfn`, `main`, `test`, `simtest`, `struct`, `enum`, `match`, `ifelse`, `for`, `impl`, `trait`, `withfake`, `use`, `usepkg`, `contract`, `prop`.
- **Problem matchers** so the output of `siq check --brief` fills the Problems panel: `$siqod` (errors) and `$siqod-warning` (warnings). The format they read is the real one, `file:line:col CODE message`, for example `bad.sq:11:11 E0400 mismatched types: expected ...`.

A matcher is not a task: this extension has no JavaScript task provider, so it cannot add tasks by itself. Put one in `.vscode/tasks.json` of your project:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "siq check",
      "type": "shell",
      "command": "siq",
      "args": ["check", "--brief", "${file}"],
      "problemMatcher": ["$siqod", "$siqod-warning"],
      "group": "build"
    }
  ]
}
```

`siq` must be on the `PATH` (or give its full path in `command`). Whole project: replace `${file}` by the files, as `siq check --brief src/main.sq`.

## Install from the folder (no marketplace)

A `.vsix` package cannot be built without the packaging tool, which has to be fetched from the network, so install the folder itself:

1. Copy this whole folder (`editors/vscode`) to the extensions folder of VS Code, under the name `siqod.siqod-0.0.1`:
   - Windows: `%USERPROFILE%\.vscode\extensions\siqod.siqod-0.0.1`
   - Linux and macOS: `~/.vscode/extensions/siqod.siqod-0.0.1`
2. Restart VS Code. Open a `.sq` file: the language mode in the status bar says `Siqod`.

To try it without copying, start VS Code with `code --extensionDevelopmentPath=<path of this folder>` (a development host, closed with its window).

## Tests

`python -I editors/vscode/tests/check_grammar.py` (standard library only; `cargo test --test editors` runs it). It checks the JSON files, that every regular expression compiles, that every keyword of the lexer, every attribute, effect, builtin type and builtin value the compiler knows is in the grammar (so a new keyword added to the compiler fails the test until it is added here), that a small TextMate-subset engine tokenizes every `.sq` file of `examples/` and `corpus/` without a runaway rule, the scopes of fixed lines, and the problem matchers against recorded `siq check --brief` lines.

What this does not prove: the extension was never loaded in VS Code in this repository's checks. The engine in the test is a subset of the real one, and VS Code reads the expressions with Oniguruma, not Python `re`; the grammar keeps to syntax both read the same way, but that is reasoned, not run.

## Follow-up (not done): language server client and a .vsix

`siq lsp` is a language server (it speaks the Language Server Protocol on stdin and stdout). VS Code starts one only through a small extension that contains code. That needs things this folder deliberately does not carry:

1. A `package.json` with `"main": "./out/extension.js"`, `"activationEvents": ["onLanguage:siqod"]`, and the dependency `vscode-languageclient` (an npm package, to be fetched with `npm install`).
2. An `extension.ts` that starts the server with `new LanguageClient("siqod", { command: "siq", args: ["lsp"] }, { documentSelector: [{ language: "siqod" }] })` and calls `start()`; a setting for the path of `siq`.
3. The TypeScript compiler (`npm install --save-dev typescript @types/vscode`) to build `out/extension.js`.
4. The packaging tool `vsce` (`npm install --save-dev @vscode/vsce`), then `npx vsce package` to produce `siqod-0.0.1.vsix`, installed with `code --install-extension siqod-0.0.1.vsix`.
5. A publisher account to publish to a marketplace under the name `siqod` (the `publisher` in `package.json` is a placeholder).

These steps need network access and a decision by the maintainer, so they are listed in `docs/tasks.md` as open.

## Licence

`(Apache-2.0 WITH LLVM-exception) OR MIT`, as the repository; see `LICENSE` in this folder.
