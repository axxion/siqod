//! A structure-aware mutator of DER (6.3c3): a certificate or a key is read as a tree of elements and one element at a
//! time is damaged (its tag, its length bytes, its contents; removed, repeated, swapped, replaced by another element),
//! with the lengths of everything around it made right again, so that the damage reaches the parser's fields rather than
//! stopping at the outer framing. Also base64 and PEM, to hand the result to the readers that take text.
#![allow(dead_code)]

use crate::progen::Rng;

#[derive(Clone, Debug)]
pub enum Node {
    /// An element whose contents are elements (a SEQUENCE, a SET, a context tag, and strings that hold DER).
    Tree { tag: u8, skip: Vec<u8>, kids: Vec<Node>, length: Option<Vec<u8>> },
    /// An element with raw contents.
    Leaf { tag: u8, bytes: Vec<u8>, length: Option<Vec<u8>> },
}

/// The tag, the length of the header and the length of the contents of the element at the start of `b`.
fn header(b: &[u8]) -> Option<(u8, usize, usize)> {
    if b.len() < 2 {
        return None;
    }
    let tag = b[0];
    let first = b[1] as usize;
    if first < 128 {
        return Some((tag, 2, first));
    }
    let n = first - 128;
    if n < 1 || n > 4 || b.len() < 2 + n {
        return None;
    }
    let mut len = 0usize;
    for k in 0..n {
        len = len * 256 + b[2 + k] as usize;
    }
    Some((tag, 2 + n, len))
}

/// All of `b` as a sequence of elements, or none when it is not one.
fn parse_all(b: &[u8], depth: usize) -> Option<Vec<Node>> {
    let mut out = vec![];
    let mut at = 0;
    while at < b.len() {
        let (tag, h, len) = header(&b[at..])?;
        if at + h + len > b.len() {
            return None;
        }
        let body = &b[at + h..at + h + len];
        let constructed = tag & 0x20 != 0;
        let mut node = None;
        if depth < 12 && !body.is_empty() {
            if constructed {
                node = parse_all(body, depth + 1).map(|kids| Node::Tree { tag, skip: vec![], kids, length: None });
            } else if tag == 4 {
                node = parse_all(body, depth + 1).map(|kids| Node::Tree { tag, skip: vec![], kids, length: None });
            } else if tag == 3 && body[0] == 0 {
                node = parse_all(&body[1..], depth + 1).map(|kids| Node::Tree { tag, skip: vec![0], kids, length: None });
            }
        }
        out.push(node.unwrap_or(Node::Leaf { tag, bytes: body.to_vec(), length: None }));
        at += h + len;
    }
    Some(out)
}

pub fn parse(der: &[u8]) -> Option<Node> {
    let mut v = parse_all(der, 0)?;
    if v.len() == 1 {
        v.pop()
    } else {
        None
    }
}

fn length_bytes(len: usize) -> Vec<u8> {
    if len < 128 {
        vec![len as u8]
    } else if len < 256 {
        vec![0x81, len as u8]
    } else if len < 65536 {
        vec![0x82, (len >> 8) as u8, len as u8]
    } else {
        vec![0x83, (len >> 16) as u8, (len >> 8) as u8, len as u8]
    }
}

pub fn encode(n: &Node) -> Vec<u8> {
    let (tag, body, length) = match n {
        Node::Tree { tag, skip, kids, length } => {
            let mut body = skip.clone();
            for k in kids {
                body.extend(encode(k));
            }
            (*tag, body, length)
        }
        Node::Leaf { tag, bytes, length } => (*tag, bytes.clone(), length),
    };
    let mut out = vec![tag];
    match length {
        Some(l) => out.extend(l),
        None => out.extend(length_bytes(body.len())),
    }
    out.extend(body);
    out
}

/// The number of elements in the tree.
pub fn count(n: &Node) -> usize {
    match n {
        Node::Leaf { .. } => 1,
        Node::Tree { kids, .. } => 1 + kids.iter().map(count).sum::<usize>(),
    }
}

/// The path (child indices from the root) of the `i`th element in pre-order (0 is the root).
fn path_of(n: &Node, i: usize) -> Vec<usize> {
    fn walk(n: &Node, i: &mut usize, path: &mut Vec<usize>) -> bool {
        if *i == 0 {
            return true;
        }
        *i -= 1;
        if let Node::Tree { kids, .. } = n {
            for (at, k) in kids.iter().enumerate() {
                path.push(at);
                if walk(k, i, path) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }
    let mut path = vec![];
    let mut k = i;
    walk(n, &mut k, &mut path);
    path
}

fn at_path<'a>(mut n: &'a mut Node, path: &[usize]) -> &'a mut Node {
    for &p in path {
        n = match n {
            Node::Tree { kids, .. } => &mut kids[p],
            Node::Leaf { .. } => unreachable!(),
        };
    }
    n
}

fn kids_at<'a>(n: &'a mut Node, path: &[usize]) -> &'a mut Vec<Node> {
    match at_path(n, path) {
        Node::Tree { kids, .. } => kids,
        Node::Leaf { .. } => unreachable!(),
    }
}

const TAGS: [u8; 18] = [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x0c, 0x13, 0x17, 0x18, 0x30, 0x31, 0x80, 0x87, 0xa0, 0xa3, 0xff];

fn bad_lengths(rng: &mut Rng, actual: usize) -> Vec<u8> {
    let choices: Vec<Vec<u8>> = vec![
        length_bytes(actual + 1),
        length_bytes(actual.saturating_sub(1)),
        vec![0],
        vec![127],
        vec![0x80],
        vec![0x81, 0x00],
        vec![0x81, 0x05],
        vec![0x81, 0xff],
        vec![0x82, 0xff, 0xff],
        vec![0x82, 0x00, 0x05],
        vec![0x83, 0xff, 0xff, 0xff],
        vec![0x84, 0xff, 0xff, 0xff, 0xff],
        vec![0x84, 0x7f, 0xff, 0xff, 0xff],
        vec![0x85, 0x01, 0, 0, 0, 0],
        vec![0x88, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        vec![0xff],
    ];
    rng.pick(&choices).clone()
}

fn junk(rng: &mut Rng, n: usize) -> Vec<u8> {
    match rng.below(5) {
        0 => vec![0; n],
        1 => vec![0xff; n],
        2 => (0..n).map(|_| rng.below(256) as u8).collect(),
        3 => vec![0x30; n],
        _ => (0..n).map(|i| (i * 7 + 3) as u8).collect(),
    }
}

/// One damage to the `i`th element of the tree (`op` picks which; the same `i` and `op` always do the same).
/// One damage to the `i`th element of the tree (`op` picks which; the same `i` and `op` always do the same).
pub fn damage(root: &mut Node, i: usize, op: usize, rng: &mut Rng) {
    let total = count(root);
    let i = i % total;
    let path = path_of(root, i);
    // The parent's path and this element's place among its siblings (none for the root).
    let place = path.split_last().map(|(last, up)| (up.to_vec(), *last));
    match op % 12 {
        0 => match at_path(root, &path) {
            Node::Tree { tag, .. } | Node::Leaf { tag, .. } => *tag = *rng.pick(&TAGS),
        },
        1 => {
            let actual = encode(at_path(root, &path)).len();
            let l = bad_lengths(rng, actual);
            match at_path(root, &path) {
                Node::Tree { length, .. } | Node::Leaf { length, .. } => *length = Some(l),
            }
        }
        2 => {
            if let Some((up, at)) = place {
                kids_at(root, &up).remove(at);
            }
        }
        3 => {
            if let Some((up, at)) = place {
                let v = kids_at(root, &up);
                let copy = v[at].clone();
                v.insert(at, copy);
            }
        }
        4 => {
            if let Some((up, at)) = place {
                let v = kids_at(root, &up);
                if v.len() > 1 {
                    let other = (at + 1) % v.len();
                    v.swap(at, other);
                }
            }
        }
        5 => match at_path(root, &path) {
            Node::Leaf { bytes, .. } => {
                let n = bytes.len();
                *bytes = junk(rng, n);
            }
            Node::Tree { kids, .. } => kids.clear(),
        },
        6 => match at_path(root, &path) {
            Node::Leaf { bytes, .. } => {
                bytes.pop();
            }
            Node::Tree { kids, .. } => {
                kids.pop();
            }
        },
        7 => {
            let n = 1 + rng.below(4) as usize;
            let extra = junk(rng, n);
            match at_path(root, &path) {
                Node::Leaf { bytes, .. } => bytes.extend(extra),
                Node::Tree { kids, .. } => kids.push(Node::Leaf { tag: 2, bytes: vec![1], length: None }),
            }
        }
        8 => {
            // another element of the tree in this one's place
            let k = rng.below(total as u64) as usize;
            let src_path = path_of(root, k);
            let src = at_path(root, &src_path).clone();
            *at_path(root, &path) = src;
        }
        9 => match at_path(root, &path) {
            Node::Leaf { bytes, .. } => bytes.clear(),
            Node::Tree { kids, .. } => {
                let copy = kids.clone();
                kids.extend(copy);
            }
        },
        10 => match at_path(root, &path) {
            Node::Leaf { bytes, .. } => {
                if !bytes.is_empty() {
                    let at = rng.below(bytes.len() as u64) as usize;
                    bytes[at] ^= 1 << rng.below(8);
                }
            }
            Node::Tree { tag, .. } => *tag ^= 0x20,
        },
        _ => {
            // a leaf made long, a tree made into a leaf of its own bytes
            let n = 200 + rng.below(300) as usize;
            let extra = junk(rng, n);
            let node = at_path(root, &path);
            match node {
                Node::Leaf { bytes, .. } => bytes.extend(extra),
                Node::Tree { tag, .. } => {
                    let t = *tag;
                    let whole = encode(node);
                    *node = Node::Leaf { tag: t, bytes: whole, length: None };
                }
            }
        }
    }
}

/// `der` with `damages` damages, each at a random element.
pub fn mutate(rng: &mut Rng, der: &[u8], damages: usize) -> Vec<u8> {
    let Some(mut tree) = parse(der) else { return der.to_vec() };
    for _ in 0..damages {
        let i = rng.below(count(&tree) as u64) as usize;
        let op = rng.below(12) as usize;
        damage(&mut tree, i, op, rng);
    }
    encode(&tree)
}

// ------------------------------------------------------------------------------------------------ base64 and PEM

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn unbase64(text: &str) -> Vec<u8> {
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = vec![];
    for ch in text.bytes() {
        let Some(v) = B64.iter().position(|&c| c == ch) else { continue };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    out
}

pub fn pem(label: &str, der: &[u8]) -> String {
    let b = base64(der);
    let mut s = format!("-----BEGIN {label}-----\n");
    for line in b.as_bytes().chunks(64) {
        s.push_str(std::str::from_utf8(line).unwrap());
        s.push('\n');
    }
    s.push_str(&format!("-----END {label}-----\n"));
    s
}

/// The DER of each `label` block in `text`.
pub fn pem_blocks(text: &str, label: &str) -> Vec<Vec<u8>> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let mut out = vec![];
    let mut at = 0;
    while let Some(i) = text[at..].find(&begin) {
        let from = at + i + begin.len();
        let Some(j) = text[from..].find(&end) else { break };
        out.push(unbase64(&text[from..from + j]));
        at = from + j + end.len();
    }
    out
}
