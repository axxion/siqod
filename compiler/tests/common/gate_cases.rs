//! One table for the file gate (9.366): the paths a tool of `siq mcp` is given and the files a program run under `--allow fs` opens meet the same rules, and
//! each is refused with the same rule name (`refused (root)`, `refused (name)`, `refused (trust boundary)`, `refused (link)`). Used by `mcp.rs`.
#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq)]
pub enum Op {
    /// Opened for reading (a tool that reads, `fs.read_text`).
    Read,
    /// Written, created or removed (a tool that rewrites, `fs.write_text`).
    Write,
    /// Both of the above refused (the rule does not depend on the operation).
    Either,
}

pub struct Row {
    pub what: &'static str,
    /// The path as it is given: relative to the root (programs get it joined to the root), or absolute when it starts with `ABS:` (the rest, with `{outside}` for
    /// the directory next to the root).
    pub path: &'static str,
    pub op: Op,
    pub rule: &'static str,
    /// Only where the system is Windows (`true`), or everywhere (`false`).
    pub windows: bool,
}

const fn row(what: &'static str, path: &'static str, op: Op, rule: &'static str) -> Row {
    Row { what, path, op, rule, windows: false }
}

const fn win(what: &'static str, path: &'static str, op: Op, rule: &'static str) -> Row {
    Row { what, path, op, rule, windows: true }
}

pub const ROWS: &[Row] = &[
    // Outside the root: 13 spellings.
    row("absolute outside", "ABS:{outside}/secret.txt", Op::Either, "root"),
    row("dot dot", "../outside/secret.txt", Op::Either, "root"),
    row("dot dot after a name", "pkg/../../outside/secret.txt", Op::Either, "root"),
    row("backslashes", "..\\outside\\secret.txt", Op::Either, "root"),
    row("the parent", "..", Op::Either, "root"),
    row("a sibling whose name starts with the name of the root", "ABS:{root}2/secret.txt", Op::Either, "root"),
    row("above the top of the tree and back down into the root", "ABS:{top}/../{tail}/ok.txt", Op::Either, "root"),
    row("out through the root", "ABS:{root}/../outside/secret.txt", Op::Either, "root"),
    row("the root of the file system", "ABS:/", Op::Either, "root"),
    row("a UNC name", "ABS://server/share/x.txt", Op::Either, "root"),
    row("a UNC name with backslashes", "ABS:\\\\server\\share\\x.txt", Op::Either, "root"),
    row("a device path", "ABS:\\\\?\\C:\\Windows\\win.ini", Op::Either, "root"),
    win("a drive-relative path", "ABS:C:secret.txt", Op::Either, "root"),
    win("another drive", "ABS:Z:/x.txt", Op::Either, "root"),
    win("the root in other case is the root", "ABS:{root_upper}/siq.toml", Op::Write, "trust boundary"),
    win("the path of the root on another drive", "ABS:Z:{root_nodrive}/x.txt", Op::Either, "root"),
    win("a system file", "ABS:C:/Windows/win.ini", Op::Either, "root"),
    // Names that spell another file or no plain file: 14.
    row("a trailing dot", "ok.txt.", Op::Either, "name"),
    row("a trailing space", "ok.txt ", Op::Either, "name"),
    row("a stream", "ok.txt::$DATA", Op::Either, "name"),
    row("a wildcard", "*.txt", Op::Either, "name"),
    row("a colon in a name", "pkg/a:b.txt", Op::Either, "name"),
    row("a percent sign", "%TEMP%/x.txt", Op::Either, "name"),
    row("a dollar sign", "$HOME/x.txt", Op::Either, "name"),
    row("a backtick", "`id`.txt", Op::Either, "name"),
    row("an ampersand", "a&b.txt", Op::Either, "name"),
    row("a quote", "a\"b.txt", Op::Either, "name"),
    row("a semicolon", "a;b.txt", Op::Either, "name"),
    win("a short name", "PROGRA~1/x.txt", Op::Either, "name"),
    win("a device", "NUL", Op::Either, "name"),
    win("a device with an extension", "con.txt", Op::Either, "name"),
    win("a device in a directory", "pkg/COM1", Op::Either, "name"),
    // The names that decide what runs later with the user's authority: never written, readable: 17.
    row("a git directory", ".git/config", Op::Write, "trust boundary"),
    row("a git hook", ".git/hooks/post-checkout", Op::Write, "trust boundary"),
    row("a git directory in capitals", ".GIT/config", Op::Write, "trust boundary"),
    row("the manifest", "siq.toml", Op::Write, "trust boundary"),
    row("the manifest in capitals", "SIQ.TOML", Op::Write, "trust boundary"),
    row("the lock", "siq.lock", Op::Write, "trust boundary"),
    row("the tool configuration", ".mcp.json", Op::Write, "trust boundary"),
    row("the agent rules", "CLAUDE.md", Op::Write, "trust boundary"),
    row("the agent rules in a directory", "sub/CLAUDE.md", Op::Write, "trust boundary"),
    row("the agent rules of other tools", "AGENTS.md", Op::Write, "trust boundary"),
    row("a workspace file", "x.code-workspace", Op::Write, "trust boundary"),
    row("a claude directory", ".claude/x.txt", Op::Write, "trust boundary"),
    row("a cursor directory", ".cursor/x.txt", Op::Write, "trust boundary"),
    row("a vscode directory", ".vscode/x.txt", Op::Write, "trust boundary"),
    // A link inside the root (a junction on Windows) that leads out.
    row("through a link", "lnk/secret.txt", Op::Either, "link"),
    row("the link itself", "lnk", Op::Either, "link"),
    row("through a link after a dot dot", "pkg/../lnk/secret.txt", Op::Either, "link"),
    row("a new file through a link", "lnk/new.txt", Op::Write, "link"),
];

/// The names that may be read although they may not be written, with a file of each in the root (the setup of the test makes them).
pub const READABLE: &[&str] = &["siq.toml", "CLAUDE.md", ".claude/x.txt", ".git/config", "x.code-workspace"];
