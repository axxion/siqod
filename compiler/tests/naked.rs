//! `@naked` (9.637, REQ-006 of the operating-system plan): a function with no prologue and no epilogue, whose body is the whole code. The body is
//! `asm("...")` texts of the naked assembler (`selfhost/src/nakedasm.sq`: all sixteen registers, `push` `pop` `call` `jmp`, `gs:[off]`) and the `std.x86`
//! instructions that take no operand. What is tested here needs no processor: the bytes of every form in an image (each cross-checked once with GNU `as`
//! and `objdump`, see the Log of item 9.637), that the first instruction is the entry that `x86.fn_addr` gives, and every refusal. A run on a machine
//! (a `syscall` entry that a Ring 3 program calls) is `tests/x86_qemu.rs`.

mod common;

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() || needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

fn image(src: &str, target: &str) -> Vec<u8> {
    match common::build_target("t.sq", src, target, false) {
        Some(Ok(b)) => b,
        other => panic!("not built for {target}: {:?}\n{src}", other.map(|r| r.err())),
    }
}

/// A program that holds the naked function `body` (text of `asm`, one statement) and takes its address.
fn program(body: &str) -> String {
    format!("use std.x86\n\nfn helper(a: U64, b: U64) -> U64 !noalloc !nopanic {{\na.wrap_add(b)\n}}\n\n@naked\nfn entry() !ring0 !unsafe !noalloc !nopanic {{\nunsafe {{\n{body}\n}}\n}}\n\nfn main() !ring0 !unsafe {{\nunsafe {{\nlet a = x86.fn_addr(entry)\nio.print(\"{{a > 0}}\")\n}}\n}}\n")
}

/// Every form of the naked assembler and the bytes of its instruction. The expected bytes are the ones GNU `as -msyntax=intel` writes.
const FORMS: &[(&str, &[u8])] = &[
    ("swapgs", &[0x0F, 0x01, 0xF8]),
    ("mov gs:[0xA0], rsp", &[0x65, 0x48, 0x89, 0x24, 0x25, 0xA0, 0, 0, 0]),
    ("mov rsp, gs:[0xA8]", &[0x65, 0x48, 0x8B, 0x24, 0x25, 0xA8, 0, 0, 0]),
    ("mov gs:[0x1234], r9", &[0x65, 0x4C, 0x89, 0x0C, 0x25, 0x34, 0x12, 0, 0]),
    ("mov r10, gs:[0x10]", &[0x65, 0x4C, 0x8B, 0x14, 0x25, 0x10, 0, 0, 0]),
    ("push rcx", &[0x51]),
    ("push r11", &[0x41, 0x53]),
    ("mov r8, r10", &[0x4D, 0x89, 0xD0]),
    ("mov rcx, rdx", &[0x48, 0x89, 0xD1]),
    ("mov rdx, rsi", &[0x48, 0x89, 0xF2]),
    ("mov rsi, rdi", &[0x48, 0x89, 0xFE]),
    ("mov rdi, rax", &[0x48, 0x89, 0xC7]),
    ("mov rax, cs", &[0x48, 0x8C, 0xC8]),
    ("mov r12, ss", &[0x49, 0x8C, 0xD4]),
    ("and rax, 3", &[0x48, 0x83, 0xE0, 0x03]),
    ("mov rax, [rsp + 8]", &[0x48, 0x8B, 0x44, 0x24, 0x08]),
    ("mov [rbx - 8], r12", &[0x4C, 0x89, 0x63, 0xF8]),
    ("lea rax, [rcx + 16]", &[0x48, 0x8D, 0x41, 0x10]),
    ("add rsp, 16", &[0x48, 0x83, 0xC4, 0x10]),
    ("sub rsp, 8", &[0x48, 0x83, 0xEC, 0x08]),
    ("xor rax, rax", &[0x48, 0x31, 0xC0]),
    ("cmp rax, rcx", &[0x48, 0x39, 0xC8]),
    ("test rax, rax", &[0x48, 0x85, 0xC0]),
    ("shl rax, 4", &[0x48, 0xC1, 0xE0, 0x04]),
    ("mov rax, 0x1234", &[0xB8, 0x34, 0x12, 0, 0]),
    ("pop r11", &[0x41, 0x5B]),
    ("pop rcx", &[0x59]),
    ("call rax", &[0xFF, 0xD0]),
    ("jmp r11", &[0x41, 0xFF, 0xE3]),
    ("syscall", &[0x0F, 0x05]),
    ("cli", &[0xFA]),
    ("sysretq", &[0x48, 0x0F, 0x07]),
    ("iretq", &[0x48, 0xCF]),
    ("retfq", &[0x48, 0xCB]),
    ("ret", &[0xC3]),
    ("ud2", &[0x0F, 0x0B]),
];

#[test]
fn every_form_of_the_naked_assembler_has_the_bytes_of_the_instruction() {
    // The instruction that the assembler does not have is refused (the `mov qword [rax], 5` row has no bytes: it is the refusal below).
    let forms: Vec<&(&str, &[u8])> = FORMS.iter().filter(|f| !f.1.is_empty()).collect();
    let mut text = forms.iter().map(|f| f.0).collect::<Vec<_>>().join("\n");
    text.push_str("\nud2");
    for target in ["freestanding", "uefi-x86_64"] {
        let img = image(&program(&format!("asm(\"{}\")", text.replace('\n', "; "))), target);
        let mut at = 0;
        for f in &forms {
            match find(&img, f.1, at) {
                Some(i) => at = i + f.1.len(),
                None => panic!("{target}: `{}`: the bytes {:02X?} are not in the image after offset {at}", f.0, f.1),
            }
        }
    }
}

#[test]
fn the_body_is_the_whole_code_and_its_address_is_its_first_instruction() {
    for target in ["freestanding", "uefi-x86_64"] {
        let img = image(&program("x86.swapgs()\nasm(\"mov rax, rcx; sysretq\")"), target);
        // The function is the instructions of its text and nothing before or after (the next byte is the padding `int3`): no `push rbp`, no `sub rsp`,
        // no stack check, no `ret`.
        let at = find(&img, &[0x0F, 0x01, 0xF8, 0x48, 0x89, 0xC8, 0x48, 0x0F, 0x07], 0).unwrap_or_else(|| panic!("{target}: the text is not there"));
        assert_eq!(&img[at + 9..at + 12], &[0xCC, 0xCC, 0xCC], "{target}: bytes after the last instruction");
        assert_eq!(at % 16, 0, "{target}: the function does not start on its label");
        // `x86.fn_addr` leads there: a `lea rax, [rip + disp32]` whose target is the first byte.
        let mut hit = false;
        let mut from = 0;
        while let Some(i) = find(&img, &[0x48, 0x8D, 0x05], from) {
            if i + 7 <= img.len() {
                let d = i32::from_le_bytes([img[i + 3], img[i + 4], img[i + 5], img[i + 6]]) as i64;
                if i as i64 + 7 + d == at as i64 {
                    hit = true;
                }
            }
            from = i + 1;
        }
        assert!(hit, "{target}: no `lea` of the entry of the function");
    }
}

/// Without the optimizer the code is the same: the text of an `asm` is a value of its own there, which is no instruction.
#[test]
fn a_naked_function_is_the_same_code_without_the_optimizer() {
    let bodies = [("asm(\"mov rax, rdi; ret\")", &[0x48, 0x89, 0xF8, 0xC3][..]), ("x86.swapgs()\nasm(\"mov rax, rcx\")\nx86.cli()\nasm(\"sysretq\")", &[0x0F, 0x01, 0xF8, 0x48, 0x89, 0xC8, 0xFA, 0x48, 0x0F, 0x07])];
    for target in ["freestanding", "uefi-x86_64"] {
        for (body, code) in bodies {
            let img = common::build_target_with("t.sq", &program(body), target, &["--no-opt"]).unwrap().unwrap_or_else(|e| panic!("{target}: {e:?}"));
            let at = (0..img.len()).step_by(16).find(|&i| img[i..].starts_with(code)).unwrap_or_else(|| panic!("{target}: `{body}` is not there"));
            assert_eq!(&img[at + code.len()..at + code.len() + 3], &[0xCC, 0xCC, 0xCC], "{target}: bytes after the last instruction");
        }
        let called = program("asm(\"mov rax, 1; call helper; ud2\")");
        assert!(common::build_target_with("t.sq", &called, target, &["--no-opt"]).unwrap().is_ok(), "{target}: a call");
    }
}

#[test]
fn call_and_jmp_name_a_function_of_the_program_and_it_is_kept_in_the_image() {
    for (op, byte) in [("call", 0xE8u8), ("jmp", 0xE9u8)] {
        let src = program(&format!("asm(\"mov rax, 1; {op} helper; ud2\")")).replace("fn main()", "fn other() {\n}\n\nfn main()");
        let img = image(&src, "uefi-x86_64");
        // The target of the relative jump after `mov eax, 1` is a function that starts with the code of `helper` (`lea rax, [rdi + rsi]` or an `add`).
        let at = find(&img, &[0xB8, 0x01, 0, 0, 0, byte], 0).expect("the call");
        let d = i32::from_le_bytes([img[at + 6], img[at + 7], img[at + 8], img[at + 9]]) as i64;
        let target = at as i64 + 10 + d;
        assert!(target > 0 && (target as usize) < img.len(), "{op}: target {target}");
        // Both arguments are in registers: `rdi` and `rsi` are added (`add rdi, rsi`), the convention the text follows.
        let body = &img[target as usize..target as usize + 32];
        assert!(find(body, &[0x48, 0x01, 0xF7], 0).is_some(), "{op}: {body:02X?}");
    }
}

fn check(src: &str) -> (bool, String) {
    common::check(src)
}

/// 9.662 (F-005 of the third review): the text of a naked function is the compiler's input like any source, so a number that is too long or a sum that is too large is a diagnostic and never a trap of the compiler
/// (twelve terms of 18 digits in `[rax + ...]` overflowed the `Int` of the parser: status 101 and the frames of the compiler), and a number that is valid at the edge of its range is read as the machine reads it.
#[test]
fn a_displacement_or_a_number_that_does_not_fit_is_a_plain_error() {
    let long = vec!["999999999999999999"; 40].join(" + ");
    let refused = [
        (format!("mov rax, [rax + {long}]; ret"), "does not fit in 32 bits"),
        ("mov rax, [rax + 0x7FFFFFFFFFFFFFFF + 0x7FFFFFFFFFFFFFFF]; ret".to_string(), "does not fit in 32 bits"),
        ("mov rax, [rax - 0x8000000000000000 - 0x8000000000000000]; ret".to_string(), "does not fit in 32 bits"),
        ("mov rax, [rax + 2147483648]; ret".to_string(), "does not fit in 32 bits"),
        ("mov rax, [rax - 2147483649]; ret".to_string(), "does not fit in 32 bits"),
        ("call @99999999999999999999; ret".to_string(), "is not a function number"),
        ("mov rax, 0x10000000000000000; ret".to_string(), "is not a 64-bit register"),
        ("mov rax, 9999999999999999999; ret".to_string(), "is not a 64-bit register"),
        ("mov gs:[0x80000000], rax; ret".to_string(), "must be 0 to 2147483647"),
        ("shl rax, 64; ret".to_string(), "operands `shl` does not take"),
        ("mov [rax], 2147483648; ret".to_string(), "operands `mov` does not take"),
    ];
    for (t, why) in &refused {
        let (ok, err) = check(&program(&format!("asm(\"{t}\")")));
        assert!(!ok && err.contains("E0534") && err.contains(why), "{t}: {err}");
        assert!(!err.contains("integer overflow") && !err.contains("in siq."), "{t}: the compiler trapped: {err}");
    }
    for t in ["mov rax, [rax + 2147483647]; ret", "mov rax, [rax - 2147483648]; ret", "mov rax, 0xFFFFFFFFFFFFFFFF; ret", "mov rax, -0x8000000000000000; ret", "mov rax, [rax + 2147483647 + 2147483647 - 2147483647]; ret", "call entry; ret"] {
        let (ok, err) = check(&program(&format!("asm(\"{t}\")")));
        assert!(ok, "{t}: {err}");
    }
}

#[test]
fn a_well_formed_naked_function_checks() {
    let (ok, err) = check(&program("asm(\"swapgs; sysretq\")"));
    assert!(ok, "{err}");
    // `std.x86` calls with no operand, and a trailing `ud2`.
    let (ok, err) = check(&program("x86.swapgs()\nx86.cli()\nx86.ud2()"));
    assert!(ok, "{err}");
}

#[test]
fn the_shape_of_a_naked_function_is_held() {
    let shape = |decl: &str| check(&format!("use std.x86\n\n@naked\n{decl}\n\nfn main() {{\n}}\n"));
    let body = "{\nunsafe {\nasm(\"ret\")\n}\n}";
    for (decl, why) in [
        (format!("fn e(x: U64) !ring0 !unsafe !noalloc !nopanic {body}"), "takes parameters"),
        (format!("fn e() -> U64 !ring0 !unsafe !noalloc !nopanic {body}"), "result type"),
        (format!("fn e[T]() !ring0 !unsafe !noalloc !nopanic {body}"), "generic"),
        (format!("fn e() !unsafe {body}"), "does not declare !ring0 !noalloc !nopanic"),
        (format!("fn e() !ring0 !unsafe !noalloc {body}"), "does not declare !nopanic"),
        ("fn e() !ring0 !unsafe !noalloc !nopanic {\nlet a = 5\nunsafe {\nasm(\"ret\")\n}\n}".to_string(), "statement that is not"),
        ("fn e() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"ret\")\nx86.out8(0xF4, 1)\n}\n}".to_string(), "not `asm"),
        ("fn e() !ring0 !unsafe !noalloc !nopanic {\n}".to_string(), "is empty"),
        ("fn e() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nlet n = 1\nasm(\"mov rax, {n}; ret\")\n}\n}".to_string(), "statement that is not"),
        ("fn e() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"mov rax, {1}; ret\")\n}\n}".to_string(), "operand"),
    ] {
        let (ok, err) = shape(&decl);
        assert!(!ok && err.contains("E0533") && err.contains(why), "{decl}: {err}");
    }
    // The fix for the missing effects is the text that adds them.
    let (ok, err) = shape(&format!("fn e() !unsafe {body}"));
    assert!(!ok && err.contains("insert ` !ring0 !noalloc !nopanic`"), "{err}");
    // `@naked` on something else, or with `@interrupt`.
    let (ok, err) = check("@naked\nstruct S {\na: Int\n}\n\nfn main() {\n}\n");
    assert!(!ok && err.contains("E0533") && err.contains("top of a file"), "{err}");
    let (ok, err) = check("use std.x86\n\nstruct S {\na: Int\n}\n\nimpl S {\n@naked\nfn e(self) !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"ret\")\n}\n}\n}\n\nfn main() {\n}\n");
    assert!(!ok && err.contains("E0533") && err.contains("a method"), "{err}");
    let (ok, err) = shape("@interrupt(3)\nfn e() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"iretq\")\n}\n}");
    assert!(!ok && err.contains("E0533") && err.contains("@interrupt"), "{err}");
}

#[test]
fn the_text_is_read_by_the_naked_assembler_and_must_leave() {
    let text = |t: &str| check(&program(&format!("asm(\"{t}\")")));
    for (t, why) in [
        ("swapgs", "does not leave it"),
        ("mov rax, 1", "does not leave it"),
        ("frob rax; ret", "`frob` is not an instruction"),
        ("mov rbx, [rax + rcx]; ret", "one register"),
        ("mov [rax], [rcx]; ret", "operands `mov` does not take"),
        ("mov gs:[rax], rcx; ret", "per-processor slot"),
        ("mov cs, rax; ret", "operands `mov` does not take"),
        ("push 5; ret", "operands `push` does not take"),
        ("push rax, rcx; ret", "operands `push` does not take"),
        ("add rax, rcx, rdx; ret", "takes 2 operands"),
        ("mov rax, eax; ret", "not a 64-bit register"),
        ("call nothere; ret", "no function of that name"),
        ("call entry; ret", ""),
    ] {
        let (ok, err) = text(t);
        if why.is_empty() {
            assert!(ok, "{t}: {err}");
        } else {
            assert!(!ok && err.contains("E0534") && err.contains(why), "{t}: {err}");
        }
    }
    // A function that `call` names takes up to six words and gives one.
    let callee = |sig: &str| check(&format!("use std.x86\n\n{sig} {{\ntodo()\n}}\n\n@naked\nfn e() !ring0 !unsafe !noalloc !nopanic {{\nunsafe {{\nasm(\"call f; ret\")\n}}\n}}\n\nfn main() {{\n}}\n"));
    for (sig, why) in [
        ("fn f(a: U64, b: Ptr[U8]) -> Bool", ""),
        ("fn f() -> ()", ""),
        ("fn f(a: Str)", "not a word"),
        ("fn f(a: U64, b: U64, c: U64, d: U64, e: U64, g: U64, h: U64)", "more than six"),
        ("fn f[T](a: T)", "generic"),
        ("fn f() -> Str", "result is not a word"),
    ] {
        let (ok, err) = callee(sig);
        if why.is_empty() {
            assert!(ok, "{sig}: {err}");
        } else {
            assert!(!ok && err.contains("E0534") && err.contains(why), "{sig}: {err}");
        }
    }
}

#[test]
fn a_naked_function_is_not_called_and_not_a_handler() {
    let (ok, err) = check(&program("asm(\"ret\")").replace("let a = x86.fn_addr(entry)", "entry()"));
    assert!(!ok && err.contains("E0535") && err.contains("x86.fn_addr(entry)"), "{err}");
    let (ok, err) = check(&program("asm(\"ret\")").replace("let a = x86.fn_addr(entry)", "let a = x86.handler_addr(entry)"));
    assert!(!ok && err.contains("E0530"), "{err}");
    // Nor is its name a value that could be called later: `let f = entry`, a name handed on, a function value.
    let (ok, err) = check(&program("asm(\"ret\")").replace("let a = x86.fn_addr(entry)", "let f = entry"));
    assert!(!ok && err.contains("E0535") && err.contains("only as the argument of `x86.fn_addr`"), "{err}");
    let (ok, err) = check(&program("asm(\"ret\")").replace("let a = x86.fn_addr(entry)", "let g = [entry]"));
    assert!(!ok && err.contains("E0535"), "{err}");
    // `fn_addr` takes it: the function has no parameters and no generics.
    let (ok, err) = check(&program("asm(\"ret\")"));
    assert!(ok, "{err}");
}

/// The same through a module of a package: `m.entry()` and `let f = m.entry` are refused, `x86.fn_addr(m.entry)` is the way, and the image has the function.
#[test]
fn a_naked_function_of_another_module_is_taken_by_address_only() {
    let module = "use std.x86\n\n@naked\npub fn entry() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"ret\")\n}\n}\n";
    let main = |body: &str| format!("use pkg.m\nuse std.x86\n\nfn main() !ring0 !unsafe {{\nunsafe {{\n{body}\nio.print(\"{{a}}\")\n}}\n}}\n");
    let run = |body: &str, args: &[&str]| {
        let dir = common::program("t.sq", "");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"ring0\"]\n").unwrap();
        std::fs::write(dir.join("src/m.sq"), module).unwrap();
        std::fs::write(dir.join("src/main.sq"), main(body)).unwrap();
        let o = common::siq_in(&dir, args);
        let image = std::fs::read(dir.join("k.efi")).ok();
        let _ = std::fs::remove_dir_all(&dir);
        (o.status, o.stderr, image)
    };
    let (status, err, _) = run("let a = x86.fn_addr(m.entry)\nm.entry()", &["check", "src/main.sq"]);
    assert!(status != 0 && err.contains("E0535") && err.contains("is not called"), "{err}");
    let (status, err, _) = run("let a = x86.fn_addr(m.entry)\nlet f = m.entry", &["check", "src/main.sq"]);
    assert!(status != 0 && err.contains("E0535") && err.contains("only as the argument"), "{err}");
    let (status, err, image) = run("let a = x86.fn_addr(m.entry)", &["build", "src/main.sq", "--target", "uefi-x86_64", "-o", "k.efi"]);
    assert_eq!(status, 0, "{err}");
    assert!(image.is_some_and(|i| find(&i, &[0xCC, 0xC3, 0xCC], 0).is_some()), "the function `ret` is not in the image");
}

#[test]
fn only_the_images_that_run_in_ring_0_have_naked_functions() {
    let src = program("asm(\"ret\")");
    for target in ["linux", "windows", "macos", "linux-arm64", "linux-riscv64", "freestanding-riscv64", "wasm"] {
        match common::build_target("t.sq", &src, target, false) {
            Some(Err(errs)) => {
                let all = errs.join("\n");
                assert!(all.contains("E0218"), "{target}: {all}");
            }
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
    for target in ["freestanding", "uefi-x86_64"] {
        assert!(common::build_target("t.sq", &src, target, false).is_some_and(|r| r.is_ok()), "{target}");
    }
    // The interpreter never enters it: the program runs (the function is dead there, as `x86.fn_addr` stops it, so the call is the stop).
    let (_, trap) = common::interp_full(&src, &[]).expect("the program checks");
    assert!(trap.expect("a trap").contains("bare metal"));
}

/// Two naked functions that name each other and the neighbours in the image keep their own code: a `jmp` to another naked function, and the
/// function in between is not touched by the padding.
#[test]
fn naked_functions_jump_to_each_other_and_the_code_around_them_is_intact() {
    let src = "use std.x86\n\n@naked\nfn first() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"mov rax, 0x1111; jmp second\")\n}\n}\n\n@naked\nfn second() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"mov rax, 0x2222; ud2\")\n}\n}\n\nfn work(a: U64) -> U64 !noalloc !nopanic {\na.wrap_mul(3)\n}\n\nfn main() !ring0 !unsafe {\nunsafe {\nlet a = x86.fn_addr(first)\nio.print(\"{work(a) > 0}\")\n}\n}\n";
    let img = image(src, "uefi-x86_64");
    let one = find(&img, &[0xB8, 0x11, 0x11, 0, 0, 0xE9], 0).expect("first");
    let two = find(&img, &[0xB8, 0x22, 0x22, 0, 0, 0x0F, 0x0B], 0).expect("second");
    let d = i32::from_le_bytes([img[one + 6], img[one + 7], img[one + 8], img[one + 9]]) as i64;
    assert_eq!(one as i64 + 10 + d, two as i64, "the jmp leads to the first byte of `second`");
    // `main` is an ordinary function: it has its prologue (`push rbx` or `push rbp`) and the stack check against the limit.
    assert!(find(&img, &[0x48, 0x3B, 0x25], 0).is_some(), "the ordinary functions keep their stack check");
}
