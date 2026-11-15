//! `siq.lock`: the content of every dependency, and the public API a release promised.
//!
//! The lock file pins each dependency by a SHA-256 over its manifest and sources, so a
//! build reads exactly the code that was locked. It also holds, after `siq lock
//! --release`, the public API of the package at that version, which `siq semver` compares
//! with the current one: a removed or changed item needs a major version (a minor one
//! before 1.0), a new item a minor one (a patch one before 1.0).
//!
//! The format is one record per line:
//!
//! ```text
//! dep greet 1.4.2 <sha256>
//! api 1.4.2
//! net/http: pub fn get<TAB>pub fn get(url:Str)->Str
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use crate::manifest::{Package, Resolved, MANIFEST};

pub const LOCK: &str = "siq.lock";

// ------------------------------------------------------------------ SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, c) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hash of a package: its manifest and sources, by relative path, with line breaks
/// normalized, so the same content hashes the same on every machine.
pub fn package_hash(package: &Package) -> String {
    let mut files = vec![package.root.join(MANIFEST)];
    files.extend(package.sources());
    let mut data = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&package.root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        let body = std::fs::read_to_string(&f).unwrap_or_default().replace("\r\n", "\n");
        data.extend_from_slice(format!("{rel}\0{}\0", body.len()).as_bytes());
        data.extend_from_slice(body.as_bytes());
    }
    hex(&sha256(&data))
}

// ----------------------------------------------------------------- the file

#[derive(Clone, Debug, PartialEq)]
pub struct LockDep {
    pub name: String,
    pub version: String,
    pub hash: String,
}

/// The API a release promised: `module: item` records by key.
#[derive(Clone, Debug, PartialEq)]
pub struct Baseline {
    pub version: String,
    pub items: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lock {
    pub deps: Vec<LockDep>,
    pub api: Option<Baseline>,
}

impl Lock {
    pub fn render(&self) -> String {
        let mut out = String::new();
        for d in &self.deps {
            out.push_str(&format!("dep {} {} {}\n", d.name, d.version, d.hash));
        }
        if let Some(b) = &self.api {
            out.push_str(&format!("api {}\n", b.version));
            for (k, v) in &b.items {
                out.push_str(&format!("{k}\t{v}\n"));
            }
        }
        out
    }

    pub fn parse(text: &str) -> Result<Lock, String> {
        let mut lock = Lock::default();
        for (n, line) in text.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("dep ") {
                let parts: Vec<&str> = rest.split(' ').collect();
                let [name, version, hash] = parts[..] else { return Err(format!("{LOCK} line {}: expected `dep <name> <version> <sha256>`", n + 1)) };
                lock.deps.push(LockDep { name: name.into(), version: version.into(), hash: hash.into() });
            } else if let Some(version) = line.strip_prefix("api ") {
                lock.api = Some(Baseline { version: version.into(), items: BTreeMap::new() });
            } else if let (Some(b), Some((k, v))) = (lock.api.as_mut(), line.split_once('\t')) {
                b.items.insert(k.into(), v.into());
            } else {
                return Err(format!("{LOCK} line {}: unrecognized record", n + 1));
            }
        }
        Ok(lock)
    }
}

pub fn read(root: &Path) -> Result<Option<Lock>, String> {
    let file = root.join(LOCK);
    if !file.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&file).map_err(|e| format!("cannot read `{}`: {e}", file.display()))?;
    Lock::parse(&text).map(Some)
}

/// The dependencies as they are on disk now, sorted by name.
pub fn current_deps(resolved: &[Resolved]) -> Vec<LockDep> {
    let mut deps: Vec<LockDep> = resolved.iter().map(|r| LockDep { name: r.package.manifest.name.clone(), version: r.package.manifest.version.clone(), hash: package_hash(&r.package) }).collect();
    deps.sort_by(|a, b| a.name.cmp(&b.name));
    deps
}

/// Check the dependencies against the lock, writing the lock when there is none.
pub fn verify(package: &Package, resolved: &[Resolved]) -> Result<(), String> {
    if resolved.is_empty() {
        return Ok(());
    }
    let current = current_deps(resolved);
    match read(&package.root)? {
        None => write(&package.root, &Lock { deps: current, api: None }),
        Some(lock) => {
            for d in &current {
                match lock.deps.iter().find(|l| l.name == d.name) {
                    None => return Err(format!("dependency `{}` is not in {LOCK}; run `siq lock` to add it", d.name)),
                    Some(l) if l.hash != d.hash => {
                        return Err(format!("dependency `{}` differs from {LOCK} (locked {}, found {}); run `siq lock` to accept the change", d.name, &l.hash[..12.min(l.hash.len())], &d.hash[..12]));
                    }
                    Some(_) => {}
                }
            }
            Ok(())
        }
    }
}

pub fn write(root: &Path, lock: &Lock) -> Result<(), String> {
    let file = root.join(LOCK);
    std::fs::write(&file, lock.render()).map_err(|e| format!("cannot write `{}`: {e}", file.display()))
}

// --------------------------------------------------------------------- API

/// The public API of the package: one record per public item and per public method,
/// keyed by module and signature head, valued by the full signature without docs.
pub fn api_items(package: &Package) -> BTreeMap<String, String> {
    let mut items = BTreeMap::new();
    for path in package.sources() {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let module = path.strip_prefix(package.root.join("src")).unwrap_or(&path).with_extension("").to_string_lossy().replace('\\', "/");
        let file = crate::source::SourceFile::new(module.clone(), text);
        let Ok(project) = crate::tools::Project::load(&file) else { continue };
        for chunk in crate::tools::api(&project, None).split("\n\n") {
            let lines: Vec<&str> = chunk.lines().filter(|l| !l.trim_start().starts_with("///")).map(str::trim).filter(|l| !l.is_empty()).collect();
            let Some((head, rest)) = lines.split_first() else { continue };
            if head.starts_with("impl") {
                for m in rest.iter().filter(|l| **l != "}") {
                    items.insert(format!("{module}: {head} {}", key(m)), (*m).to_string());
                }
            } else {
                items.insert(format!("{module}: {}", key(head)), lines.join("|"));
            }
        }
    }
    items
}

/// `pub fn get` for `pub fn get(url:Str)->Str`, `pub struct P` for `pub struct P{`.
fn key(line: &str) -> String {
    line.split(['(', '{', '[', ':', '=']).next().unwrap_or(line).trim().to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bump {
    None,
    Patch,
    Minor,
    Major,
}

#[derive(Debug, Default)]
pub struct Changes {
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub added: Vec<String>,
}

impl Changes {
    pub fn between(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> Changes {
        let mut c = Changes::default();
        for (k, v) in old {
            match new.get(k) {
                None => c.removed.push(k.clone()),
                Some(n) if n != v => c.changed.push(k.clone()),
                Some(_) => {}
            }
        }
        c.added = new.keys().filter(|k| !old.contains_key(*k)).cloned().collect();
        c
    }

    /// What the change demands of the version, in the sense of semantic versioning.
    pub fn required(&self) -> Bump {
        if !self.removed.is_empty() || !self.changed.is_empty() {
            Bump::Major
        } else if !self.added.is_empty() {
            Bump::Minor
        } else {
            Bump::None
        }
    }
}

fn parts(v: &str) -> (u64, u64, u64) {
    let mut it = v.split('.').map(|p| p.parse().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// How far `new` is from `old`: a major, minor or patch step (before 1.0 each is one step down).
pub fn bump_between(old: &str, new: &str) -> Bump {
    let (o, n) = (parts(old), parts(new));
    if n <= o {
        return Bump::None;
    }
    let step = if n.0 > o.0 {
        Bump::Major
    } else if n.1 > o.1 {
        Bump::Minor
    } else {
        Bump::Patch
    };
    // Before 1.0 the minor version is the breaking one.
    if o.0 == 0 && n.0 == 0 {
        match step {
            Bump::Minor => Bump::Major,
            Bump::Patch => Bump::Minor,
            s => s,
        }
    } else {
        step
    }
}

/// The verdict of `siq semver`: `Ok` with a summary, or `Err` with what the version must be.
pub fn semver(package: &Package, lock: &Lock) -> Result<String, String> {
    let Some(base) = &lock.api else { return Err(format!("{LOCK} has no API baseline; run `siq lock --release` at a release")) };
    let now = api_items(package);
    let changes = Changes::between(&base.items, &now);
    let need = changes.required();
    let have = bump_between(&base.version, &package.manifest.version);
    let list = |label: &str, v: &[String]| if v.is_empty() { String::new() } else { format!("\n  {label}: {}", v.join(", ")) };
    let detail = format!("{}{}{}", list("removed", &changes.removed), list("changed", &changes.changed), list("added", &changes.added));
    if have >= need {
        Ok(format!("version {} after {}: {} item(s) removed or changed, {} added{detail}", package.manifest.version, base.version, changes.removed.len() + changes.changed.len(), changes.added.len()))
    } else {
        let wanted = match need {
            Bump::Major => "major",
            _ => "minor",
        };
        Err(format!("the public API changed since {} but the version is {}: it needs a {wanted} bump{detail}", base.version, package.manifest.version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha256(long.as_bytes())), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    }

    #[test]
    fn a_lock_round_trips() {
        let lock = Lock {
            deps: vec![LockDep { name: "greet".into(), version: "1.4.2".into(), hash: "ab".repeat(32) }],
            api: Some(Baseline { version: "0.3.0".into(), items: BTreeMap::from([("net/http: pub fn get".into(), "pub fn get(u:Str)->Str".into())]) }),
        };
        assert_eq!(Lock::parse(&lock.render()).unwrap(), lock);
        assert!(Lock::parse("nonsense").is_err());
    }

    #[test]
    fn versions_and_changes_map_to_bumps() {
        assert_eq!(bump_between("1.2.3", "1.2.4"), Bump::Patch);
        assert_eq!(bump_between("1.2.3", "1.3.0"), Bump::Minor);
        assert_eq!(bump_between("1.2.3", "2.0.0"), Bump::Major);
        assert_eq!(bump_between("1.2.3", "1.2.3"), Bump::None);
        assert_eq!(bump_between("0.3.1", "0.4.0"), Bump::Major, "a minor step before 1.0 may break");
        assert_eq!(bump_between("0.3.1", "0.3.2"), Bump::Minor);
        let old = BTreeMap::from([("a".to_string(), "x".to_string()), ("b".to_string(), "y".to_string())]);
        let mut new = old.clone();
        assert_eq!(Changes::between(&old, &new).required(), Bump::None);
        new.insert("c".into(), "z".into());
        assert_eq!(Changes::between(&old, &new).required(), Bump::Minor);
        new.insert("a".into(), "changed".into());
        assert_eq!(Changes::between(&old, &new).required(), Bump::Major);
        new.remove("b");
        assert_eq!(Changes::between(&old, &new).removed, ["b"]);
    }
}
