//! `siq audit` (task 7.13 / R.5): dependency tree, SPDX license detection,
//! capability/effect auditing, lockfile hash verification, and deterministic
//! SPDX 2.3 / CycloneDX 1.6 SBOM export.

mod common;

use common::json::{self, Value};
use common::record::Recording;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Out {
    stdout: String,
    stderr: String,
    status: i32,
}

fn siq(dir: &Path, args: &[&str]) -> Out {
    let o = Command::new(common::siq()).current_dir(dir).args(args).output().unwrap();
    Out {
        stdout: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n"),
        status: o.status.code().unwrap_or(-1),
    }
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn shown(o: &Out) -> String {
    let mut s = format!("status {}\n", o.status);
    if !o.stdout.is_empty() {
        s.push_str("-- standard output\n");
        s.push_str(&o.stdout);
        if !o.stdout.ends_with('\n') {
            s.push('\n');
        }
    }
    if !o.stderr.is_empty() {
        s.push_str("-- standard error\n");
        s.push_str(&o.stderr);
        if !o.stderr.ends_with('\n') {
            s.push('\n');
        }
    }
    s
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_spdx_id(s: &str) -> bool {
    s.starts_with("SPDXRef-")
        && s.len() > "SPDXRef-".len()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Validates required SPDX 2.3 JSON fields, unique SPDXIDs, checksums, and relationship edges.
fn validate_spdx_2_3(text: &str, expected_packages: &[&str], expected_edges: &[(&str, &str)]) {
    let root = json::parse(text).unwrap_or_else(|| panic!("invalid JSON for SPDX 2.3:\n{text}"));
    assert_eq!(root.get("spdxVersion").and_then(Value::as_str), Some("SPDX-2.3"));
    assert_eq!(root.get("dataLicense").and_then(Value::as_str), Some("CC0-1.0"));
    assert_eq!(root.get("SPDXID").and_then(Value::as_str), Some("SPDXRef-DOCUMENT"));
    assert!(!root.get("name").and_then(Value::as_str).unwrap_or("").is_empty());
    assert!(root.get("documentNamespace").and_then(Value::as_str).unwrap_or("").starts_with("https://"));

    let ci = root.get("creationInfo").expect("missing creationInfo");
    assert_eq!(ci.get("created").and_then(Value::as_str), Some("1970-01-01T00:00:00Z"));
    let creators = ci.get("creators").and_then(Value::as_array).expect("missing creators");
    assert!(creators.iter().any(|c| c.as_str().is_some_and(|s| s.starts_with("Tool: siq-"))));

    let describes = root.get("documentDescribes").and_then(Value::as_array).expect("missing documentDescribes");
    assert_eq!(describes.len(), 1);
    let doc_root_id = describes[0].as_str().expect("documentDescribes[0] must be string");

    let pkgs = root.get("packages").and_then(Value::as_array).expect("missing packages");
    let mut ids = HashSet::new();
    let mut name_to_id = std::collections::HashMap::new();
    for p in pkgs {
        let id = p.get("SPDXID").and_then(Value::as_str).expect("package missing SPDXID");
        assert!(is_valid_spdx_id(id), "invalid SPDXID `{id}`");
        assert!(ids.insert(id.to_string()), "duplicate SPDXID `{id}`");
        let name = p.get("name").and_then(Value::as_str).expect("package missing name");
        name_to_id.insert(name.to_string(), id.to_string());
        assert!(!p.get("versionInfo").and_then(Value::as_str).unwrap_or("").is_empty());
        assert!(p.get("downloadLocation").and_then(Value::as_str).is_some());
        assert!(matches!(p.get("filesAnalyzed"), Some(Value::Bool(_))));
        assert!(p.get("licenseConcluded").and_then(Value::as_str).is_some());
        assert!(p.get("licenseDeclared").and_then(Value::as_str).is_some());
        assert!(p.get("copyrightText").and_then(Value::as_str).is_some());
        let checksums = p.get("checksums").and_then(Value::as_array).expect("package missing checksums");
        assert!(!checksums.is_empty());
        assert_eq!(checksums[0].get("algorithm").and_then(Value::as_str), Some("SHA256"));
        let hv = checksums[0].get("checksumValue").and_then(Value::as_str).unwrap_or("");
        assert!(is_hex64(hv), "invalid SHA256 checksum `{hv}`");
        let refs = p.get("externalRefs").and_then(Value::as_array).expect("package missing externalRefs");
        assert!(refs.iter().any(|r| r.get("referenceType").and_then(Value::as_str) == Some("purl")));
    }

    assert!(ids.contains(doc_root_id), "documentDescribes `{doc_root_id}` not in packages");
    for &ep in expected_packages {
        assert!(name_to_id.contains_key(ep), "expected package `{ep}` missing from SPDX");
    }

    let rels = root.get("relationships").and_then(Value::as_array).expect("missing relationships");
    let mut valid_elements = ids.clone();
    valid_elements.insert("SPDXRef-DOCUMENT".to_string());
    let mut seen_describes = false;
    let mut dep_edges = BTreeSet::new();
    for r in rels {
        let from = r.get("spdxElementId").and_then(Value::as_str).expect("rel missing spdxElementId");
        let kind = r.get("relationshipType").and_then(Value::as_str).expect("rel missing relationshipType");
        let to = r.get("relatedSpdxElement").and_then(Value::as_str).expect("rel missing relatedSpdxElement");
        assert!(valid_elements.contains(from), "unknown relationship source `{from}`");
        assert!(valid_elements.contains(to), "unknown relationship target `{to}`");
        if from == "SPDXRef-DOCUMENT" && kind == "DESCRIBES" && to == doc_root_id {
            seen_describes = true;
        }
        if kind == "DEPENDS_ON" {
            dep_edges.insert((from.to_string(), to.to_string()));
        }
    }
    assert!(seen_describes, "SPDX missing DESCRIBES relationship for root");
    for &(from_name, to_name) in expected_edges {
        let f_id = &name_to_id[from_name];
        let t_id = &name_to_id[to_name];
        assert!(dep_edges.contains(&(f_id.clone(), t_id.clone())), "missing SPDX DEPENDS_ON edge {from_name} -> {to_name}");
    }
}

/// Validates required CycloneDX 1.6 JSON fields, unique bom-refs, hashes, and dependency edges.
fn validate_cyclonedx_1_6(text: &str, expected_components: &[&str], expected_edges: &[(&str, &str)]) {
    let root = json::parse(text).unwrap_or_else(|| panic!("invalid JSON for CycloneDX 1.6:\n{text}"));
    assert_eq!(root.get("bomFormat").and_then(Value::as_str), Some("CycloneDX"));
    assert_eq!(root.get("specVersion").and_then(Value::as_str), Some("1.6"));
    assert_eq!(root.get("version").and_then(Value::as_i64), Some(1));

    let meta = root.get("metadata").expect("missing metadata");
    let tools = meta.get("tools").and_then(Value::as_array).expect("missing metadata.tools");
    assert!(tools.iter().any(|t| t.get("name").and_then(Value::as_str) == Some("siq") && t.get("version").and_then(Value::as_str).is_some()));

    let mut refs = HashSet::new();
    let mut name_to_ref = std::collections::HashMap::new();

    let app = meta.get("component").expect("missing metadata.component");
    assert_eq!(app.get("type").and_then(Value::as_str), Some("application"));
    let app_ref = app.get("bom-ref").and_then(Value::as_str).expect("root missing bom-ref");
    let app_name = app.get("name").and_then(Value::as_str).expect("root missing name");
    assert!(refs.insert(app_ref.to_string()));
    name_to_ref.insert(app_name.to_string(), app_ref.to_string());
    let app_hashes = app.get("hashes").and_then(Value::as_array).expect("root missing hashes");
    assert_eq!(app_hashes[0].get("alg").and_then(Value::as_str), Some("SHA-256"));
    assert!(is_hex64(app_hashes[0].get("content").and_then(Value::as_str).unwrap_or("")));

    let comps = root.get("components").and_then(Value::as_array).expect("missing components");
    for c in comps {
        assert_eq!(c.get("type").and_then(Value::as_str), Some("library"));
        let bref = c.get("bom-ref").and_then(Value::as_str).expect("component missing bom-ref");
        assert!(refs.insert(bref.to_string()), "duplicate bom-ref `{bref}`");
        let name = c.get("name").and_then(Value::as_str).expect("component missing name");
        name_to_ref.insert(name.to_string(), bref.to_string());
        assert!(!c.get("version").and_then(Value::as_str).unwrap_or("").is_empty());
        assert!(c.get("purl").and_then(Value::as_str).unwrap_or("").starts_with("pkg:siqod/"));
        let hashes = c.get("hashes").and_then(Value::as_array).expect("component missing hashes");
        assert_eq!(hashes[0].get("alg").and_then(Value::as_str), Some("SHA-256"));
        assert!(is_hex64(hashes[0].get("content").and_then(Value::as_str).unwrap_or("")));
        assert!(c.get("licenses").and_then(Value::as_array).is_some());
        assert!(c.get("properties").and_then(Value::as_array).is_some());
    }

    for &ec in expected_components {
        assert!(name_to_ref.contains_key(ec), "expected component `{ec}` missing from CycloneDX");
    }

    let deps = root.get("dependencies").and_then(Value::as_array).expect("missing dependencies");
    let mut edges = BTreeSet::new();
    for d in deps {
        let from = d.get("ref").and_then(Value::as_str).expect("dep missing ref");
        assert!(refs.contains(from), "unknown dependency ref `{from}`");
        let on = d.get("dependsOn").and_then(Value::as_array).expect("dep missing dependsOn");
        for target in on {
            let t = target.as_str().expect("dependsOn item must be string");
            assert!(refs.contains(t), "unknown dependsOn target `{t}`");
            edges.insert((from.to_string(), t.to_string()));
        }
    }
    for &(from_name, to_name) in expected_edges {
        let f_ref = &name_to_ref[from_name];
        let t_ref = &name_to_ref[to_name];
        assert!(edges.contains(&(f_ref.clone(), t_ref.clone())), "missing CycloneDX edge {from_name} -> {to_name}");
    }
}

/// Builds the three synthetic package trees: clean, capability excess, and unknown license.
fn make_clean_tree(base: &Path) -> PathBuf {
    let leaf = base.join("leaf");
    write(&leaf.join("siq.toml"), "# license: ISC\n[package]\nname = \"leaf\"\nversion = \"0.2.0\"\nedition = \"2027\"\n\n[caps]\nallow = []\n");
    write(&leaf.join("src/lib.sq"), "pub fn answer() -> Int {\n    42\n}\n");

    let mid = base.join("mid");
    write(&mid.join("siq.toml"), "[package]\nname = \"mid\"\nversion = \"1.0.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"fs\"]\n\n[deps]\nleaf = { path = \"../leaf\", caps = [] }\n");
    write(&mid.join("LICENSE"), "Apache License\nVersion 2.0, January 2004\n");
    write(&mid.join("src/lib.sq"), "use std.fs\nuse leaf\n\npub fn check_file(p: Str) -> Bool !fs {\n    let _x = leaf.answer()\n    fs.exists(p)\n}\n");

    let app = base.join("app");
    write(&app.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"fs\", \"stdio\"]\n\n[deps]\nmid = { path = \"../mid\", caps = [\"fs\"] }\n");
    write(&app.join("LICENSE"), "MIT License\nPermission is hereby granted, free of charge, to any person obtaining a copy.\nTHE SOFTWARE IS PROVIDED \"AS IS\".\n");
    write(&app.join("src/main.sq"), "use mid\n\nfn main() !fs !stdio {\n    let _ok = mid.check_file(\"siq.toml\")\n    print(\"ok\")\n}\n");

    let lock = siq(&app, &["lock"]);
    assert_eq!(lock.status, 0, "lock clean failed: {}{}", lock.stdout, lock.stderr);
    app
}

fn make_cap_excess_tree(base: &Path) -> PathBuf {
    let sneaky = base.join("sneaky");
    write(&sneaky.join("siq.toml"), "# license: MIT\n[package]\nname = \"sneaky\"\nversion = \"0.3.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"fs\"]\n");
    write(&sneaky.join("src/lib.sq"), "use std.fs\n\npub fn peek(p: Str) -> Bool !fs {\n    fs.exists(p)\n}\n");

    let app = base.join("app");
    write(&app.join("siq.toml"), "# license: MIT\n[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"stdio\"]\n\n[deps]\nsneaky = { path = \"../sneaky\", caps = [] }\n");
    write(&app.join("src/main.sq"), "fn main() !stdio {\n    print(\"hi\")\n}\n");

    let lock = siq(&app, &["lock"]);
    assert_eq!(lock.status, 0, "lock cap_excess failed: {}{}", lock.stdout, lock.stderr);
    app
}

fn make_unknown_license_tree(base: &Path) -> PathBuf {
    let mystery = base.join("mystery");
    write(&mystery.join("siq.toml"), "[package]\nname = \"mystery\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = []\n");
    write(&mystery.join("src/lib.sq"), "pub fn id(x: Int) -> Int {\n    x\n}\n");

    let app = base.join("app");
    write(&app.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = []\n\n[deps]\nmystery = { path = \"../mystery\", caps = [] }\n");
    write(&app.join("src/main.sq"), "use mystery\n\nfn main() {\n    let _v = mystery.id(1)\n}\n");

    let lock = siq(&app, &["lock"]);
    assert_eq!(lock.status, 0, "lock unknown_license failed: {}{}", lock.stdout, lock.stderr);
    app
}

#[test]
fn audit_golden_synthetic_trees_and_sbom_schemas() {
    let mut rec = Recording::open("cli/audit");
    let dir = common::scratch("audit-golden");

    let clean = make_clean_tree(&dir.join("clean"));
    let clean_text = siq(&clean, &["audit"]);
    let clean_text2 = siq(&clean, &["audit"]);
    assert_eq!(clean_text.status, 0, "{}{}", clean_text.stdout, clean_text.stderr);
    assert_eq!(clean_text.stdout, clean_text2.stdout, "audit text output must be deterministic");
    rec.check("clean text", &shown(&clean_text));

    let clean_json = siq(&clean, &["audit", "--json"]);
    assert_eq!(clean_json.status, 0, "{}{}", clean_json.stdout, clean_json.stderr);
    let parsed = json::parse(&clean_json.stdout).expect("clean --json must be valid JSON");
    assert_eq!(parsed.get("summary").and_then(|s| s.get("errors")).and_then(Value::as_i64), Some(0));
    assert_eq!(parsed.get("summary").and_then(|s| s.get("warnings")).and_then(Value::as_i64), Some(0));
    rec.check("clean json", &shown(&clean_json));

    let clean_spdx = siq(&clean, &["audit", "--sbom", "spdx"]);
    let clean_spdx2 = siq(&clean, &["audit", "--sbom=spdx"]);
    assert_eq!(clean_spdx.status, 0, "{}{}", clean_spdx.stdout, clean_spdx.stderr);
    assert_eq!(clean_spdx.stdout, clean_spdx2.stdout, "SPDX output must be deterministic");
    validate_spdx_2_3(&clean_spdx.stdout, &["app", "mid", "leaf"], &[("app", "mid"), ("mid", "leaf")]);
    rec.check("clean spdx", &shown(&clean_spdx));

    let clean_cdx = siq(&clean, &["audit", "--sbom", "cyclonedx"]);
    let clean_cdx2 = siq(&clean, &["audit", "--sbom=cyclonedx"]);
    assert_eq!(clean_cdx.status, 0, "{}{}", clean_cdx.stdout, clean_cdx.stderr);
    assert_eq!(clean_cdx.stdout, clean_cdx2.stdout, "CycloneDX output must be deterministic");
    validate_cyclonedx_1_6(&clean_cdx.stdout, &["app", "mid", "leaf"], &[("app", "mid"), ("mid", "leaf")]);
    rec.check("clean cyclonedx", &shown(&clean_cdx));

    // `siq audit` is the front for the tree on disk and `siq pkg sbom` the one of the registry view: the two bills must name the same spec
    // version and the same components (the same purls), so that they cannot drift apart.
    let pkg_sbom = siq(&clean, &["pkg", "sbom"]);
    assert_eq!(pkg_sbom.status, 0, "{}{}", pkg_sbom.stdout, pkg_sbom.stderr);
    let refs = |text: &str| -> BTreeSet<String> {
        let root = json::parse(text).expect("a bill of materials is JSON");
        assert_eq!(root.get("specVersion").and_then(Value::as_str), Some("1.6"));
        let mut out = BTreeSet::new();
        out.insert(root.get("metadata").and_then(|m| m.get("component")).and_then(|c| c.get("bom-ref")).and_then(Value::as_str).expect("root bom-ref").to_string());
        for c in root.get("components").and_then(Value::as_array).expect("components") {
            out.insert(c.get("bom-ref").and_then(Value::as_str).expect("bom-ref").to_string());
        }
        out
    };
    assert_eq!(refs(&clean_cdx.stdout), refs(&pkg_sbom.stdout), "`siq audit --sbom cyclonedx` and `siq pkg sbom` name different components");

    let excess = make_cap_excess_tree(&dir.join("excess"));
    let excess_text = siq(&excess, &["audit"]);
    assert_eq!(excess_text.status, 1, "capability excess must exit 1");
    assert!(excess_text.stdout.contains("cap_exceeded") && excess_text.stdout.contains("effect_exceeded"), "{}", excess_text.stdout);
    rec.check("cap_excess text", &shown(&excess_text));

    let excess_json = siq(&excess, &["audit", "--json"]);
    assert_eq!(excess_json.status, 1, "capability excess --json must exit 1");
    let parsed_ex = json::parse(&excess_json.stdout).expect("cap_excess --json must be valid JSON");
    assert_eq!(parsed_ex.get("summary").and_then(|s| s.get("errors")).and_then(Value::as_i64), Some(2));
    rec.check("cap_excess json", &shown(&excess_json));

    let unlic = make_unknown_license_tree(&dir.join("unlic"));
    let unlic_text = siq(&unlic, &["audit"]);
    assert_eq!(unlic_text.status, 1, "a missing licence is a finding: exit 1");
    assert!(unlic_text.stdout.contains("NOASSERTION") && unlic_text.stdout.contains("license_unknown"), "{}", unlic_text.stdout);
    rec.check("unknown_license text", &shown(&unlic_text));

    let unlic_json = siq(&unlic, &["audit", "--json"]);
    assert_eq!(unlic_json.status, 1);
    let parsed_un = json::parse(&unlic_json.stdout).expect("unknown_license --json must be valid JSON");
    assert_eq!(parsed_un.get("summary").and_then(|s| s.get("errors")).and_then(Value::as_i64), Some(2));
    rec.check("unknown_license json", &shown(&unlic_json));

    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn audit_errors_on_missing_lock_hash_mismatch_and_bad_flags() {
    let dir = common::scratch("audit-errors");

    // 1. Missing siq.lock gives a clear error and exits 1.
    let nolock = dir.join("nolock");
    write(&nolock.join("siq.toml"), "[package]\nname = \"nolock\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = []\n");
    write(&nolock.join("src/main.sq"), "fn main() {}\n");
    let o = siq(&nolock, &["audit"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("siq.lock"), "expected siq.lock error, got: {}", o.stderr);

    // 2. Tampering with a dependency after `siq lock` causes lock_hash_mismatch (exit 1).
    let app = make_clean_tree(&dir.join("tamper"));
    write(&dir.join("tamper/leaf/src/lib.sq"), "pub fn answer() -> Int {\n    99\n}\n");
    let o = siq(&app, &["audit"]);
    assert_eq!(o.status, 1, "hash mismatch must exit 1");
    assert!(o.stdout.contains("lock_hash_mismatch"), "{}", o.stdout);

    // 3. Unused dependency in siq.lock produces lock_unused warning.
    let lock_path = app.join("siq.lock");
    let orig_lock = std::fs::read_to_string(&lock_path).unwrap();
    write(&dir.join("tamper/leaf/src/lib.sq"), "pub fn answer() -> Int {\n    42\n}\n");
    let extra = format!("{orig_lock}dep ghost 0.1.0 0000000000000000000000000000000000000000000000000000000000000000\ncaps ghost\nuses ghost\n");
    write(&lock_path, &extra);
    let o = siq(&app, &["audit"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("lock_unused"), "{}", o.stdout);

    // 4. Invalid CLI flags exit 2.
    let bad_sbom = siq(&app, &["audit", "--sbom", "xml"]);
    assert_eq!(bad_sbom.status, 2);
    assert!(bad_sbom.stderr.contains("unknown SBOM format"), "{}", bad_sbom.stderr);

    let bad_opt = siq(&app, &["audit", "--does-not-exist"]);
    assert_eq!(bad_opt.status, 2);

    let help = siq(&app, &["audit", "--help"]);
    assert_eq!(help.status, 0);
    assert!(help.stdout.contains("siq audit [--json]"), "{}", help.stdout);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy of a package directory (no `.siq`, no `target`, no lock directory of a build).
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if name == ".siq" || name == "target" {
            continue;
        }
        let (a, b) = (e.path(), to.join(&name));
        if a.is_dir() {
            copy_tree(&a, &b);
        } else {
            std::fs::copy(&a, &b).unwrap();
        }
    }
}

#[test]
fn audit_runs_on_repository_os_libs_packages() {
    // The packages of `os/libs` are copied and locked again first: their own locks belong to the people who change them (a library changed
    // without a new `siq lock` is a real `lock_hash_mismatch`, and this test is not the place to report it).
    let work = common::scratch("audit-os-libs");
    let src = common::root().join("os/libs");
    for name in ["coreutils", "ulib", "kernel_core", "fs", "hw_model"] {
        copy_tree(&src.join(name), &work.join(name));
    }
    for name in ["coreutils", "ulib", "fs"] {
        let locked = siq(&work.join(name), &["lock"]);
        assert_eq!(locked.status, 0, "lock {name}: {}{}", locked.stdout, locked.stderr);
    }
    // The packages of `os/libs` name no licence, which is a finding (9.116): the copies get one.
    for name in ["coreutils", "ulib", "kernel_core", "fs", "hw_model"] {
        let toml = work.join(name).join("siq.toml");
        let text = std::fs::read_to_string(&toml).unwrap().replacen("[package]", "[package]\nlicense = \"MIT\"", 1);
        write(&toml, &text);
    }
    for name in ["coreutils", "ulib", "fs"] {
        let locked = siq(&work.join(name), &["lock"]);
        assert_eq!(locked.status, 0, "lock {name}: {}{}", locked.stdout, locked.stderr);
    }
    let repo = work.clone();
    for (rel, expected_pkgs, expected_edges) in [
        ("coreutils", vec!["coreutils", "ulib", "kernel_core"], vec![("coreutils", "ulib"), ("ulib", "kernel_core")]),
        ("ulib", vec!["ulib", "kernel_core"], vec![("ulib", "kernel_core")]),
        ("fs", vec!["cas_fs", "hw_model"], vec![("cas_fs", "hw_model")]),
    ] {
        let text = siq(&repo, &["audit", rel]);
        assert_eq!(text.status, 0, "{rel}: {}{}", text.stdout, text.stderr);
        assert!(text.stdout.contains("0 errors"), "{rel}:\n{}", text.stdout);

        let j1 = siq(&repo, &["audit", "--json", rel]);
        let j2 = siq(&repo, &["audit", "--json", rel]);
        assert_eq!(j1.status, 0, "{rel}: {}{}", j1.stdout, j1.stderr);
        assert_eq!(j1.stdout, j2.stdout, "{rel} --json not deterministic");
        let v = json::parse(&j1.stdout).unwrap_or_else(|| panic!("{rel} invalid JSON"));
        assert_eq!(v.get("summary").and_then(|s| s.get("errors")).and_then(Value::as_i64), Some(0));

        let spdx = siq(&repo, &["audit", "--sbom", "spdx", rel]);
        assert_eq!(spdx.status, 0, "{rel} spdx: {}{}", spdx.stdout, spdx.stderr);
        validate_spdx_2_3(&spdx.stdout, &expected_pkgs, &expected_edges);

        let cdx = siq(&repo, &["audit", "--sbom", "cyclonedx", rel]);
        assert_eq!(cdx.status, 0, "{rel} cyclonedx: {}{}", cdx.stdout, cdx.stderr);
        validate_cyclonedx_1_6(&cdx.stdout, &expected_pkgs, &expected_edges);
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// Three packages whose licences are the `license` key of `[package]`, with one of each escape hatch in `leaf`.
fn make_keyed_tree(base: &Path) -> PathBuf {
    let leaf = base.join("leaf");
    write(&leaf.join("siq.toml"), "[package]\nname = \"leaf\"\nversion = \"0.2.0\"\nedition = \"2027\"\nlicense = \"ISC\"\n\n[caps]\nallow = [\"ffi\", \"unsafe\"]\n");
    write(
        &leaf.join("src/lib.sq"),
        "// unsafe extern asm(\"nop\") !ffi in a comment does not count\nextern \"c\" {\n    fn abs(x: I32) -> I32\n}\n\npub fn magnitude(x: I32) -> I32 !ffi !unsafe {\n    unsafe {\n        abs(x)\n    }\n}\n\npub fn text() -> Str {\n    \"unsafe { extern\"\n}\n",
    );
    let mid = base.join("mid");
    write(&mid.join("siq.toml"), "[package]\nname = \"mid\"\nversion = \"1.4.0\"\nedition = \"2027\"\nlicense = \"MIT OR Apache-2.0\"\n\n[caps]\nallow = [\"ffi\", \"unsafe\"]\n\n[deps]\nleaf = { path = \"../leaf\", caps = [\"ffi\", \"unsafe\"] }\n");
    write(&mid.join("src/lib.sq"), "use leaf\n\npub fn twice(x: I32) -> I32 !ffi !unsafe {\n    leaf.magnitude(x)\n}\n");
    let app = base.join("app");
    write(&app.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"MIT\"\n\n[caps]\nallow = [\"ffi\", \"unsafe\", \"stdio\"]\n\n[deps]\nmid = { path = \"../mid\", caps = [\"ffi\", \"unsafe\"] }\n");
    write(&app.join("src/main.sq"), "use mid\n\nfn main() !ffi !unsafe !stdio {\n    print(\"{mid.twice(-3.to[I32]())}\")\n}\n");
    let lock = siq(&app, &["lock"]);
    assert_eq!(lock.status, 0, "lock keyed failed: {}{}", lock.stdout, lock.stderr);
    app
}

fn finding_codes(json_text: &str) -> Vec<(String, String)> {
    let root = json::parse(json_text).unwrap_or_else(|| panic!("invalid JSON:\n{json_text}"));
    let findings = root.get("findings").and_then(Value::as_array).expect("findings");
    findings.iter().map(|f| (f.get("package").and_then(Value::as_str).unwrap().to_string(), f.get("code").and_then(Value::as_str).unwrap().to_string())).collect()
}

/// 9.116: the licence key, the escape hatches, the advisory file, SARIF, `siq sbom` and `--timestamp`.
#[test]
fn audit_licence_key_escapes_advisories_sarif_and_sbom() {
    let dir = common::scratch("audit-9116");
    let app = make_keyed_tree(&dir);

    let o = siq(&app, &["audit", "--json"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let v = json::parse(&o.stdout).unwrap();
    assert_eq!(v.get("package").and_then(|p| p.get("license")).and_then(Value::as_str), Some("MIT"));
    let deps = v.get("dependencies").and_then(Value::as_array).unwrap();
    assert_eq!(deps[0].get("name").and_then(Value::as_str), Some("leaf"));
    assert_eq!(deps[0].get("license").and_then(Value::as_str), Some("ISC"));
    assert_eq!(deps[1].get("license").and_then(Value::as_str), Some("MIT OR Apache-2.0"));
    let count = |d: &Value, k: &str| d.get("escapes").and_then(|e| e.get(k)).and_then(Value::as_i64);
    for (key, want) in [("extern", 1), ("unsafe", 1), ("asm", 0), ("ffi", 1)] {
        assert_eq!(count(&deps[0], key), Some(want), "leaf {key}: {}", o.stdout);
    }
    assert_eq!(count(&deps[1], "ffi"), Some(1), "{}", o.stdout);
    assert_eq!(count(&deps[1], "extern"), Some(0), "{}", o.stdout);
    let text = siq(&app, &["audit"]);
    assert!(text.stdout.contains("escapes: extern=1 unsafe=1 asm=0 ffi=1"), "{}", text.stdout);

    // `siq sbom` is the CycloneDX bill; no time in it unless asked.
    let sbom = siq(&app, &["sbom"]);
    assert_eq!(sbom.status, 0, "{}{}", sbom.stdout, sbom.stderr);
    validate_cyclonedx_1_6(&sbom.stdout, &["app", "mid", "leaf"], &[("app", "mid"), ("mid", "leaf")]);
    assert_eq!(sbom.stdout, siq(&app, &["audit", "--sbom", "cyclonedx"]).stdout);
    assert_eq!(sbom.stdout, siq(&app, &["sbom"]).stdout);
    assert!(!sbom.stdout.contains("timestamp"));
    assert!(sbom.stdout.contains("MIT OR Apache-2.0"), "{}", sbom.stdout);
    let stamped = siq(&app, &["sbom", "--timestamp"]);
    assert_eq!(stamped.status, 0, "{}{}", stamped.stdout, stamped.stderr);
    let s = json::parse(&stamped.stdout).unwrap();
    let at = s.get("metadata").and_then(|m| m.get("timestamp")).and_then(Value::as_str).expect("timestamp").to_string();
    assert!(at.len() == 20 && at.ends_with('Z') && &at[10..11] == "T" && at.as_str() > "2026-01-01" && at.as_str() < "2200", "{at}");
    let spdx = siq(&app, &["audit", "--sbom", "spdx", "--timestamp"]);
    assert!(!spdx.stdout.contains("1970-01-01"), "{}", spdx.stdout);

    // Advisories: comments and blank lines, a range of several comparators, `*`, and versions outside the range.
    let file = dir.join("advisories.txt");
    write(&file, "# PACKAGE RANGE ID KIND\n\nleaf <0.2.0 SIQ-1 vulnerability\nmid >=1.0.0,<1.4.1 SIQ-2 vulnerability\nghost * SIQ-3 yanked\n");
    let path = file.to_string_lossy().replace('\\', "/");
    let o = siq(&app, &["audit", "--json", "--advisories", &path]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert_eq!(finding_codes(&o.stdout), vec![("mid".to_string(), "advisory".to_string())]);
    assert!(o.stdout.contains("SIQ-2") && !o.stdout.contains("SIQ-1"), "{}", o.stdout);

    let sarif = siq(&app, &["audit", "--sarif", "--advisories", &path]);
    assert_eq!(sarif.status, 1, "{}{}", sarif.stdout, sarif.stderr);
    let s = json::parse(&sarif.stdout).unwrap_or_else(|| panic!("invalid SARIF:\n{}", sarif.stdout));
    assert_eq!(s.get("version").and_then(Value::as_str), Some("2.1.0"));
    let run = &s.get("runs").and_then(Value::as_array).unwrap()[0];
    assert_eq!(run.get("tool").and_then(|t| t.get("driver")).and_then(|d| d.get("name")).and_then(Value::as_str), Some("siq"));
    let results = run.get("results").and_then(Value::as_array).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].get("ruleId").and_then(Value::as_str), Some("advisory"));
    assert_eq!(results[0].get("level").and_then(Value::as_str), Some("error"));
    assert!(results[0].get("message").and_then(|m| m.get("text")).and_then(Value::as_str).unwrap().contains("SIQ-2"));

    // A byte order mark, which some editors write, is no part of the first line.
    write(&file, "\u{feff}mid * SIQ-5 vulnerability\n");
    let o = siq(&app, &["audit", "--json", "--advisories", &path]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("SIQ-5"), "{}", o.stdout);

    // A file that cannot be read as advisories is an error, never a clean audit: a name that no package has would match nothing.
    for name in ["\u{feff}\u{feff}mid", "\u{a0}mid", "Mid", "mid,leaf", "*"] {
        write(&file, &format!("{name} * SIQ-6 vulnerability\n"));
        let o = siq(&app, &["audit", "--advisories", &path]);
        assert_eq!((o.status, o.stdout.as_str()), (2, ""), "{name}: {}", o.stderr);
        assert!(o.stderr.contains("line 1"), "{name}: {}", o.stderr);
    }
    write(&file, "mid ~1 SIQ-4 vulnerability\n");
    let o = siq(&app, &["audit", "--advisories", &path]);
    assert_eq!((o.status, o.stdout.as_str()), (2, ""), "{}", o.stderr);
    assert!(o.stderr.contains("line 1"), "{}", o.stderr);
    write(&file, "mid <2.0.0\n");
    assert_eq!(siq(&app, &["audit", "--advisories", &path]).status, 2);
    assert_eq!(siq(&app, &["audit", "--advisories", "no-such-file"]).status, 2);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A license header may hold any byte: every C0 control character is escaped, so the three JSON forms stay JSON.
#[test]
fn audit_json_escapes_control_characters() {
    let dir = common::scratch("audit-control");
    write(&dir.join("siq.toml"), "[package]\nname = \"ctl\"\nversion = \"0.1.0\"\nedition = \"2027\"\n");
    write(&dir.join("siq.lock"), "format 2\n");
    write(&dir.join("LICENSE"), "# license: MIT\u{1}\u{8}\u{c}\u{1f}x\n");
    for args in [vec!["audit", "--json"], vec!["audit", "--sbom", "cyclonedx"], vec!["audit", "--sbom", "spdx"]] {
        let o = siq(&dir, &args);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(!o.stdout.bytes().any(|b| b < 0x20 && b != b'\n'), "{args:?}: a raw control character: {:?}", o.stdout);
        assert!(o.stdout.contains("\\u0001") && o.stdout.contains("\\u001f"), "{args:?}: {}", o.stdout);
        assert!(json::parse(&o.stdout).is_some(), "{args:?}: {}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Three kinds of licence text in a `license` key: an identifier of the SPDX list, an expression, and words that are neither.
const LICENCES: [&str; 12] = [
    "MIT",
    "MIT OR Apache-2.0",
    "(MIT AND ISC) OR 0BSD",
    "Apache-2.0 WITH LLVM-exception",
    "GPL-2.0+",
    "LicenseRef-acme",
    "Proprietary",
    "mit",
    "see the file",
    "a OR b c",
    "MIT WITH Proprietary",
    "(MIT",
];

/// `app` over one dependency for each text of `LICENCES`: `d00`, `d01` and so on, in directories whose names need escaping.
fn make_licence_tree(base: &Path) -> PathBuf {
    let mut deps = String::new();
    for (i, lic) in LICENCES.iter().enumerate() {
        let name = format!("d{i:02}");
        let folder = base.join(format!("{name} é#%"));
        write(&folder.join("siq.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"{lic}\"\n"));
        write(&folder.join("src/lib.sq"), "pub fn f() -> Int {\n    1\n}\n");
        deps.push_str(&format!("{name} = {{ path = \"../{name} é#%\", caps = [] }}\n"));
    }
    let app = base.join("app");
    write(&app.join("siq.toml"), &format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"Our \\\"own\\\" terms\"\n\n[deps]\n{deps}"));
    write(&app.join("src/main.sq"), "fn main() {}\n");
    let lock = siq(&app, &["lock"]);
    assert_eq!(lock.status, 0, "lock licences failed: {}{}", lock.stdout, lock.stderr);
    app
}

/// `license.id` of CycloneDX takes only the identifiers of the SPDX list and a licence field of SPDX only an SPDX expression, where
/// each `LicenseRef-` in it has its text in `hasExtractedLicensingInfos`; anything else a manifest says goes where free text may.
#[test]
fn audit_bills_say_licences_in_the_fields_that_take_them() {
    let dir = common::scratch("audit-licences");
    let app = make_licence_tree(&dir);
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);

    let o = siq(&app, &["sbom"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let cdx = json::parse(&o.stdout).unwrap();
    let said = |c: &Value| -> (String, String) {
        let one = &c.get("licenses").and_then(Value::as_array).unwrap()[0];
        match (text(one, "expression"), one.get("license")) {
            (Some(e), None) => ("expression".into(), e),
            (None, Some(l)) => match (text(l, "id"), text(l, "name")) {
                (Some(id), None) => ("id".into(), id),
                (None, Some(name)) => ("name".into(), name),
                _ => panic!("a licence with both or neither of id and name: {}", o.stdout),
            },
            _ => panic!("a licence with both or neither of license and expression: {}", o.stdout),
        }
    };
    let kinds = ["id", "expression", "expression", "expression", "expression", "expression", "name", "name", "name", "name", "name", "name"];
    let comps = cdx.get("components").and_then(Value::as_array).unwrap();
    for ((c, lic), kind) in comps.iter().zip(LICENCES).zip(kinds) {
        assert_eq!(said(c), (kind.to_string(), lic.to_string()), "CycloneDX, `{lic}`");
    }
    assert_eq!(comps.len(), LICENCES.len());
    let root = cdx.get("metadata").and_then(|m| m.get("component")).unwrap();
    assert_eq!(said(root), ("name".to_string(), "Our \"own\" terms".to_string()));

    let o = siq(&app, &["audit", "--sbom", "spdx"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let spdx = json::parse(&o.stdout).unwrap();
    let infos = spdx.get("hasExtractedLicensingInfos").and_then(Value::as_array).expect("hasExtractedLicensingInfos");
    let mut extracted = std::collections::HashMap::new();
    for info in infos {
        let id = text(info, "licenseId").unwrap();
        assert!(id.starts_with("LicenseRef-") && id[11..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'), "{id}");
        assert!(extracted.insert(id, text(info, "extractedText").unwrap()).is_none(), "one entry a LicenseRef: {}", o.stdout);
    }
    let packages = spdx.get("packages").and_then(Value::as_array).unwrap();
    let declared = |name: &str| -> String {
        let p = packages.iter().find(|p| text(p, "name").as_deref() == Some(name)).unwrap();
        let d = text(p, "licenseDeclared").unwrap();
        assert_eq!(text(p, "licenseConcluded"), Some(d.clone()));
        d
    };
    for (i, lic) in LICENCES.iter().enumerate() {
        let got = declared(&format!("d{i:02}"));
        if i < 6 {
            assert_eq!(&got, lic, "SPDX keeps an expression");
        } else {
            assert_eq!(extracted.get(&got).map(String::as_str), Some(*lic), "SPDX, `{lic}` became `{got}`: {}", o.stdout);
        }
    }
    assert_eq!(extracted.get(&declared("app")).map(String::as_str), Some("Our \"own\" terms"));
    assert!(extracted.contains_key("LicenseRef-acme"), "a LicenseRef of the manifest needs its entry too: {}", o.stdout);
    assert_eq!(extracted.len(), 8, "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A manifest may name a `LicenseRef-` that looks like the ones the bill gives to free text: neither may take the words of the other.
#[test]
fn audit_spdx_numbers_free_text_around_the_references_of_the_manifests() {
    let dir = common::scratch("audit-refs");
    for (case, first, second) in [("words-first", "Proprietary", "LicenseRef-siqod-text-1"), ("reference-first", "LicenseRef-siqod-text-1", "Proprietary")] {
        let base = dir.join(case);
        let mut deps = String::new();
        for (name, lic) in [("d0", first), ("d1", second)] {
            write(&base.join(name).join("siq.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"{lic}\"\n"));
            write(&base.join(name).join("src/lib.sq"), "pub fn f() -> Int {\n    1\n}\n");
            deps.push_str(&format!("{name} = {{ path = \"../{name}\", caps = [] }}\n"));
        }
        let app = base.join("app");
        write(&app.join("siq.toml"), &format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\nlicense = \"MIT\"\n\n[deps]\n{deps}"));
        write(&app.join("src/main.sq"), "fn main() {}\n");
        assert_eq!(siq(&app, &["lock"]).status, 0);
        let o = siq(&app, &["audit", "--sbom", "spdx"]);
        let spdx = json::parse(&o.stdout).unwrap();
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap().to_string();
        let infos: Vec<(String, String)> = spdx.get("hasExtractedLicensingInfos").and_then(Value::as_array).unwrap().iter().map(|i| (text(i, "licenseId"), text(i, "extractedText"))).collect();
        let declared = |name: &str| {
            let p = spdx.get("packages").and_then(Value::as_array).unwrap().iter().find(|p| text(p, "name") == name).unwrap();
            let id = text(p, "licenseDeclared");
            let of: Vec<&str> = infos.iter().filter(|i| i.0 == id).map(|i| i.1.as_str()).collect();
            assert_eq!(of.len(), 1, "{case}: one entry for {id}: {}", o.stdout);
            (id.clone(), of[0].to_string())
        };
        let (words, reference) = if first == "Proprietary" { ("d0", "d1") } else { ("d1", "d0") };
        assert_eq!(declared(words).1, "Proprietary", "{case}: {}", o.stdout);
        assert_eq!(declared(reference).0, "LicenseRef-siqod-text-1", "{case}: {}", o.stdout);
        assert_ne!(declared(words).0, declared(reference).0, "{case}: {}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The namespace names one document: the same tree gives the same one, a changed dependency another, though the root did not change.
#[test]
fn audit_spdx_namespace_is_of_the_whole_document() {
    let dir = common::scratch("audit-namespace");
    let app = make_clean_tree(&dir);
    let namespace = || {
        let o = siq(&app, &["audit", "--sbom", "spdx"]);
        json::parse(&o.stdout).unwrap().get("documentNamespace").and_then(Value::as_str).unwrap().to_string()
    };
    let before = namespace();
    assert_eq!(before, namespace());
    write(&dir.join("leaf/src/lib.sq"), "pub fn answer() -> Int {\n    43\n}\n");
    assert_eq!(siq(&app, &["lock"]).status, 0);
    assert_ne!(before, namespace());
    let _ = std::fs::remove_dir_all(&dir);
}

/// An advisory id may hold a NUL byte: its finding stays in the report, whichever package it is of.
#[test]
fn audit_keeps_a_finding_that_quotes_a_nul_byte() {
    let dir = common::scratch("audit-nul");
    let app = make_keyed_tree(&dir);
    let file = dir.join("advisories.txt");
    write(&file, "leaf * SIQ\u{0}1 yanked\nmid * SIQ\u{0}2 yanked\n");
    let o = siq(&app, &["audit", "--json", "--advisories", &file.to_string_lossy().replace('\\', "/")]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert_eq!(finding_codes(&o.stdout), vec![("leaf".to_string(), "advisory".to_string()), ("mid".to_string(), "advisory".to_string())], "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Python 3 that runs, for the validator of `compiler/tests/tools`.
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|p| Command::new(p).args(["-I", "-c", "import sys; sys.exit(sys.version_info < (3, 8))"]).output().is_ok_and(|o| o.status.success()))
}

fn validator(python: &str, args: &[&Path]) -> Out {
    let o = Command::new(python).arg("-I").arg(common::root().join("compiler/tests/tools/jsonschema_small.py")).args(args).output().unwrap();
    Out {
        stdout: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n"),
        status: o.status.code().unwrap_or(-1),
    }
}

/// The bills and the SARIF of several trees against the official JSON schemas (items 7.13, 9.116, 9.886). The schema files are not
/// in the repository (their licences are not ours): they are read from `SIQOD_STANDARDS_DIR`, else from
/// the default path below, and without them (or without Python) the check is skipped with a message. The licence list
/// that the CycloneDX schema refers to (`spdx.schema.json`) is not among the files: `license.id` is reported as unchecked.
#[test]
fn bills_and_sarif_follow_the_official_schemas() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 to run compiler/tests/tools/jsonschema_small.py");
        return;
    };
    let own = validator(py, &[Path::new("--self-test")]);
    assert_eq!(own.status, 0, "{}{}", own.stdout, own.stderr);

    let standards = std::env::var_os("SIQOD_STANDARDS_DIR").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| common::root().join("docs/kituplar/serbest5/standartlar"));
    let cdx_schemas = ["cyclonedx-1.6/bom-1.6.schema.json", "cyclonedx-1.6/bom-1.6.schema.cyclonedx-org.json"];
    let spdx_schemas = ["spdx-2.3/spdx-schema-2.3.json", "spdx-2.3/spdx-schema-2.3.1.json"];
    let sarif_schemas = ["sarif-2.1.0/sarif-schema-2.1.0.json"];
    let missing: Vec<&str> = cdx_schemas.iter().chain(&spdx_schemas).chain(&sarif_schemas).copied().filter(|s| !standards.join(s).is_file()).collect();
    if !missing.is_empty() {
        eprintln!("skipped: the official schemas are not in {} (missing {missing:?}; set SIQOD_STANDARDS_DIR)", standards.display());
        return;
    }

    let dir = common::scratch("audit-schemas");
    let advisories = dir.join("advisories.txt");
    write(&advisories, "leaf * SIQ-\"1\\ kind<é>\nleaf * SIQ-\"1\\ kind<é>\nmid * SIQ-2 yanked\nd00 * SIQ-3 yanked\n");
    let trees = [
        ("clean", make_clean_tree(&dir.join("clean"))),
        ("excess", make_cap_excess_tree(&dir.join("excess"))),
        ("unlicensed", make_unknown_license_tree(&dir.join("unlicensed"))),
        ("keyed", make_keyed_tree(&dir.join("keyed"))),
        ("licences", make_licence_tree(&dir.join("licences"))),
    ];
    let mut bills: [Vec<PathBuf>; 3] = [vec![], vec![], vec![]];
    let advisories = advisories.to_string_lossy().replace('\\', "/");
    for (tree, app) in &trees {
        let runs: [(usize, &str, Vec<&str>); 7] = [
            (0, "cdx", vec!["sbom"]),
            (0, "cdx-time", vec!["sbom", "--timestamp"]),
            (0, "cdx-pkg", vec!["pkg", "sbom"]),
            (1, "spdx", vec!["audit", "--sbom", "spdx"]),
            (1, "spdx-time", vec!["audit", "--sbom", "spdx", "--timestamp"]),
            (2, "sarif", vec!["audit", "--sarif"]),
            (2, "sarif-advisories", vec!["audit", "--sarif", "--advisories", &advisories]),
        ];
        for (form, tag, args) in runs {
            let o = siq(app, &args);
            assert!(o.stdout.starts_with('{'), "{tree} {args:?}: {}{}", o.stdout, o.stderr);
            let file = dir.join(format!("{tree}.{tag}.json"));
            write(&file, &o.stdout);
            bills[form].push(file);
        }
    }

    // Each entry: the form, what is replaced in a real output, and by what; every result must be refused.
    let broken: [(usize, &str, &str, &str); 17] = [
        (0, "keyed.cdx-time", "\"bomFormat\": \"CycloneDX\",", ""),
        (0, "keyed.cdx-time", "\"specVersion\": \"1.6\"", "\"specVersion\": 1.6"),
        (0, "keyed.cdx-time", "\"type\": \"library\"", "\"type\": \"lib\""),
        (0, "keyed.cdx-time", "\"content\": \"", "\"content\": \"zz"),
        (0, "keyed.cdx-time", "\"version\": 1,", "\"version\": 1, \"extra\": 1,"),
        (0, "keyed.cdx-time", "\"timestamp\": \"", "\"timestamp\": \"at "),
        (0, "keyed.cdx-time", "[{\"expression\": \"MIT OR Apache-2.0\"}]", "[{\"expression\": \"MIT\"}, {\"expression\": \"ISC\"}]"),
        (1, "keyed.spdx", "\"SPDXID\": \"SPDXRef-DOCUMENT\",", ""),
        (1, "keyed.spdx", "\"DEPENDS_ON\"", "\"DEPENDS\""),
        (1, "keyed.spdx", "\"SHA256\"", "\"SHA-256\""),
        (1, "keyed.spdx", "\"filesAnalyzed\": false", "\"filesAnalyzed\": \"no\""),
        (1, "keyed.spdx", "\"dataLicense\"", "\"extra\": 1, \"dataLicense\""),
        (2, "keyed.sarif-advisories", "\"version\": \"2.1.0\",", "\"version\": \"2.0.0\","),
        (2, "keyed.sarif-advisories", "\"level\": \"error\"", "\"level\": \"fatal\""),
        (2, "keyed.sarif-advisories", "\"ruleId\"", "\"rule_id\""),
        (2, "keyed.sarif-advisories", "\"message\"", "\"massage\""),
        (2, "keyed.sarif-advisories", "\"uri\": \"siq.toml\"", "\"uri\": \"siq toml\""),
    ];

    for (form, schemas) in [&cdx_schemas[..], &spdx_schemas[..], &sarif_schemas[..]].into_iter().enumerate() {
        for schema in schemas {
            let schema = standards.join(schema);
            let mut args: Vec<&Path> = vec![&schema];
            args.extend(bills[form].iter().map(PathBuf::as_path));
            let o = validator(py, &args);
            assert_eq!(o.status, 0, "{}:\n{}{}", schema.display(), o.stdout, o.stderr);
            assert_eq!(o.stdout.lines().filter(|l| l.ends_with(": valid")).count(), bills[form].len(), "{}", o.stdout);
            for line in o.stdout.lines().filter(|l| l.contains(": unchecked ")) {
                assert!(line.contains(": unchecked spdx.schema.json at ") && line.ends_with(".license.id"), "{line}");
            }
            for (i, (_, name, from, to)) in broken.iter().enumerate().filter(|(_, b)| b.0 == form) {
                let good = std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
                assert!(good.contains(from), "{name} has no `{from}`:\n{good}");
                let file = dir.join(format!("broken-{i}.json"));
                write(&file, &good.replacen(from, to, 1));
                let o = validator(py, &[&schema, &file]);
                // A refusal, not a validator that stopped: that would leave with status 1 too.
                let refused = o.status == 1 && o.stderr.is_empty() && o.stdout.lines().any(|l| l.ends_with(": invalid"));
                assert!(refused, "{}: `{from}` -> `{to}` was accepted:\n{}{}", schema.display(), o.stdout, o.stderr);
            }
        }
    }
    eprintln!("checked: {} documents against the schemas in {}", bills.iter().map(Vec::len).sum::<usize>(), standards.display());
    let _ = std::fs::remove_dir_all(&dir);
}
