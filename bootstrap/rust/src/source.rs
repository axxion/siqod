//! Source files and byte spans.

/// Half-open byte range `[lo, hi)` into a source file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub lo: u32,
    pub hi: u32,
}

impl Span {
    pub fn new(lo: u32, hi: u32) -> Span {
        Span { lo, hi }
    }

    /// Smallest span covering both `self` and `other`.
    pub fn to(self, other: Span) -> Span {
        Span { lo: self.lo.min(other.lo), hi: self.hi.max(other.hi) }
    }

    pub fn len(self) -> u32 {
        self.hi - self.lo
    }

    pub fn is_empty(self) -> bool {
        self.hi == self.lo
    }
}

/// One file within a `SourceFile`: its name, byte range, and module id.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub lo: u32,
    pub hi: u32,
    /// For a package module, its id (`pkg.net.http`); `None` for the root.
    pub module: Option<String>,
}

/// A package in a program: the names it can import and the effects it may perform.
#[derive(Clone, Debug, Default)]
pub struct PackageInfo {
    pub name: String,
    /// Names of its dependencies.
    pub deps: Vec<String>,
    /// Effects granted to it (the root package is unrestricted and is not listed).
    pub caps: Vec<String>,
}

/// Source text. A package program joins its files into one text, each file a
/// `Part`, so spans stay plain byte ranges and lines are counted per file.
pub struct SourceFile {
    pub name: String,
    /// All the text: the root file, then any package modules.
    pub text: String,
    line_starts: Vec<u32>,
    parts: Vec<Part>,
    /// The package name, for programs made of several files.
    pub package: Option<String>,
    /// The packages beside the root that the program draws on.
    pub graph: Vec<PackageInfo>,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> SourceFile {
        let text = text.into();
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i as u32 + 1);
            }
        }
        let name = name.into();
        let parts = vec![Part { name: name.clone(), lo: 0, hi: text.len() as u32, module: None }];
        SourceFile { name, text, line_starts, parts, package: None, graph: vec![] }
    }

    /// A program of several files: the root first, then modules as `(file name, module id, text)`.
    pub fn program(package: &str, graph: Vec<PackageInfo>, root_name: impl Into<String>, root: &str, modules: Vec<(String, String, String)>) -> SourceFile {
        let mut text = root.to_string();
        let root_name = root_name.into();
        let mut parts = vec![Part { name: root_name.clone(), lo: 0, hi: text.len() as u32, module: None }];
        for (name, module, body) in modules {
            text.push('\n');
            let lo = text.len() as u32;
            text.push_str(&body);
            parts.push(Part { name, lo, hi: text.len() as u32, module: Some(module) });
        }
        let mut file = SourceFile::new(root_name, text);
        file.parts = parts;
        file.package = Some(package.to_string());
        file.graph = graph;
        file
    }

    /// The files this text is made of.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// Length of the root file's text.
    pub fn root_len(&self) -> usize {
        self.parts[0].hi as usize
    }

    /// The part holding byte `pos` (the last one for positions beyond the text).
    pub fn part_at(&self, pos: u32) -> &Part {
        self.parts.iter().rev().find(|p| p.lo <= pos).unwrap_or(&self.parts[0])
    }

    /// File name and 1-based line and column of `pos`, counted within its file.
    pub fn locate(&self, pos: u32) -> (&str, u32, u32) {
        let part = self.part_at(pos);
        let (line, col) = self.line_col(pos);
        let (first, _) = self.line_col(part.lo);
        (&part.name, line - first + 1, col)
    }

    /// Text of the line holding `pos`, without its line break.
    pub fn line_text_at(&self, pos: u32) -> &str {
        self.line_text(self.line_col(pos).0)
    }

    /// 1-based (line, column). Column counts Unicode scalar values.
    pub fn line_col(&self, pos: u32) -> (u32, u32) {
        let line = match self.line_starts.binary_search(&pos) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let start = self.line_starts[line] as usize;
        let end = (pos as usize).min(self.text.len());
        let col = self.text[start..end].chars().count();
        (line as u32 + 1, col as u32 + 1)
    }

    /// Text of the 1-based line, without the trailing newline.
    pub fn line_text(&self, line: u32) -> &str {
        let i = (line - 1) as usize;
        let start = self.line_starts[i] as usize;
        let end = self.line_starts.get(i + 1).map(|&e| e as usize).unwrap_or(self.text.len());
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.lo as usize..span.hi as usize]
    }
}
