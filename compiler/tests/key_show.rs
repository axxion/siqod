//! The types of the library that hold keys, passwords or session secrets write `<redacted>` for them in every text a value
//! can turn into (`"{x}"`, `print`, `log`, inside a struct, a list, a map, an `Opt` or a `Res`, the text of a failed
//! assertion), on the interpreter and natively. A scan of `compiler/std` keeps the list from falling behind: a struct that
//! looks as if it holds a secret, or any public struct of the modules that handle keys, must have its own `Show` or be
//! listed here with the reason it needs none.

mod common;

use std::collections::BTreeSet;

/// The modules whose public structs are all listed, by name: a new one fails the scan until somebody decides.
const KEY_MODULES: [&str; 11] = ["crypto", "h2", "hpack", "mldsa", "mlkem", "netplay", "pg", "save", "sha3", "slhdsa", "tls"];

/// Public structs of those modules (and others the scan picks up by a field name) that hold nothing to hide.
const PLAIN: [&str; 18] = [
    // Parameters, limits, tables and results with no key in them.
    "crypto.ParamError", "crypto.PasswordLimits", "h2.Err", "h2.Frame", "h2.Options", "hpack.Field", "hpack.Huff", "netplay.SimConfig", "netplay.Stats",
    "pg.DbError", "pg.Stmt", "pg.Col", "pg.Rows", "pg.Notification", "save.Decoded", "save.Loaded", "save.Info",
    // Holds a `save.Format`, whose `Show` hides the key.
    "save.Store",
];

/// Public structs whose secrets are all behind a `Shared` (written `<Shared>`), behind a type with its own `Show`, or a
/// `Secret`; or whose only data is what the program itself put on a simulated or plain transport.
const COVERED: [&str; 7] = ["netplay.SimNet", "netplay.SimTransport", "netplay.UdpTransport", "pg.Conn", "pg.Options", "tls.Conn", "tls.Half"];

/// Public structs that hold nothing secret but are of a key module.
const PUBLIC_ONLY: [&str; 1] = ["tls.Options"];

/// Public enums of those modules with a payload that is not a secret (numbers, what failed, data the program asked for).
const PLAIN_ENUMS: [&str; 6] = ["crypto.PasswordParams", "netplay.Event", "pg.Err", "pg.Value", "save.Err", "tls.Err"];

/// Field names that say a secret is inside, for the modules outside `KEY_MODULES`.
const NAMES: [&str; 14] = ["key", "sk", "dk", "psk", "secret", "password", "passwd", "token", "cookie", "priv_key", "private_key", "headers", "hdrs", "vars"];

/// Structs outside the key modules that have such a field and hide nothing: the field is not a credential (the key of a
/// keyboard or of a memory map, a skeleton, the number that says which fake is installed).
const NAMED_PLAIN: [&str; 15] = [
    "anim.Machine", "fs.File", "fs.Installed", "fs.Memory", "net.Fake", "net.Installed", "uefi.MemoryMap", "ui_node.Act", "ui_node.Activation",
    "ui_node.Event", "ui_node.Style", "web.Event", "web_fake.Answer", "web_fake.Req", "window.Event",
];

struct Found {
    name: String,
    public: bool,
    fields: Vec<(String, String)>,
}

fn structs(module: &str, text: &str) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let public = line.starts_with("pub struct ");
        if public || line.starts_with("struct ") {
            let rest = line.trim_start_matches("pub ").trim_start_matches("struct ");
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            out.push(Found { name: format!("{module}.{name}"), public, fields: Vec::new() });
            open = !line.trim_end().ends_with('}');
        } else if open && line.starts_with('}') {
            open = false;
        } else if open && !line.trim_start().starts_with("//") {
            let l = line.trim_start().trim_start_matches("pub ").trim_start_matches("priv ");
            if let Some((f, t)) = l.split_once(':') {
                out.last_mut().unwrap().fields.push((f.trim().to_string(), t.trim().to_string()));
            }
        }
    }
    out
}

fn has_show(text: &str, name: &str) -> bool {
    text.lines().any(|l| {
        l.starts_with("impl") && l.contains("Show for ") && {
            let target = l.split("Show for ").nth(1).unwrap();
            target.split(['[', '{', ' ']).next() == Some(name)
        }
    })
}

/// The structs of one module that are not accounted for.
fn unlisted(module: &str, text: &str) -> Vec<String> {
    let listed: BTreeSet<&str> = PLAIN.iter().chain(&COVERED).chain(&PUBLIC_ONLY).chain(&NAMED_PLAIN).copied().collect();
    let mut out = Vec::new();
    for s in structs(module, text) {
        let key_module = KEY_MODULES.contains(&module);
        // A `Secret` hides itself, a number or a flag under such a name is a setting (`checksum_seed`, `private`).
        let named = s.fields.iter().any(|(f, t)| NAMES.contains(&f.as_str()) && !t.starts_with("secret.Secret") && t != "Bool");
        if s.public && (key_module || named) && !has_show(text, &s.name) && !listed.contains(s.name.as_str()) {
            out.push(s.name);
        }
    }
    if KEY_MODULES.contains(&module) {
        for name in payload_enums(module, text) {
            if !has_show(text, &name) && !PLAIN_ENUMS.contains(&name.as_str()) {
                out.push(name);
            }
        }
    }
    out
}

/// The public enums of a module that have a variant with fields.
fn payload_enums(module: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<String> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("pub enum ") {
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            open = (!line.trim_end().ends_with('}')).then(|| format!("{module}.{name}"));
        } else if line.starts_with('}') {
            open = None;
        } else if line.split("//").next().is_some_and(|l| l.contains(['(', '{'])) {
            out.extend(open.take());
        }
    }
    out
}

#[test]
fn every_struct_that_may_hold_a_secret_has_a_show_or_a_reason() {
    let mut missing = Vec::new();
    for e in std::fs::read_dir(common::root().join("compiler/std")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "sq") {
            let module = p.file_stem().unwrap().to_string_lossy().into_owned();
            missing.extend(unlisted(&module, &std::fs::read_to_string(&p).unwrap()));
        }
    }
    missing.sort();
    assert!(missing.is_empty(), "give each of these a `Show` that writes <redacted> for what is secret, or list it in this file with the reason: {missing:?}");
}

#[test]
fn the_scan_catches_a_new_key_type() {
    let new = "pub struct SessionKey{\nbytes:Bytes\n}\n";
    assert_eq!(unlisted("tls", new), ["tls.SessionKey"]);
    assert_eq!(unlisted("oauth", "pub struct Grant{\npub token:Str\n}\n"), ["oauth.Grant"]);
    assert!(unlisted("tls", &format!("{new}impl Show for tls.SessionKey{{\n}}\n")).is_empty());
    assert_eq!(unlisted("tls", "pub enum Ticket{\nResume(Bytes)\nNone\n}\n"), ["tls.Ticket"]);
}

const PROGRAM: &str = r#"
use std.crypto
use std.h2
use std.hpack
use std.http
use std.log
use std.mldsa
use std.mlkem
use std.netplay
use std.pg
use std.proc
use std.save
use std.secret
use std.sha3
use std.slhdsa
use std.tls
use std.ws

@derive(Show)
struct Holder[T] {
    v: T
}

// The bytes as a list writes them, without the brackets, so that a part of a longer list matches.
fn part(b: Bytes) -> Str {
    let t = b.show()
    t[1..t.len() - 1]
}

fn hidden[T: Show](name: Str, v: T, secrets: List[Str]) !stdio {
    var m: Map[Str, T] = Map.new()
    m.insert("k", v)
    let o = some(v)
    let r: Res[T, Str] = ok(v)
    let texts = ["{v}", v.show(), "{Holder { v: v }}", "{[v]}", "{(1, v)}", o.show(), r.show(), "{m}"]
    var bad = 0
    for t in texts {
        if not t.contains("<redacted>") {
            bad += 1
        }
        for s in secrets {
            if t.contains(s) {
                bad += 1
            }
        }
    }
    print("{name} {bad}")
}

fn main() -> () !stdio !net !env {
    let kem = mlkem.keygen(mlkem.Param.Mlkem512, Bytes.of([1] * 32), Bytes.of([2] * 32)).unwrap()
    let enc = mlkem.encaps(kem.ek, Bytes.of([3] * 32)).unwrap()
    let dsa = mldsa.keygen(mldsa.Param.Mldsa44, Bytes.of([4] * 32)).unwrap()
    let slh = slhdsa.keygen(slhdsa.Param.Shake128f, Bytes.of([5] * 16), Bytes.of([6] * 16), Bytes.of([7] * 16)).unwrap()
    hidden("mlkem.KeyPair", kem, [part(kem.dk[0..16])])
    hidden("mlkem.Encapsulated", enc, [part(enc.secret[0..16])])
    hidden("mldsa.KeyPair", dsa, [part(dsa.sk[dsa.sk.len() - 32..dsa.sk.len()])])
    hidden("slhdsa.KeyPair", slh, [part(slh.sk[0..16])])
    let key = Bytes.of([171] * 32)
    let pieces = ["171, 171, 171"]
    hidden("crypto.Aead", crypto.aead(crypto.Cipher.ChaCha20Poly1305, key), pieces)
    hidden("crypto.Aead aes", crypto.aead(crypto.Cipher.Aes256Gcm, key), pieces)
    var h = crypto.hasher(crypto.Hash.Sha256)
    h.update(key)
    hidden("crypto.Hasher", h, pieces)
    var s = sha3.Hasher.new_256()
    s.update(key)
    hidden("sha3.Hasher", s, ["st: ["])
    var x = sha3.Xof.shake128()
    x.absorb(key)
    hidden("sha3.Xof", x, ["st: ["])
    var o = pg.options()
    o.password = secret.Secret.new("hunter2-canary")
    var core = pg.core(o, Bytes.of([]))
    core.start()
    hidden("pg.Core", core, ["hunter2"])
    hidden("h2.Core", h2.client(h2.options()), ["buf:"])
    var e = hpack.encoder(4096)
    let _b = e.encode([("cookie", "sid=hunter2-canary")])
    hidden("hpack.Encoder", e, ["hunter2"])
    hidden("hpack.Decoder", hpack.decoder(4096, 4096), ["statics"])
    var c = netplay.config()
    c.psk = key
    c.token = 918273645
    hidden("netplay.Config", c, ["171, 171", "918273645"])
    let net1 = netplay.sim(netplay.sim_config())
    let at = net.Addr { host: "10.0.0.1", port: 7000 }
    hidden("netplay.Server", netplay.listen(net1.endpoint(at), c), ["171, 171"])
    hidden("netplay.Client", netplay.connect(net1.endpoint(net.Addr { host: "10.0.0.2", port: 7001 }), at, c), ["171, 171", "priv_key"])
    hidden("save.Format", save.Format.new().with_key(key), pieces)
    let cmd = proc.command("tool").env("TOKEN", "hunter2-canary").stdin("hunter2-canary".to_bytes())
    hidden("proc.Command", cmd, ["hunter2", "104, 117, 110"])
    let heads = [("Authorization", "Bearer hunter2-canary"), ("cookie", "sid=hunter2-canary"), ("Set-Cookie", "sid=hunter2-canary"), ("Accept", "text/plain")]
    hidden("http.Request", http.Request { method: "GET", path: "/", query: "", headers: heads, body: Bytes.of([]) }, ["hunter2"])
    hidden("http.Response", http.Response { status: 200, headers: heads, body: Bytes.of([]) }, ["hunter2"])
    hidden("http.Head", http.Head { line: "HTTP/1.1 200 OK", version: "HTTP/1.1", status: 200, headers: heads }, ["hunter2"])
    hidden("http.Call", http.Call { method: "GET", url: "http://example.test/", headers: heads, body: Bytes.of([]) }, ["hunter2"])
    hidden("h2.Event", h2.Event.Headers(1, heads, true), ["hunter2"])
    var w = ws.options()
    w.headers = heads
    hidden("ws.Options", w, ["hunter2"])
    let id = tls.identity(CERTS, KEY).unwrap()
    hidden("tls.Identity", id, ["78, 67, 242, 68"])
    log.info("logged {enc}")
    log.info("logged {kem}")
    log.info("logged {dsa}")
    log.info("logged {slh}")
    log.info("logged {id}")
    print("{http.Request { method: "GET", path: "/", query: "", headers: heads, body: Bytes.of([]) }.headers.len()}")
}

test "the text of a failed assertion with an AEAD key" {
    let a = crypto.aead(crypto.Cipher.ChaCha20Poly1305, Bytes.of([171] * 32))
    assert false, "{Holder { v: a }}"
}

test "the text of a failed assertion with a key pair" {
    let kem = mlkem.keygen(mlkem.Param.Mlkem512, Bytes.of([1] * 32), Bytes.of([2] * 32)).unwrap()
    assert false, "{Holder { v: kem }}"
}
"#;

const NAMES_OF_CASES: [&str; 26] = [
    "mlkem.KeyPair", "mlkem.Encapsulated", "mldsa.KeyPair", "slhdsa.KeyPair", "crypto.Aead", "crypto.Aead aes", "crypto.Hasher", "sha3.Hasher", "sha3.Xof",
    "pg.Core", "h2.Core", "hpack.Encoder", "hpack.Decoder", "netplay.Config", "netplay.Server", "netplay.Client", "save.Format", "proc.Command",
    "http.Request", "http.Response", "http.Head", "http.Call", "h2.Event", "ws.Options", "tls.Identity", "4",
];

fn source() -> String {
    let certs = common::root().join("compiler/tests/h2/certs");
    let pem = |name: &str| std::fs::read_to_string(certs.join(name)).unwrap().replace('\r', "").replace('\n', "\\n");
    PROGRAM.replace("CERTS", &format!("\"{}\"", pem("chain.pem"))).replace("KEY)", &format!("\"{}\")", pem("key.pem")))
}

fn check(stdout: &str, stderr: &str) {
    let got: Vec<&str> = stdout.lines().collect();
    let want: Vec<String> = NAMES_OF_CASES.iter().map(|n| if *n == "4" { n.to_string() } else { format!("{n} 0") }).collect();
    assert_eq!(got, want, "a number above 0 counts the texts that showed a secret or had no marker\n{stderr}");
    let logged: Vec<&str> = stderr.lines().filter(|l| l.contains(" logged ")).collect();
    assert_eq!(logged.len(), 5, "{stderr}");
    // A line of the log is cut when it is long; the secret comes after the public part, so ask for the marker only
    // where the line holds it, and never for the bytes of a key.
    for l in &logged {
        assert!(l.contains("<redacted>") || l.contains("bytes dropped)"), "{l}");
    }
    assert!(logged[0].contains("secret: <redacted>") && logged[4].contains("tls.Identity"), "{stderr}");
    assert!(!stderr.contains("78, 67, 242, 68"), "{stderr}");
}

#[test]
fn no_text_of_a_key_holding_value_has_the_secret() {
    let dir = common::program("keys.sq", &source());
    let o = common::siq_in(&dir, &["run", "keys.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    check(&o.stdout, &o.stderr);
    let exe = dir.join(if cfg!(windows) { "keys.exe" } else { "keys" });
    let b = common::siq_in(&dir, &["build", "keys.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    let r = common::out_of(common::output_within(&mut std::process::Command::new(&exe)).unwrap());
    assert_eq!(r.status, 0, "{}", r.stderr);
    check(&r.stdout, &r.stderr);
    let t = common::siq_in(&dir, &["test", "keys.sq"]);
    let text = format!("{}{}", t.stdout, t.stderr);
    assert_ne!(t.status, 0, "{text}");
    assert!(text.contains("key: <redacted>") && text.contains("mlkem.KeyPair") && !text.contains("171, 171, 171"), "{text}");
}

#[test]
fn an_exponent_longer_than_8_bytes_is_refused_as_given() {
    let dir = common::program("rsa.sq", RSA);
    let o = common::siq_in(&dir, &["run", "rsa.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(o.stdout.lines().collect::<Vec<_>>(), ["3 true", "8 true", "9 false", "100 false"]);
}

const RSA: &str = r#"
use std.crypto

fn x(h: Str) -> Bytes {
    var out: List[Int] = []
    var i = 0
    while i + 1 < h.len() {
        out.push("0123456789abcdef".find(h[i..i + 1]).unwrap() * 16 + "0123456789abcdef".find(h[i + 1..i + 2]).unwrap())
        i += 2
    }
    Bytes.of(out)
}

fn main() {
    let n = x("99aa067a6d950d784431abf35429703ff37987406e95202de39959c5380265994b42a32d2ede10fed1f531b5ecb9377966e791e6f3ac4ccece9ff26d7ab2e9f90753d7f6f401659d226e14ad1ea731ed8fd9e8b6d04eb6fef489531a0fa3f6ea5704ba886c7086adac4e2ff0c46073068c26b0dbee24e2bc02729149bda8d7fdfe728776cfbfbec20b6964ec7ccee51207c0a74fcfc3908b40e550437cc2a14913fc62ab8aaf415e657d909ce6891fbe41b520e52dfa4b19d65d7cae7d8b505c43b2ff7bd3813b5b7990467fb0f856d9052bd8931a3d1eb10a36b8d2fc98650349c28a3ba44ce8aa01b670fd37f9de22df7b7eef2f864fb099ba5889b91a227f")
    let h = x("dab03d542f8c8b3c873a5a8acca90abb11d2cbb511b6e385e432166108bdf268")
    let sig = x("261f73e03b33582911eeb7c9ce2515d85909c4e11d8da1516beaa657a0f0a4aad969f4737be339a68ea01bc5b9d788438b5bf405438ae737c644b7ba1261a45fddb60838db39f509995e77103f647e3fd0fb6efaa4b2a483a2c1a0e2a9d156addd8384681a09debe9444868390a28a903f6e2422ebd2a6cc3c38a5fad2519ce1b8d61ec1f4b47661f683db7e1b561fde99a7f7492ee03c77c1764cb2d8fd71ec71021979e214c38550f9e97e187074e4770f773332818689e3b0a5ac33e997fded2c0f6af3dcd598572dae2dbd912a302925f944b96a5971f74c8c2f101fb40746e3b27dcadf8e95870f39ffa206521bb909ca5eda5ecde0b4578b042b7e9c7c")
    for len in [3, 8, 9, 100] {
        let e = Bytes.of([0] * (len - 3)).plus(x("010001"))
        print("{len} {crypto.rsa_verify(n, e, crypto.Hash.Sha256, false, h, sig)}")
    }
}
"#;
