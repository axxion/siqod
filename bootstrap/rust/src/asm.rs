//! The text of inline `asm` (`docs/design.md` §11): x86-64 instructions in Intel order, one per line or
//! separated by `;`, over `rax`, `rcx`, `rdx` and the operands `{e}` the string interpolates (each in a
//! register the compiler picks; written here as `{0}`, `{1}`, ... in order). `asm` gives the final `rax`.
//! The instructions are those of the code generator's encoder, so they also run on AArch64 through the
//! same translation; control flow and the registers the compiler keeps are not available.

/// An operand: a register (0-15, as `x64::Reg`), an operand `{k}`, an immediate or memory.
#[derive(Clone, Debug, PartialEq)]
pub enum Opd {
    Reg(u8),
    Arg(u8),
    Imm(i64),
    /// `[base + index * scale + disp]`, base and index as registers or operands.
    Mem(Box<Opd>, Option<(Box<Opd>, u8)>, i32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ins {
    pub op: String,
    pub args: Vec<Opd>,
}

/// Instructions without operands, with their x86-64 bytes; `true` when AArch64 has an equivalent.
pub const PLAIN: &[(&str, &[u8], bool)] = &[
    ("nop", &[0x90], true),
    ("pause", &[0xF3, 0x90], true),
    ("mfence", &[0x0F, 0xAE, 0xF0], true),
    ("lfence", &[0x0F, 0xAE, 0xE8], true),
    ("sfence", &[0x0F, 0xAE, 0xF8], true),
    ("int3", &[0xCC], true),
    ("cli", &[0xFA], false),
    ("sti", &[0xFB], false),
    ("hlt", &[0xF4], false),
    ("rdtsc", &[0x0F, 0x31], false),
];

const TWO: &[&str] = &["mov", "lea", "add", "sub", "and", "or", "xor", "cmp", "test", "imul", "shl", "shr", "sar"];
const ONE: &[&str] = &["neg", "not"];

fn reg(name: &str) -> Option<u8> {
    match name {
        "rax" => Some(0),
        "rcx" => Some(1),
        "rdx" => Some(2),
        _ => None,
    }
}

/// The registers of the code generator that `asm` may not name.
const KEPT: &[&str] = &["rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];

fn number(t: &str) -> Option<i64> {
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let v = match t.strip_prefix("0x") {
        Some(h) if !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()) => i64::from_str_radix(h, 16).ok()?,
        _ if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) => t.parse::<i64>().ok()?,
        _ => return None,
    };
    let v = if neg { -v } else { v };
    (i32::MIN as i64..=i32::MAX as i64).contains(&v).then_some(v)
}

fn simple(t: &str, args: usize) -> Result<Opd, String> {
    let t = t.trim();
    if let Some(k) = t.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        return match k.parse::<u8>() {
            Ok(k) if (k as usize) < args => Ok(Opd::Arg(k)),
            _ => Err(format!("`{t}` is not an operand")),
        };
    }
    if let Some(r) = reg(t) {
        return Ok(Opd::Reg(r));
    }
    if t == "cl" {
        return Ok(Opd::Reg(1));
    }
    if KEPT.contains(&t) {
        return Err(format!("`{t}` belongs to the compiler: use `rax`, `rcx`, `rdx` and operands `{{e}}`"));
    }
    match number(t) {
        Some(v) => Ok(Opd::Imm(v)),
        None => Err(format!("`{t}` is not a register (`rax`, `rcx`, `rdx`), an operand or a 32-bit number")),
    }
}

fn operand(t: &str, args: usize) -> Result<Opd, String> {
    let t = t.trim();
    let Some(inner) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) else { return simple(t, args) };
    // Terms joined by `+` (a displacement may be negative).
    let (mut base, mut index, mut disp) = (None, None, 0i64);
    for term in inner.replace('-', "+-").split('+').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((r, s)) = term.split_once('*') {
            let scale = match s.trim() {
                "1" => 1,
                "2" => 2,
                "4" => 4,
                "8" => 8,
                _ => return Err(format!("the scale of `{term}` must be 1, 2, 4 or 8")),
            };
            let r = simple(r, args)?;
            if !matches!(r, Opd::Reg(_) | Opd::Arg(_)) || index.is_some() {
                return Err(format!("`{t}` is not an address"));
            }
            index = Some((Box::new(r), scale));
            continue;
        }
        match simple(term, args)? {
            Opd::Imm(v) => disp += v,
            r if base.is_none() => base = Some(Box::new(r)),
            r if index.is_none() => index = Some((Box::new(r), 1)),
            _ => return Err(format!("`{t}` is not an address")),
        }
    }
    let Some(base) = base else { return Err(format!("`{t}` has no base register")) };
    let disp = i32::try_from(disp).map_err(|_| format!("the displacement of `{t}` does not fit in 32 bits"))?;
    Ok(Opd::Mem(base, index, disp))
}

/// The instructions of `text` (operands written `{0}`...`{args-1}`), or what is wrong with them.
pub fn parse(text: &str, args: usize) -> Result<Vec<Ins>, String> {
    if args > 6 {
        return Err("`asm` takes at most six operands".into());
    }
    let mut out = vec![];
    for line in text.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty()) {
        let (op, rest) = line.split_once(' ').unwrap_or((line, ""));
        let op = op.to_ascii_lowercase();
        let ops: Vec<&str> = if rest.trim().is_empty() { vec![] } else { rest.split(',').collect() };
        let want = if PLAIN.iter().any(|p| p.0 == op) {
            0
        } else if TWO.contains(&op.as_str()) {
            2
        } else if ONE.contains(&op.as_str()) {
            1
        } else {
            return Err(format!("`{op}` is not an instruction `asm` knows (it knows {}, {}, {})", PLAIN.iter().map(|p| p.0).collect::<Vec<_>>().join(" "), TWO.join(" "), ONE.join(" ")));
        };
        if ops.len() != want {
            return Err(format!("`{op}` takes {want} operand{}, found {}", if want == 1 { "" } else { "s" }, ops.len()));
        }
        let args_of: Result<Vec<Opd>, String> = ops.iter().map(|o| operand(o, args)).collect();
        let a = args_of?;
        let reg_like = |o: &Opd| matches!(o, Opd::Reg(_) | Opd::Arg(_));
        let fine = match (op.as_str(), a.as_slice()) {
            (_, []) => true,
            ("neg" | "not", [d]) => reg_like(d),
            ("mov", [d, s]) => reg_like(d) || matches!(d, Opd::Mem(..)) && !matches!(s, Opd::Mem(..)),
            ("lea", [d, s]) => reg_like(d) && matches!(s, Opd::Mem(..)),
            ("test" | "imul", [d, s]) => reg_like(d) && reg_like(s),
            ("shl" | "shr" | "sar", [d, s]) => reg_like(d) && (matches!(s, Opd::Imm(0..=63)) || *s == Opd::Reg(1) && ops[1].trim() == "cl"),
            (_, [d, s]) => reg_like(d) || matches!(d, Opd::Mem(..)) && matches!(s, Opd::Imm(_)),
            _ => false,
        };
        let shift = matches!(op.as_str(), "shl" | "shr" | "sar");
        if !fine || (!shift && ops.iter().any(|o| o.trim() == "cl")) {
            return Err(format!("`{line}` has operands `{op}` does not take"));
        }
        out.push(Ins { op, args: a });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_and_operands() {
        let a = parse("mov rax, {0}\nadd rax, [{1} + rcx*8 + 16]; shl rax, cl\nrdtsc", 2).unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(a[1].args[1], Opd::Mem(Box::new(Opd::Arg(1)), Some((Box::new(Opd::Reg(1)), 8)), 16));
        assert!(parse("push rax", 0).unwrap_err().contains("not an instruction"));
        assert!(parse("mov rbx, 1", 0).unwrap_err().contains("belongs to the compiler"));
        assert!(parse("mov rax, {1}", 1).is_err());
        assert!(parse("lea rax, rcx", 0).is_err());
        assert!(parse("mov [rax], [rcx]", 0).is_err());
        assert!(parse("add rax, cl", 0).is_err());
    }
}
