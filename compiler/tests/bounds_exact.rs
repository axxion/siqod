//! 7.9b: `!noalloc` counted exactly, on the code the optimizer leaves (`selfhost/src/noalloc.sq`). Each program has a `kernel` (`/*NA*/` stands
//! for `!noalloc` where the program says it) and a `bench` block that calls it: the check must accept it or refuse it with `E0511`, and
//! `siq bench` (native, allocs/op) must agree: an accepted kernel costs nothing beyond what the block makes itself, a refused one costs at
//! least one allocation a call (measured on the program with the bound left out). A refusal that does not allocate, or an acceptance that
//! does, is a hole in the proof.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

/// (name, program, allocations the bench block makes itself, whether `!noalloc` is accepted)
fn table() -> Vec<(&'static str, String, f64, bool)> {
    let setup = "    var a: Buf[Float] = Buf.new(8)\n    var b: Buf[Float] = Buf.new(8)\n";
    let blk = |body: &str| format!("bench \"k\" {{\n{setup}{body}\n}}\n");
    let mut t: Vec<(&'static str, String, f64, bool)> = Vec::new();
    let mut add = |name: &'static str, kernel: &str, body: &str, own: f64, ok: bool| t.push((name, format!("{kernel}{}", blk(body)), 2.0 + own, ok));
    add(
        "no result, one mut",
        "pub fn kernel(mut a: Buf[Float]) /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n    }\n}\n",
        "    kernel(mut a)\n    bench.black_box(a.len())",
        0.0,
        true,
    );
    add(
        "integer result and one mut: a pair in registers",
        "pub fn kernel(mut a: Buf[Float]) -> Int /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n    }\n    2\n}\n",
        "    bench.black_box(kernel(mut a))",
        0.0,
        true,
    );
    add(
        "float result and one mut: a tuple",
        "pub fn kernel(mut a: Buf[Float]) -> Float /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n    }\n    2.0\n}\n",
        "    bench.black_box(kernel(mut a))",
        0.0,
        false,
    );
    add(
        "two mut and no result: the pair of the two in registers (7.9b2)",
        "pub fn kernel(mut a: Buf[Float], mut b: Buf[Float]) /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n        b[i] = 2.0\n    }\n}\n",
        "    kernel(mut a, mut b)\n    bench.black_box(a.len())",
        0.0,
        true,
    );
    add(
        "two mut and no result, called twice (not inlined) and from a helper",
        "pub fn kernel(mut a: Buf[Float], mut b: Buf[Float]) /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = a[i] + 1.0\n        b[i] = b[i] + 2.0\n    }\n}\npub fn twice(mut a: Buf[Float], mut b: Buf[Float]) /*NA*/ {\n    kernel(mut a, mut b)\n    kernel(mut b, mut a)\n}\n",
        "    twice(mut a, mut b)\n    bench.black_box(a.len())",
        0.0,
        true,
    );
    add(
        "two mut Int parameters and no result",
        "pub fn kernel(mut x: Int, mut y: Int) /*NA*/ {\n    x = x.wrap_add(y)\n    y = y.wrap_mul(3)\n}\n",
        "    var x = bench.black_box(1)\n    var y = 2\n    kernel(mut x, mut y)\n    kernel(mut y, mut x)\n    bench.black_box(x + y)",
        0.0,
        true,
    );
    add(
        "two mut struct parameters and no result",
        "struct S { x: Int, y: Int }\npub fn kernel(mut p: S, mut q: S) /*NA*/ {\n    p.x = p.x.wrap_add(q.y)\n    q.y = q.y.wrap_add(1)\n}\n",
        "    var p = S { x: 1, y: 2 }\n    var q = S { x: 3, y: 4 }\n    kernel(mut p, mut q)\n    bench.black_box(p.x + q.y)",
        0.0,
        true,
    );

    add(
        "an integer result and two mut: a tuple of three (7.9b3)",
        "pub fn kernel(mut a: Buf[Float], mut b: Buf[Float]) -> Int /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n        b[i] = 2.0\n    }\n    3\n}\n",
        "    bench.black_box(kernel(mut a, mut b))",
        0.0,
        false,
    );
    add(
        "a pair that every call takes apart",
        "pub fn kernel(mut a: Buf[Float]) -> Int /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n    }\n    2\n}\nfn keep(x: Int) -> Int {\n    x\n}\n",
        "    bench.black_box(keep(kernel(mut a)))",
        0.0,
        true,
    );
    add(
        "an Opt of a number read in a loop",
        "pub fn kernel(a: Buf[Float]) -> Float /*NA*/ {\n    var t = 0.0\n    for i in 0..a.len() {\n        match a.get(i) {\n            some(v) => { t = t + v }\n            none => {}\n        }\n    }\n    t\n}\n",
        "    bench.black_box(kernel(a))",
        0.0,
        true,
    );
    add(
        "an Opt given back",
        "pub fn kernel(mut a: Buf[Float]) -> Opt[Float] /*NA*/ {\n    for i in 0..a.len() {\n        a[i] = 1.0\n    }\n    a.get(0)\n}\n",
        "    bench.black_box(kernel(mut a).is_some())",
        0.0,
        false,
    );
    add(
        "a struct given back across a call that is not inlined",
        "struct P { x: Float, y: Float }\nfn make(a: Buf[Float]) -> P {\n    var s = 0.0\n    for i in 0..a.len() {\n        s = s + a[i]\n    }\n    P { x: s, y: s }\n}\npub fn kernel(a: Buf[Float]) -> Float /*NA*/ {\n    let p = make(a)\n    p.x + p.y\n}\n",
        "    bench.black_box(kernel(a))",
        0.0,
        true,
    );
    add(
        "a struct made by a small callee that is inlined",
        "struct P { x: Float, y: Float }\nfn make(a: Float) -> P {\n    P { x: a, y: a + 1.0 }\n}\npub fn kernel(a: Buf[Float]) -> Float /*NA*/ {\n    var t = 0.0\n    for i in 0..a.len() {\n        let p = make(a[i])\n        t = t + p.x + p.y\n    }\n    t\n}\n",
        "    bench.black_box(kernel(a))",
        0.0,
        true,
    );
    add(
        "one mut struct that holds the buffers",
        "struct Io { out: Buf[Float], state: Buf[Float], n: Int }\npub fn kernel(io: mut Io) /*NA*/ {\n    for i in 0..io.out.len() {\n        io.out[i] = 1.0\n    }\n    io.n = io.n.wrap_add(1)\n}\n",
        "    var io = Io { out: a, state: b, n: 0 }\n    kernel(mut io)\n    bench.black_box(io.n)",
        1.0,
        true,
    );
    add(
        "a closure that captures, given to a function that is not inlined (7.9d2: a closure called where it is made is free)",
        "fn apply(f: |Int| -> Int /*NA*/, n: Int, x: Int) -> Int /*NA*/ {
    if n == 0 {
        f(x)
    } else {
        apply(f, n - 1, f(x))
    }
}
pub fn kernel(x: Int) -> Int /*NA*/ {
    apply(|v| v.wrap_mul(x), 2, x)
}
",
        "    bench.black_box(kernel(bench.black_box(3)))",
        0.0,
        false,
    );
    add(
        "a closure given in",
        "pub fn kernel(f: |Int| -> Int /*NA*/, x: Int) -> Int /*NA*/ {\n    f(f(x))\n}\n",
        "    bench.black_box(kernel(|v| v.wrap_mul(2), bench.black_box(3)))",
        0.0,
        true,
    );
    add(
        "a tuple kept in a loop",
        "pub fn kernel(a: Buf[Float]) -> Float /*NA*/ {\n    var t = (0.0, 1.0)\n    for i in 0..a.len() {\n        t = (t.0 + a[i], t.1 * 2.0)\n    }\n    t.0 + t.1\n}\n",
        "    bench.black_box(kernel(a))",
        0.0,
        true,
    );
    add(
        "an Array made inside",
        "pub fn kernel(x: Int) -> Int /*NA*/ {\n    var arr: Array[Int, 4] = [0, 0, 0, 0]\n    for i in 0..4 {\n        arr[i] = x.wrap_add(i)\n    }\n    arr[3]\n}\n",
        "    bench.black_box(kernel(bench.black_box(3)))",
        0.0,
        false,
    );
    add(
        "an Opt from `checked_div`",
        "pub fn kernel(a: Buf[Float], y: Int) -> Int /*NA*/ {\n    var t = 0\n    for i in 0..a.len() {\n        t = t.wrap_add(i.checked_div(y).unwrap_or(0))\n    }\n    t\n}\n",
        "    bench.black_box(kernel(a, bench.black_box(3)))",
        0.0,
        true,
    );
    add(
        "a struct kept in a loop",
        "struct S { x: Int, y: Int }\npub fn kernel(a: Buf[Float]) -> Int /*NA*/ {\n    var s = S { x: 0, y: 1 }\n    for i in 0..a.len() {\n        s = S { x: s.x.wrap_add(i), y: s.y }\n    }\n    s.x.wrap_add(s.y)\n}\n",
        "    bench.black_box(kernel(a))",
        0.0,
        true,
    );
    add(
        "a field updated in a struct the caller still holds",
        "struct P { x: Float, y: Float }\npub fn kernel(p: P, a: Buf[Float]) -> Float /*NA*/ {\n    var q = p\n    var t = 0.0\n    for i in 0..a.len() {\n        q.x = q.x + a[i]\n        t = t + q.x\n    }\n    t + p.x\n}\n",
        "    let p = P { x: 1.0, y: 1.0 }\n    bench.black_box(kernel(p, a))",
        1.0,
        false,
    );
    add(
        "a `mut` struct handed to a helper that is not inlined, then updated",
        "struct Io { n: Int, m: Int }\nfn helper(io: mut Io, a: Buf[Float]) -> Int {\n    var t = 0\n    for i in 0..a.len() {\n        t = t.wrap_add(i)\n        io.m = io.m.wrap_add(1)\n    }\n    t\n}\npub fn kernel(io: mut Io, a: Buf[Float]) /*NA*/ {\n    let r = helper(mut io, a)\n    io.n = io.n.wrap_add(r)\n}\n",
        "    var io = Io { n: 0, m: 0 }\n    kernel(mut io, a)\n    bench.black_box(io.n)",
        1.0,
        true,
    );
    add(
        "nothing at all: what the block makes itself is the two buffers",
        "pub fn kernel(x: Int) -> Int /*NA*/ {\n    x\n}\n",
        "    bench.black_box(kernel(bench.black_box(3)) + a.len() + b.len())",
        0.0,
        true,
    );
    add(
        "a `Buf` written through a second name, so that it is copied",
        "pub fn kernel(a: Buf[Float]) -> Float /*NA*/ {\n    var q = a\n    for i in 0..q.len() {\n        q[i] = 1.0\n    }\n    a[0]\n}\n",
        "    bench.black_box(kernel(a))",
        0.0,
        false,
    );
    add(
        "an Array taken by `mut` and written in a loop",
        "pub fn kernel(b: mut Array[Float, 8]) /*NA*/ {\n    for i in 0..8 {\n        b[i] = 1.0\n    }\n}\n",
        "    var arr: Array[Float, 8] = Array.fill(0.0)\n    kernel(mut arr)\n    bench.black_box(arr[0])",
        1.0,
        true,
    );
    add(
        "a method that updates `self` taken by `mut`",
        "struct Osc { phase: Float, step: Float }\nimpl Osc {\n    fn next(mut self) -> Float {\n        self.phase = self.phase + self.step\n        if self.phase >= 1.0 {\n            self.phase = self.phase - 1.0\n        }\n        self.phase\n    }\n}\npub fn kernel(o: mut Osc, a: Buf[Float]) /*NA*/ {\n    var t = 0.0\n    for _i in 0..a.len() {\n        t = t + o.next()\n    }\n    o.step = t\n}\n",
        "    var o = Osc { phase: 0.0, step: 0.1 }\n    kernel(mut o, a)\n    bench.black_box(o.phase)",
        1.0,
        true,
    );
    add(
        "a function value given in, passed to a library function that calls it (7.9d)",
        "pub fn kernel(o: Opt[Int], f: |Int| -> Int /*NA*/) -> Int /*NA*/ {\n    o.map_or(0, f)\n}\n",
        "    bench.black_box(kernel(some(bench.black_box(3)), |v| v.wrap_mul(2)))",
        1.0,
        true,
    );
    add(
        "sin, cos and tan of a small and of a huge argument (7.9c: no list of the digits of 2/pi, no tuple of three)",
        "pub fn kernel(x: Float) -> Float /*NA*/ {\n    math.sin(x) + math.cos(x) + math.tan(x) + x.sin() + x.tan() + x.to[F32]().cos().to[Float]()\n}\n",
        "    let x = bench.black_box(2.5)\n    bench.black_box(kernel(x) + kernel(x * 1.0e12) + kernel(-x * 3.0e20))",
        0.0,
        true,
    );
    add(
        "three values given back in a tuple by a function too large to inline (what the reduction of a huge argument was)",
        "fn three(x: Float) -> (Int, Float, Float) {\n    var a = x\n    var b = x\n    for _i in 0..4 {\n        a = a * 1.5 + b\n        b = b * 0.5 - a\n    }\n    (3, a, b)\n}\npub fn kernel(x: Float) -> Float /*NA*/ {\n    let (n, a, b) = three(x)\n    let (m, c, d) = three(a)\n    n.to[Float]() + m.to[Float]() + a + b + c + d\n}\n",
        "    bench.black_box(kernel(bench.black_box(2.5)))",
        0.0,
        true,
    );
    add(
        "a struct handed down a recursion",
        "struct S { x: Int, y: Int }\nfn go(n: Int, s: S) -> S {\n    if n == 0 {\n        s\n    } else {\n        go(n - 1, S { x: s.x + 1, y: s.y })\n    }\n}\npub fn kernel(n: Int) -> Int /*NA*/ {\n    go(n, S { x: 0, y: 1 }).x\n}\n",
        "    bench.black_box(kernel(bench.black_box(3)))",
        0.0,
        false,
    );
    t
}

fn allocs_per_op(name: &str, src: &str) -> Result<f64, String> {
    let dir = common::program("exact.sq", src);
    let o = common::siq_in(&dir, &["bench", "exact.sq", "--json", "--millis", "60"]);
    let _ = std::fs::remove_dir_all(&dir);
    if o.status != 0 {
        return Err(format!("{name}: {}{}", o.stdout, o.stderr));
    }
    let doc = common::json::parse(o.stdout.trim()).ok_or_else(|| format!("{name}: not JSON: {}", o.stdout))?;
    match doc.get("benches").and_then(|b| b.as_array()).and_then(|b| b.first()).and_then(|b| b.get("allocs_per_op")) {
        Some(common::json::Value::Num(x)) => Ok(*x),
        other => Err(format!("{name}: {other:?}")),
    }
}

/// The figures the two tables below rest on are of the block alone. A body that takes longer than a batch is measured one iteration a
/// batch, so anything the harness allocates between its batches (a reading of the processor's counters, the lists of its results) would
/// be a figure of the block here: a stalled machine brought the batch of a quick body down to a few iterations in the same way, and the
/// rows of the tables then changed from run to run.
#[test]
fn what_the_harness_allocates_is_not_counted() {
    let busy = "    for i in 0..3000000 {\n        x = bench.black_box(x.wrap_add(i))\n    }\n    bench.black_box(x)\n";
    for (name, setup, own) in [("nothing", "", 0.0), ("one buffer", "    let a: Buf[Float] = Buf.new(8)\n    bench.black_box(a.len())\n", 1.0)] {
        let src = format!("bench \"k\" {{\n{setup}    var x = bench.black_box(1)\n{busy}}}\n");
        let got = allocs_per_op(name, &src).unwrap();
        assert!((got - own).abs() < 0.01, "{name}: {got} allocs/op where the block makes {own}");
    }
}

#[test]
fn what_the_check_accepts_costs_nothing_and_what_it_refuses_allocates() {
    let cases = table();
    let results = common::parallel(&cases, |(name, src, base, ok)| {
        let said = src.replace("/*NA*/", "!noalloc");
        let plain = src.replace("/*NA*/", "");
        // Warnings (an unused buffer) do not count.
        let codes: Vec<String> = common::codes(&said).into_iter().filter(|c| c.starts_with('E')).collect();
        if *ok {
            if !codes.is_empty() {
                return Err(format!("{name}: an accepted program is refused: {codes:?}"));
            }
            let got = allocs_per_op(name, &said)?;
            if (got - base).abs() > 0.2 {
                return Err(format!("{name}: accepted, but it costs {got} allocs/op where the block makes {base}"));
            }
        } else {
            if !codes.iter().any(|c| c == "E0511") {
                return Err(format!("{name}: E0511 expected, got {codes:?}"));
            }
            let got = allocs_per_op(name, &plain)?;
            if got < base + 0.9 {
                return Err(format!("{name}: refused, but it costs {got} allocs/op where the block makes {base}: the refusal is not exact"));
            }
        }
        Ok(())
    });
    let bad: Vec<String> = results.into_iter().filter_map(|r| r.err()).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 7.9a: the same measurement for a block, `noalloc { .. }` in a function that is not bounded (`/*NA*/ {` stands for it). What the function
/// builds outside the block is its own (`own`), and only the code inside the block, and what it calls, is counted.
fn block_table() -> Vec<(&'static str, String, f64, bool)> {
    let setup = "    var a: Buf[Float] = Buf.new(8)\n    var b: Buf[Float] = Buf.new(8)\n";
    let blk = |body: &str| format!("bench \"k\" {{\n{setup}{body}\n}}\n");
    let mut t: Vec<(&'static str, String, f64, bool)> = Vec::new();
    let mut add = |name: &'static str, kernel: &str, body: &str, own: f64, ok: bool| t.push((name, format!("{kernel}{}", blk(body)), 2.0 + own, ok));
    let call = "    bench.black_box(kernel(a))";
    add(
        "an Opt of a number read in a loop, a list built outside",
        "pub fn kernel(a: Buf[Float]) -> Float {\n    let note = [1, 2, 3]\n    var t = 0.0\n    /*NA*/ {\n        for i in 0..a.len() {\n            match a.get(i) {\n                some(v) => { t = t + v }\n                none => {}\n            }\n        }\n    }\n    t + note[a.len() % 3].to[Float]()\n}\n",
        call,
        1.0,
        true,
    );
    add(
        "a tuple in locals",
        "pub fn kernel(a: Buf[Float]) -> Float {\n    var t = (0.0, 1.0)\n    /*NA*/ {\n        for i in 0..a.len() {\n            t = (t.0 + a[i], t.1 * 2.0)\n        }\n    }\n    t.0 + t.1\n}\n",
        call,
        0.0,
        true,
    );
    add(
        "a struct made by a small callee that is inlined",
        "struct P { x: Float, y: Float }\nfn make(a: Float) -> P {\n    P { x: a, y: a + 1.0 }\n}\npub fn kernel(a: Buf[Float]) -> Float {\n    var t = 0.0\n    /*NA*/ {\n        for i in 0..a.len() {\n            let p = make(a[i])\n            t = t + p.x + p.y\n        }\n    }\n    t\n}\n",
        call,
        0.0,
        true,
    );
    add(
        "a struct made outside the block by a call that is not inlined",
        "struct P { x: Float, y: Float }\nfn make(a: Buf[Float]) -> P {\n    var s = 0.0\n    for i in 0..a.len() {\n        s = s + a[i]\n    }\n    P { x: s, y: s }\n}\npub fn kernel(a: Buf[Float]) -> Float {\n    let p = make(a)\n    var t = p.x\n    /*NA*/ {\n        for i in 0..a.len() {\n            t = t + a[i]\n        }\n    }\n    t\n}\n",
        call,
        0.0,
        true,
    );
    add(
        "a struct given back across a call that is not inlined, in the block",
        "struct P { x: Float, y: Float }\nfn make(a: Buf[Float]) -> P {\n    var s = 0.0\n    for i in 0..a.len() {\n        s = s + a[i]\n    }\n    P { x: s, y: s }\n}\npub fn kernel(a: Buf[Float]) -> Float {\n    var t = 0.0\n    /*NA*/ {\n        let p = make(a)\n        t = p.x + p.y\n    }\n    t\n}\n",
        call,
        0.0,
        true,
    );
    add(
        "the same struct, made by a private function the block calls",
        "struct P { x: Float, y: Float }\nfn make(a: Buf[Float]) -> P {\n    var s = 0.0\n    for i in 0..a.len() {\n        s = s + a[i]\n    }\n    P { x: s, y: s }\n}\nfn twice(a: Buf[Float]) -> Float {\n    let p = make(a)\n    p.x + p.y\n}\npub fn kernel(a: Buf[Float]) -> Float {\n    var t = 0.0\n    /*NA*/ {\n        for _i in 0..a.len() {\n            t = t + twice(a)\n        }\n    }\n    t\n}\n",
        call,
        0.0,
        true,
    );
    add(
        "an Opt kept across the iterations of a loop in the block",
        "pub fn kernel(a: Buf[Float]) -> Float {\n    var best: Opt[Float] = none\n    /*NA*/ {\n        for i in 0..a.len() {\n            best = a.get(i)\n        }\n    }\n    best.unwrap_or(0.0)\n}\n",
        call,
        0.0,
        false,
    );
    add(
        "a field updated in a struct the caller still holds, in the block",
        "struct P { x: Float, y: Float }\npub fn kernel(p: P, a: Buf[Float]) -> Float {\n    var q = p\n    var t = 0.0\n    /*NA*/ {\n        for i in 0..a.len() {\n            q.x = q.x + a[i]\n            t = t + q.x\n        }\n    }\n    t + p.x\n}\n",
        "    let p = P { x: 1.0, y: 1.0 }\n    bench.black_box(kernel(p, a))",
        1.0,
        false,
    );
    add(
        "a closure that captures, given to a function that is not inlined, in the block (7.9d2: a closure called where it is made is free)",
        "fn apply(f: |Float| -> Float, n: Int) -> Float {
    if n == 0 {
        f(1.0)
    } else {
        apply(f, n - 1)
    }
}
pub fn kernel(a: Buf[Float]) -> Float {
    var t = 0.0
    let k = a.len()
    /*NA*/ {
        let f = |x: Float| x + k.to[Float]()
        t = t + apply(f, 2)
    }
    t
}
",
        call,
        0.0,
        false,
    );
    add(
        "the block is in a loop, and what is built between the blocks is free",
        "pub fn kernel(a: Buf[Float]) -> Float {\n    var t = 0.0\n    for i in 0..4 {\n        let note = \"round {i}\"\n        /*NA*/ {\n            for j in 0..a.len() {\n                t = t + a[j]\n            }\n        }\n        t = t + note.byte_len().to[Float]()\n    }\n    t\n}\n",
        call,
        8.0,
        true,
    );
    t
}

#[test]
fn a_block_is_counted_like_a_function_and_only_the_block() {
    let cases = block_table();
    let results = common::parallel(&cases, |(name, src, base, ok)| {
        let said = src.replace("/*NA*/ {", "noalloc {");
        let plain = src.replace("/*NA*/ {", "{");
        let codes: Vec<String> = common::codes(&said).into_iter().filter(|c| c.starts_with('E')).collect();
        if *ok {
            if !codes.is_empty() {
                return Err(format!("{name}: an accepted program is refused: {codes:?}"));
            }
            let got = allocs_per_op(name, &said)?;
            if (got - base).abs() > 0.2 {
                return Err(format!("{name}: accepted, but it costs {got} allocs/op where the program makes {base}"));
            }
        } else {
            if !codes.iter().any(|c| c == "E0511") {
                return Err(format!("{name}: E0511 expected, got {codes:?}"));
            }
            let got = allocs_per_op(name, &plain)?;
            if got < base + 0.9 {
                return Err(format!("{name}: refused, but it costs {got} allocs/op where the program makes {base}: the refusal is not exact"));
            }
        }
        Ok(())
    });
    let bad: Vec<String> = results.into_iter().filter_map(|r| r.err()).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
