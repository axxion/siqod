//! Packages: the `siq.toml` manifest and finding a package from a directory.
//!
//! The manifest is a small subset of TOML: `[table]` headers, `key = value`
//! lines, strings, integers, booleans, arrays and inline tables, and `#`
//! comments. Everything else is an error that names its line.

use std::path::{Path, PathBuf};

/// The editions this compiler knows.
pub const EDITIONS: &[&str] = &["2027"];

/// Effects a package can be granted (`[caps]`).
pub const CAPABILITIES: &[&str] = &["fs", "net", "env", "proc", "time", "rand", "io", "async", "alloc", "unsafe", "ffi", "panic"];

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Int(i64),
    Bool(bool),
    Array(Vec<Value>),
    Table(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Table(ms) => ms.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    fn describe(&self) -> &'static str {
        match self {
            Value::Str(_) => "a string",
            Value::Int(_) => "an integer",
            Value::Bool(_) => "a boolean",
            Value::Array(_) => "an array",
            Value::Table(_) => "a table",
        }
    }
}

/// Parse TOML into one table whose members are the top-level keys and tables.
pub fn parse_toml(text: &str) -> Result<Value, String> {
    let mut root: Vec<(String, Value)> = vec![];
    let mut current: Option<String> = None;
    for (n, raw) in text.lines().enumerate() {
        let at = |msg: String| format!("line {}: {msg}", n + 1);
        let line = strip_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let name = header.strip_suffix(']').ok_or_else(|| at("a table header must end with `]`".into()))?.trim();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return Err(at(format!("`[{name}]` is not a table name")));
            }
            if root.iter().any(|(k, _)| k == name) {
                return Err(at(format!("table `[{name}]` appears twice")));
            }
            root.push((name.to_string(), Value::Table(vec![])));
            current = Some(name.to_string());
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(|| at("expected `key = value`".into()))?;
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Err(at(format!("`{key}` is not a key")));
        }
        let value = Reader { s: value.trim(), pos: 0 }.whole().map_err(at)?;
        let target = match &current {
            Some(t) => match root.iter_mut().find(|(k, _)| k == t) {
                Some((_, Value::Table(ms))) => ms,
                _ => unreachable!("tables are created at their header"),
            },
            None => &mut root,
        };
        if target.iter().any(|(k, _)| k == key) {
            return Err(at(format!("`{key}` is set twice")));
        }
        target.push((key.to_string(), value));
    }
    Ok(Value::Table(root))
}

/// The line without a trailing comment (a `#` outside a string).
fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            '\\' if in_string => escaped = !escaped,
            '"' if !escaped => in_string = !in_string,
            '#' if !in_string => return &line[..i],
            _ => escaped = false,
        }
        if c != '\\' {
            escaped = false;
        }
    }
    line
}

struct Reader<'a> {
    s: &'a str,
    pos: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.pos..].chars().next()
    }

    fn space(&mut self) {
        while self.peek().is_some_and(|c| c == ' ' || c == '\t') {
            self.pos += 1;
        }
    }

    fn whole(mut self) -> Result<Value, String> {
        let v = self.value()?;
        self.space();
        if self.pos < self.s.len() {
            return Err(format!("unexpected `{}` after the value", &self.s[self.pos..]));
        }
        Ok(v)
    }

    fn value(&mut self) -> Result<Value, String> {
        self.space();
        match self.peek().ok_or("expected a value")? {
            '"' => self.string().map(Value::Str),
            '[' => {
                self.pos += 1;
                let mut items = vec![];
                loop {
                    self.space();
                    if self.peek() == Some(']') {
                        self.pos += 1;
                        return Ok(Value::Array(items));
                    }
                    items.push(self.value()?);
                    self.space();
                    match self.peek() {
                        Some(',') => self.pos += 1,
                        Some(']') => {}
                        _ => return Err("expected `,` or `]` in the array".into()),
                    }
                }
            }
            '{' => {
                self.pos += 1;
                let mut members: Vec<(String, Value)> = vec![];
                loop {
                    self.space();
                    if self.peek() == Some('}') {
                        self.pos += 1;
                        return Ok(Value::Table(members));
                    }
                    let start = self.pos;
                    while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                        self.pos += 1;
                    }
                    let key = self.s[start..self.pos].to_string();
                    if key.is_empty() {
                        return Err("expected a key in the inline table".into());
                    }
                    self.space();
                    if self.peek() != Some('=') {
                        return Err(format!("expected `=` after `{key}`"));
                    }
                    self.pos += 1;
                    if members.iter().any(|(k, _)| *k == key) {
                        return Err(format!("`{key}` is set twice"));
                    }
                    members.push((key, self.value()?));
                    self.space();
                    match self.peek() {
                        Some(',') => self.pos += 1,
                        Some('}') => {}
                        _ => return Err("expected `,` or `}` in the inline table".into()),
                    }
                }
            }
            _ => {
                let start = self.pos;
                while self.peek().is_some_and(|c| !matches!(c, ',' | ']' | '}' | ' ' | '\t')) {
                    self.pos += 1;
                }
                match &self.s[start..self.pos] {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    n => n.parse().map(Value::Int).map_err(|_| format!("`{n}` is not a value; strings need quotes")),
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or("unterminated string")?;
            self.pos += c.len_utf8();
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let e = self.peek().ok_or("unterminated string")?;
                    self.pos += e.len_utf8();
                    out.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        '"' => '"',
                        '\\' => '\\',
                        other => return Err(format!("unknown escape `\\{other}`")),
                    });
                }
                c => out.push(c),
            }
        }
    }
}

/// A dependency as written in `[deps]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Dep {
    pub name: String,
    pub version: Option<String>,
    pub path: Option<String>,
    /// Effects the dependency may perform, beyond the always-allowed `panic`.
    pub caps: Vec<String>,
}

/// A validated `siq.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub edition: String,
    /// Effects this package may perform.
    pub allow: Vec<String>,
    pub deps: Vec<Dep>,
}

/// `major.minor.patch` with numeric parts.
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && (p.len() == 1 || !p.starts_with('0')))
}

fn valid_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn strings(v: &Value, what: &str) -> Result<Vec<String>, String> {
    let Value::Array(items) = v else { return Err(format!("{what} must be an array of strings, found {}", v.describe())) };
    items.iter().map(|i| i.as_str().map(str::to_string).ok_or_else(|| format!("{what} must hold strings, found {}", i.describe()))).collect()
}

fn capabilities(v: &Value, what: &str) -> Result<Vec<String>, String> {
    let caps = strings(v, what)?;
    for c in &caps {
        if !CAPABILITIES.contains(&c.as_str()) {
            return Err(format!("{what}: unknown capability `{c}`; capabilities are {}", CAPABILITIES.join(", ")));
        }
    }
    Ok(caps)
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let root = parse_toml(text)?;
        let Value::Table(sections) = &root else { unreachable!() };
        for (k, _) in sections {
            if !matches!(k.as_str(), "package" | "caps" | "deps") {
                return Err(format!("unknown table `[{k}]`; expected [package], [caps] or [deps]"));
            }
        }
        let package = root.get("package").ok_or("missing [package] table")?;
        let field = |key: &str| -> Result<String, String> {
            match package.get(key) {
                Some(Value::Str(s)) => Ok(s.clone()),
                Some(other) => Err(format!("[package] {key} must be a string, found {}", other.describe())),
                None => Err(format!("[package] is missing `{key}`")),
            }
        };
        if let Value::Table(ms) = package {
            for (k, _) in ms {
                if !matches!(k.as_str(), "name" | "version" | "edition") {
                    return Err(format!("[package] has an unknown key `{k}`"));
                }
            }
        }
        let name = field("name")?;
        if !valid_name(&name) {
            return Err(format!("package name `{name}` must be lower-case letters, digits and `_`, starting with a letter"));
        }
        if crate::stdlib::source(&name).is_some() || name == "std" || name == "pkg" {
            return Err(format!("package name `{name}` is taken by the standard library; choose another"));
        }
        let version = field("version")?;
        if !valid_version(&version) {
            return Err(format!("version `{version}` must look like `1.2.3`"));
        }
        let edition = field("edition")?;
        if !EDITIONS.contains(&edition.as_str()) {
            return Err(format!("unknown edition `{edition}`; this compiler knows {}", EDITIONS.join(", ")));
        }
        let allow = match root.get("caps") {
            Some(caps) => match caps.get("allow") {
                Some(a) => capabilities(a, "[caps] allow")?,
                None => vec![],
            },
            None => vec![],
        };
        let mut deps = vec![];
        if let Some(Value::Table(ms)) = root.get("deps") {
            for (dep, spec) in ms {
                if !valid_name(dep) || crate::stdlib::source(dep).is_some() || dep == "std" || dep == "pkg" {
                    return Err(format!("[deps] `{dep}` is not a usable dependency name"));
                }
                let (mut version, mut path, mut caps) = (None, None, vec![]);
                match spec {
                    Value::Str(v) => version = Some(v.clone()),
                    Value::Table(fields) => {
                        for (k, v) in fields {
                            match (k.as_str(), v) {
                                ("version", Value::Str(s)) => version = Some(s.clone()),
                                ("path", Value::Str(s)) => path = Some(s.clone()),
                                ("caps", v) => caps = capabilities(v, &format!("[deps] {dep} caps"))?,
                                _ => return Err(format!("[deps] {dep}: `{k}` is not a valid setting (version, path, caps)")),
                            }
                        }
                    }
                    other => return Err(format!("[deps] {dep} must be a version string or a table, found {}", other.describe())),
                }
                if version.is_none() && path.is_none() {
                    return Err(format!("[deps] {dep} needs a `version` or a `path`"));
                }
                if let Some(v) = &version {
                    // A requirement: a version, optionally cut short (`1.2`, `1`).
                    let parts: Vec<&str> = v.split('.').collect();
                    if parts.is_empty() || parts.len() > 3 || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
                        return Err(format!("[deps] {dep}: version `{v}` must look like `1`, `1.2` or `1.2.3`"));
                    }
                }
                deps.push(Dep { name: dep.clone(), version, path, caps });
            }
        }
        Ok(Manifest { name, version, edition, allow, deps })
    }
}

/// A dependency found on disk, with the effects its dependents grant it.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub package: Package,
    pub caps: Vec<String>,
}

/// Whether `version` meets the requirement `req`: the requirement's parts are a prefix.
pub fn version_satisfies(version: &str, req: &str) -> bool {
    let v: Vec<&str> = version.split('.').collect();
    req.split('.').enumerate().all(|(i, p)| v.get(i) == Some(&p))
}

/// A package on disk.
#[derive(Clone, Debug)]
pub struct Package {
    pub root: PathBuf,
    pub manifest: Manifest,
}

pub const MANIFEST: &str = "siq.toml";

impl Package {
    /// The package whose directory is `dir` or contains it.
    pub fn find(dir: &Path) -> Result<Option<Package>, String> {
        let mut at = Some(dir);
        while let Some(d) = at {
            let file = d.join(MANIFEST);
            if file.is_file() {
                let text = std::fs::read_to_string(&file).map_err(|e| format!("cannot read `{}`: {e}", file.display()))?;
                let manifest = Manifest::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
                return Ok(Some(Package { root: d.to_path_buf(), manifest }));
            }
            at = d.parent();
        }
        Ok(None)
    }

    /// The file a program starts from.
    pub fn main_file(&self) -> PathBuf {
        self.root.join("src").join("main.sq")
    }

    /// Every source file of the package, sorted: the `.sq` files under `src`.
    pub fn sources(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
            paths.sort();
            for p in paths {
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|e| e == "sq") {
                    out.push(p);
                }
            }
        }
        let mut out = vec![];
        walk(&self.root.join("src"), &mut out);
        out
    }

    /// Every package this one depends on, directly or not, with the effects it is
    /// granted. A package's grants cannot exceed what its dependent holds, and a
    /// package reached from several dependents holds the union of their grants.
    pub fn resolve_deps(&self) -> Result<Vec<Resolved>, String> {
        let mut out: Vec<Resolved> = vec![];
        self.collect_deps(None, &mut vec![self.manifest.name.clone()], &mut out)?;
        Ok(out)
    }

    /// `held` is what this package may do: `None` for the root, which may do anything.
    fn collect_deps(&self, held: Option<&[String]>, stack: &mut Vec<String>, out: &mut Vec<Resolved>) -> Result<(), String> {
        for dep in &self.manifest.deps {
            let Some(path) = &dep.path else {
                return Err(format!("dependency `{}` of `{}` has no `path`; fetching by version is not available yet", dep.name, self.manifest.name));
            };
            let dir = self.root.join(path);
            let file = dir.join(MANIFEST);
            let text = std::fs::read_to_string(&file).map_err(|_| format!("dependency `{}` of `{}`: no `{MANIFEST}` at `{}`", dep.name, self.manifest.name, dir.display()))?;
            let manifest = Manifest::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            if manifest.name != dep.name {
                return Err(format!("dependency `{}` of `{}` is the package `{}` at `{}`; the name must match", dep.name, self.manifest.name, manifest.name, dir.display()));
            }
            if let Some(req) = &dep.version
                && !version_satisfies(&manifest.version, req)
            {
                return Err(format!("dependency `{}` of `{}` requires version {req}, but `{}` is {}", dep.name, self.manifest.name, dir.display(), manifest.version));
            }
            if stack.contains(&dep.name) {
                return Err(format!("packages depend on each other: {} -> {}", stack.join(" -> "), dep.name));
            }
            if let Some(held) = held
                && let Some(extra) = dep.caps.iter().find(|c| *c != "panic" && !held.contains(c))
            {
                return Err(format!("`{}` grants `{}` the capability `{extra}`, which `{}` does not hold itself", self.manifest.name, dep.name, self.manifest.name));
            }
            let package = Package { root: dir.canonicalize().unwrap_or(dir), manifest };
            let known = out.iter().position(|r| r.package.manifest.name == dep.name);
            let grants = match known {
                Some(i) => {
                    if out[i].package.root != package.root {
                        return Err(format!("two different packages are named `{}`: `{}` and `{}`", dep.name, out[i].package.root.display(), package.root.display()));
                    }
                    let mut caps = out[i].caps.clone();
                    for c in &dep.caps {
                        if !caps.contains(c) {
                            caps.push(c.clone());
                        }
                    }
                    out[i].caps = caps.clone();
                    caps
                }
                None => {
                    out.push(Resolved { package: package.clone(), caps: dep.caps.clone() });
                    dep.caps.clone()
                }
            };
            stack.push(dep.name.clone());
            package.collect_deps(Some(&grants), stack, out)?;
            stack.pop();
        }
        Ok(())
    }

    /// Where build products go.
    pub fn target_dir(&self) -> PathBuf {
        self.root.join("target")
    }
}

/// The files `siq new` writes: (relative path, contents).
pub fn template(name: &str) -> Vec<(&'static str, String)> {
    vec![
        ("siq.toml", format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n")),
        ("src/main.sq", "use std.io\n\npub fn main() !io {\n    io.print(\"Hello, world!\")\n}\n".to_string()),
        (".gitignore", "/target\n".to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = "# a package\n[package]\nname = \"webshop\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"fs\", \"net\", \"async\"]\n\n[deps]\nhttp = \"1.2\"\npostgres = { version = \"0.9\", caps = [\"net\"] }\nlocal = { path = \"../local\" } # next door\n";

    #[test]
    fn reads_the_design_example() {
        let m = Manifest::parse(FULL).unwrap();
        assert_eq!((m.name.as_str(), m.version.as_str(), m.edition.as_str()), ("webshop", "0.1.0", "2027"));
        assert_eq!(m.allow, ["fs", "net", "async"]);
        assert_eq!(m.deps.len(), 3);
        assert_eq!(m.deps[0], Dep { name: "http".into(), version: Some("1.2".into()), path: None, caps: vec![] });
        assert_eq!(m.deps[1].caps, ["net"]);
        assert_eq!(m.deps[2].path.as_deref(), Some("../local"));
    }

    #[test]
    fn rejects_bad_manifests_with_a_reason() {
        let base = |extra: &str| format!("[package]\nname = \"p\"\nversion = \"1.0.0\"\nedition = \"2027\"\n{extra}");
        let err = |text: String| Manifest::parse(&text).unwrap_err();
        assert!(err("[package]\nname = \"p\"\n".into()).contains("missing `version`"));
        assert!(err(base("").replace("1.0.0", "1.0")).contains("must look like"));
        assert!(err(base("").replace("2027", "1999")).contains("unknown edition"));
        assert!(err(base("").replace("\"p\"", "\"Bad-Name\"")).contains("package name"));
        assert!(err(base("").replace("\"p\"", "\"fs\"")).contains("standard library"));
        assert!(err(base("[caps]\nallow = [\"teleport\"]\n")).contains("unknown capability"));
        assert!(err(base("[deps]\nx = {}\n")).contains("needs a `version` or a `path`"));
        assert!(err(base("[deps]\nx = \"one\"\n")).contains("must look like"));
        assert!(err(base("[other]\n")).contains("unknown table"));
        assert!(err(base("name = \"again\"\n")).contains("unknown key") || err(base("name = \"again\"\n")).contains("set twice"));
        assert!(err("[package\n".into()).starts_with("line 1:"));
        assert!(err(base("[caps]\nallow = [\"fs\"\n")).contains("line 6"));
    }

    #[test]
    fn toml_values_and_comments() {
        let v = parse_toml("a = 1\nb = true\nc = \"x # not a comment\" # a comment\nd = [1, \"two\", [3]]\n[t]\ne = { f = \"g\", h = 2 }\n").unwrap();
        assert_eq!(v.get("a"), Some(&Value::Int(1)));
        assert_eq!(v.get("c").and_then(Value::as_str), Some("x # not a comment"));
        assert_eq!(v.get("d"), Some(&Value::Array(vec![Value::Int(1), Value::Str("two".into()), Value::Array(vec![Value::Int(3)])])));
        assert_eq!(v.get("t").unwrap().get("e").unwrap().get("h"), Some(&Value::Int(2)));
    }
}
