//! `std.base64` (9.666, F-020 of the third independent review): `decode` and `decode_bytes` read canonical text only (RFC 4648: sections 3.2 and 3.3, no character outside the alphabet and `=` only as the exact padding;
//! section 3.5, the unused bits of the last character are zero; the two alphabets are not mixed; the unpadded form of the URL alphabet is read), and `decode_lenient` and `decode_bytes_lenient` read what the old
//! functions read (white space, either alphabet, a padding that is missing or short, any unused bits). The test writes a program that holds the text of each case and prints both answers, and compares them with a
//! decoder written here, from the RFC, that shares nothing with the library: the vectors of RFC 4648 section 10 and about two thousand mutations of encodings (a padding dropped, added, moved or doubled; the last
//! character raised to each of the 64 values; the alphabets swapped or mixed; white space put in; the text cut; a character that is no Base64).

mod common;

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode(bytes: &[u8], abc: &[u8; 64], pad: bool) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let w = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        let n = chunk.len() + 1;
        for k in 0..4 {
            if k < n {
                out.push(abc[((w >> (18 - 6 * k)) & 63) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

fn value(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some((c - b'A') as u32),
        b'a'..=b'z' => Some((c - b'a') as u32 + 26),
        b'0'..=b'9' => Some((c - b'0') as u32 + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// The groups of 6 bits to bytes: the bytes, and the bits that no byte uses.
fn pack(sixes: &[u32]) -> (Vec<u8>, u32) {
    let (mut acc, mut bits, mut out) = (0u32, 0, vec![]);
    for &v in sixes {
        acc = (acc << 6 | v) & 0xFFFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    (out, if bits == 0 { 0 } else { acc & ((1 << bits) - 1) })
}

/// RFC 4648 as `decode_bytes` documents it.
fn canonical(text: &[u8]) -> Option<Vec<u8>> {
    let pad = text.iter().rev().take_while(|&&c| c == b'=').count();
    if pad > 2 {
        return None;
    }
    let body = &text[..text.len() - pad];
    let std = body.iter().any(|&c| c == b'+' || c == b'/');
    let url = body.iter().any(|&c| c == b'-' || c == b'_');
    if std && url {
        return None;
    }
    let sixes: Option<Vec<u32>> = body.iter().map(|&c| value(c)).collect();
    let sixes = sixes?;
    let n = sixes.len();
    if n % 4 == 1 || (pad > 0 && (n + pad) % 4 != 0) {
        return None;
    }
    let (out, rest) = pack(&sixes);
    if rest != 0 {
        return None;
    }
    Some(out)
}

/// What the old decoder read: white space (`\t \n \r` and the space) anywhere, either alphabet in any mixture, `=` only after the data and at most two, no group of one character, the unused bits ignored.
fn lenient(text: &[u8]) -> Option<Vec<u8>> {
    let mut sixes = vec![];
    let mut pad = 0;
    for &c in text {
        if matches!(c, b'\t' | b'\n' | b'\r' | b' ') {
            continue;
        }
        if c == b'=' {
            pad += 1;
        } else if let Some(v) = value(c) {
            if pad > 0 {
                return None;
            }
            sixes.push(v);
        } else {
            return None;
        }
    }
    if sixes.len() % 4 == 1 || pad > 2 {
        return None;
    }
    Some(pack(&sixes).0)
}

fn literal(text: &[u8]) -> String {
    let mut s = String::from("\"");
    for &c in text {
        match c {
            b'"' => s.push_str("\\\""),
            b'\\' => s.push_str("\\\\"),
            b'{' => s.push_str("\\{"),
            b'\n' => s.push_str("\\n"),
            b'\r' => s.push_str("\\r"),
            b'\t' => s.push_str("\\t"),
            c => s.push(c as char),
        }
    }
    s.push('"');
    s
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn show(r: Option<Vec<u8>>) -> String {
    match r {
        Some(b) => format!("ok {}", hex(&b)),
        None => "err".to_string(),
    }
}

/// The texts: every canonical form of short byte strings, and mutations of each.
fn cases() -> Vec<Vec<u8>> {
    let mut x = 0x2545F4914F6CDD1Du64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut out: Vec<Vec<u8>> = vec![];
    // RFC 4648 section 10, and the empty text.
    for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
        out.push(encode(s.as_bytes(), STD, true).into_bytes());
    }
    for _ in 0..90 {
        let len = (next() % 9) as usize;
        let bytes: Vec<u8> = (0..len).map(|_| (next() >> 7) as u8).collect();
        for (abc, pad) in [(STD, true), (STD, false), (URL, true), (URL, false)] {
            let t = encode(&bytes, abc, pad).into_bytes();
            out.push(t.clone());
            // A padding dropped, added, doubled, tripled, or put in the middle.
            let mut m = t.clone();
            m.push(b'=');
            out.push(m);
            let mut m = t.clone();
            m.extend_from_slice(b"==");
            out.push(m);
            let mut m = t.clone();
            m.extend_from_slice(b"===");
            out.push(m);
            if t.len() > 1 {
                let mut m = t.clone();
                m.insert(t.len() / 2, b'=');
                out.push(m);
                let mut m = t.clone();
                m.pop();
                out.push(m);
                let mut m = t.clone();
                m[0] = b'!';
                out.push(m);
            }
            // The last character of the data at each of the 64 values: only the ones whose unused bits are zero are canonical.
            let data = t.iter().rposition(|&c| c != b'=');
            if let Some(at) = data {
                for &c in abc.iter() {
                    let mut m = t.clone();
                    m[at] = c;
                    out.push(m);
                }
            }
            // White space in front, inside, at the end, a line break in the middle; a character above 127.
            for ws in [b" ".as_slice(), b"\n", b"\r\n", b"\t"] {
                let mut m = ws.to_vec();
                m.extend_from_slice(&t);
                out.push(m);
                let mut m = t.clone();
                m.extend_from_slice(ws);
                out.push(m);
                let mut m = t.clone();
                m.insert(t.len() / 2, ws[0]);
                out.push(m);
            }
            let mut m = t.clone();
            m.push(0xC3);
            m.push(0xA9);
            out.push(m);
            // The alphabets swapped, and mixed.
            let swapped: Vec<u8> = t.iter().map(|&c| match c { b'+' => b'-', b'/' => b'_', b'-' => b'+', b'_' => b'/', c => c }).collect();
            out.push(swapped);
            let mut m = t.clone();
            m.extend_from_slice(b"+");
            out.push(m);
            let mut m = t.clone();
            if !m.is_empty() {
                m.insert(0, b'-');
                m.push(b'/');
            }
            out.push(m);
        }
    }
    out
}

#[test]
fn the_decoders_read_what_the_rfc_says_and_what_the_lenient_ones_say() {
    let cases = cases();
    assert!(cases.len() > 2000, "{} cases", cases.len());
    let mut src = String::from("use std.base64\n\nfn show(r: Res[Bytes, Str]) -> Str {\n  match r {\n    ok(b) => \"ok {b.hex()}\"\n    err(_) => \"err\"\n  }\n}\n\nfn main() {\n  let cases: List[Str] = [\n");
    for c in &cases {
        // The texts above 127 are not UTF-8 `Str`s by themselves: this one is the character U+00E9 written as its two bytes.
        let text = String::from_utf8_lossy(c).into_owned();
        assert_eq!(text.as_bytes(), c.as_slice(), "a case that is not UTF-8");
        src.push_str(&format!("    {},\n", literal(c)));
    }
    src.push_str("  ]\n  for s in cases {\n    print(\"{show(base64.decode_bytes(s))} {show(base64.decode_bytes_lenient(s))}\")\n  }\n}\n");
    let dir = common::program("base64_sweep.sq", &src);
    let o = common::siq_in(&dir, &["run", "base64_sweep.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), cases.len(), "{}", o.stderr);
    let mut bad = vec![];
    let (mut strict_ok, mut strict_err) = (0, 0);
    for (c, got) in cases.iter().zip(&lines) {
        let want = format!("{} {}", show(canonical(c)), show(lenient(c)));
        if canonical(c).is_some() {
            strict_ok += 1;
        } else {
            strict_err += 1;
        }
        if *got != want {
            bad.push(format!("{:?}: got `{got}`, want `{want}`", String::from_utf8_lossy(c)));
        }
        // What the canonical reader takes, the lenient reader takes the same way.
        if let (Some(a), Some(b)) = (canonical(c), lenient(c)) {
            assert_eq!(a, b);
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    assert!(strict_ok > 500 && strict_err > 1000, "{strict_ok} canonical, {strict_err} refused: the sweep must hold both");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The vectors of RFC 4648 section 10 and the cases of the finding: `decode_bytes` refuses the padding that is wrong and the bits that are set.
#[test]
fn the_cases_of_the_finding_and_the_rfc_vectors() {
    let src = "use std.base64\n\nfn show(r: Res[Bytes, Str]) -> Str {\n  match r {\n    ok(b) => \"ok {b.hex()}\"\n    err(e) => \"err {e}\"\n  }\n}\n\nfn main() {\n  for s in [\"\", \"Zg==\", \"Zm8=\", \"Zm9v\", \"Zm9vYg==\", \"Zm9vYmE=\", \"Zm9vYmFy\", \"QQ==\", \"QR==\", \"QQ=\", \"QQ\", \"Q\", \"QQ===\", \"QUI=\", \"QUJ=\", \"QUI\", \"AA==AA==\", \"AB==\", \"/w==\", \"_w==\", \"_w\", \"/w\", \"-/\", \"Zm9v\\nYmFy\", \" Zm9v\", \"Zm9v=\"] {\n    print(\"{s.len()} {show(base64.decode_bytes(s))}\")\n  }\n}\n";
    let dir = common::program("base64_vectors.sq", src);
    let o = common::siq_in(&dir, &["run", "base64_vectors.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let got: Vec<&str> = o.stdout.lines().collect();
    let ok = |hex: &str| format!("ok {hex}");
    // RFC 4648 section 10.
    assert_eq!(got[0], format!("0 {}", ok("")));
    assert_eq!(got[1], format!("4 {}", ok("66")));
    assert_eq!(got[2], format!("4 {}", ok("666f")));
    assert_eq!(got[3], format!("4 {}", ok("666f6f")));
    assert_eq!(got[4], format!("8 {}", ok("666f6f62")));
    assert_eq!(got[5], format!("8 {}", ok("666f6f6261")));
    assert_eq!(got[6], format!("8 {}", ok("666f6f626172")));
    // The finding: `QR==` has bits that no byte uses, `QQ=` and `QQ===` have the wrong padding.
    assert_eq!(got[7], format!("4 {}", ok("41")));
    assert!(got[8].contains("err") && got[8].contains("no byte uses"), "{}", got[8]);
    assert!(got[9].contains("wrong padding"), "{}", got[9]);
    assert_eq!(got[10], format!("2 {}", ok("41")));
    assert!(got[11].contains("wrong length"), "{}", got[11]);
    assert!(got[12].contains("err"), "{}", got[12]);
    assert_eq!(got[13], format!("4 {}", ok("4142")));
    assert!(got[14].contains("no byte uses"), "{}", got[14]);
    assert_eq!(got[15], format!("3 {}", ok("4142")));
    assert!(got[16].contains("after the padding"), "{}", got[16]);
    assert!(got[17].contains("no byte uses"), "{}", got[17]);
    assert_eq!(got[18], format!("4 {}", ok("ff")));
    assert_eq!(got[19], format!("4 {}", ok("ff")));
    assert_eq!(got[20], format!("2 {}", ok("ff")));
    assert_eq!(got[21], format!("2 {}", ok("ff")));
    assert!(got[22].contains("mixed"), "{}", got[22]);
    assert!(got[23].contains("not Base64 at byte 4"), "{}", got[23]);
    assert!(got[24].contains("not Base64 at byte 0"), "{}", got[24]);
    assert!(got[25].contains("wrong padding"), "{}", got[25]);
    let _ = std::fs::remove_dir_all(&dir);
}
