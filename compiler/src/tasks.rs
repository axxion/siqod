//! Native tasks (`std.task`): coroutines with their own stacks and the
//! interpreter's scheduling (`sched.rs`): one task runs until it waits or
//! finishes, then the next ready task runs, first come first served.
//!
//! State lives in a zero-initialized area after the runtime data: counters,
//! the ready queue, a control block per task and a record per channel.
//! Queues are growable rings that release their buffer when they empty, so
//! a program that drains its channels leaves nothing allocated.
//!
//! Coroutines are fibers on Windows (`CreateFiber`, `SwitchToFiber`, which
//! keep the thread's stack bounds right) and `mmap`ed stacks on Linux, where
//! a switch saves the callee-saved registers and the stack pointer.

use crate::codegen::{Runtime, Strings, Target};
use crate::x64::{Alu, Asm, Cond, Label, Mem, Reg, Size, Unary};

pub const MAX_TASKS: i64 = 1024;
pub const MAX_CHANS: i64 = 1024;
const STACK: i64 = 1 << 20;

// Offsets in the task area (relative to its start).
const NTASKS: u32 = 0;
const NCHANS: u32 = 8;
const NSCOPES: u32 = 16;
const CURRENT: u32 = 24;
const READY: u32 = 32;
const TCBS: u32 = 64;
const TCB: i32 = 96;
const CHANS: u32 = TCBS + MAX_TASKS as u32 * TCB as u32;
const CHAN: i32 = 40;
/// Size of the task area.
pub const AREA: u32 = CHANS + MAX_CHANS as u32 * CHAN as u32;

// Task control block fields.
const CTX: i32 = 0;
const DONE: i32 = 8;
const RESULT: i32 = 16;
const JOINED: i32 = 24;
const WAIT_KIND: i32 = 32;
const WAIT_ARG: i32 = 40;
const SCOPE: i32 = 48;
const CLOSURE: i32 = 56;
const CLOSURE_DROP: i32 = 64;
const RESULT_DROP: i32 = 72;
const FLOAT: i32 = 80;

// Queue record: buffer, head, length, capacity; channels add `closed`.
const Q_BUF: i32 = 0;
const Q_HEAD: i32 = 8;
const Q_LEN: i32 = 16;
const Q_CAP: i32 = 24;
const CLOSED: i32 = 32;

const WAIT_JOIN: i32 = 1;
const WAIT_RECV: i32 = 2;
const WAIT_SCOPE: i32 = 3;
const WAIT_ACTIVITY: i32 = 4;

/// Entry points used by generated code (System V convention).
#[derive(Clone, Copy)]
pub struct Tasks {
    /// () -> scope id
    pub open_scope: Label,
    /// (rdi: scope) -> ()
    pub close_scope: Label,
    /// (rdi: scope, rsi: closure, rdx: closure drop, rcx: result drop or 0, r8: 1 if the result is a float) -> id
    pub spawn: Label,
    /// (rdi: task) -> result word
    pub join: Label,
    /// () -> channel id
    pub channel: Label,
    /// (rdi: channel, rsi: value word, rdx: 1 if the value is a heap object) -> ()
    pub send: Label,
    /// (rdi: channel) -> 1 when a value is ready, 0 when closed and empty
    pub recv_wait: Label,
    /// (rdi: channel) -> value word
    pub take: Label,
    /// (rdi: channel) -> ()
    pub close: Label,
    /// () -> ()
    pub yield_now: Label,
    /// (rdi: channel) -> 1 with a value, 2 open and empty, 0 closed and empty
    pub ready: Label,
    /// () -> () once some channel sees a send or a close
    pub wait_activity: Label,
    init: Label,
    q_push: Label,
    q_pop: Label,
    wake: Label,
    block: Label,
    switch: Label,
    entry: Label,
}

impl Tasks {
    pub fn new(a: &mut Asm) -> Tasks {
        let mut l = || a.new_label();
        Tasks {
            open_scope: l(),
            close_scope: l(),
            spawn: l(),
            join: l(),
            channel: l(),
            send: l(),
            recv_wait: l(),
            take: l(),
            close: l(),
            yield_now: l(),
            ready: l(),
            wait_activity: l(),
            init: l(),
            q_push: l(),
            q_pop: l(),
            wake: l(),
            block: l(),
            switch: l(),
            entry: l(),
        }
    }
}

fn start(a: &mut Asm, l: Label) {
    a.align(16, 0xCC);
    a.bind(l);
}

/// A location in the task area, which follows the runtime data.
fn area(off: u32) -> Mem {
    Mem::data(crate::runtime::data::SIZE + off)
}

/// `dst` = address of the control block of task `id` (a register). Clobbers rax.
fn tcb(a: &mut Asm, dst: Reg, id: Reg) {
    a.imul_rri(Size::B64, Reg::RAX, id, TCB);
    a.lea(dst, area(TCBS));
    a.alu_rr(Alu::Add, Size::B64, dst, Reg::RAX);
}

/// `dst` = address of the record of channel `id`. Clobbers rax.
fn chan(a: &mut Asm, dst: Reg, id: Reg) {
    a.imul_rri(Size::B64, Reg::RAX, id, CHAN);
    a.lea(dst, area(CHANS));
    a.alu_rr(Alu::Add, Size::B64, dst, Reg::RAX);
}

const SAVED: [Reg; 6] = [Reg::RBX, Reg::RBP, Reg::R12, Reg::R13, Reg::R14, Reg::R15];

fn win(a: &mut Asm, name: &str) {
    let i = crate::runtime::WINDOWS_IMPORTS.iter().position(|n| *n == name).unwrap_or_else(|| panic!("`{name}` is not imported"));
    a.call_m(Mem::Sym(i as u32));
}

pub fn emit(a: &mut Asm, target: Target, rt: Runtime, t: Tasks, strings: &mut Strings) {
    let deadlock = strings.get(a, "deadlock: every task is waiting");
    let too_many = strings.get(a, "too many tasks or channels");
    let closed = strings.get(a, "send on a closed channel");
    let fail = |a: &mut Asm, msg: Label| {
        a.lea(Reg::RDI, Mem::Label(msg));
        a.call(rt.trap);
    };

    // init: task 0 is the program; on Windows its thread becomes a fiber.
    start(a, t.init);
    {
        let done = a.new_label();
        a.load(Size::B64, Reg::RAX, area(NTASKS));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, done);
        a.store_imm(Size::B64, area(NTASKS), 1);
        if target == Target::Windows {
            a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
            a.mov_ri(Reg::RCX, 0);
            win(a, "ConvertThreadToFiber");
            a.store(Size::B64, area(TCBS + CTX as u32), Reg::RAX);
            a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
        }
        a.bind(done);
        a.ret();
    }

    // q_push(rdi: queue, rsi: word): grows to max(8, 2 x capacity) when full.
    start(a, t.q_push);
    {
        let (store, copy, copied, no_old) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.push(Reg::R13);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_LEN));
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_CAP));
        a.jcc(Cond::B, store);
        a.load(Size::B64, Reg::R13, Mem::base(Reg::RBX, Q_CAP));
        a.alu_rr(Alu::Add, Size::B64, Reg::R13, Reg::R13);
        a.mov_ri(Reg::RAX, 8);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R13, Reg::RAX);
        a.cmov(Cond::B, Size::B64, Reg::R13, Reg::RAX);
        a.lea(Reg::RDI, Mem::indexed(Reg::R13, Reg::R13, 8, 0));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDI, Reg::R13);
        a.call(rt.alloc);
        // Copy the elements in order to the start of the new buffer.
        a.mov_ri(Reg::RCX, 0);
        a.bind(copy);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RCX, Mem::base(Reg::RBX, Q_LEN));
        a.jcc(Cond::Ae, copied);
        a.push(Reg::RAX);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_HEAD));
        a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RCX);
        a.mov_ri(Reg::RDX, 0);
        a.load(Size::B64, Reg::R8, Mem::base(Reg::RBX, Q_CAP));
        a.unary(Unary::Div, Size::B64, Reg::R8);
        a.pop(Reg::RAX);
        a.load(Size::B64, Reg::R8, Mem::base(Reg::RBX, Q_BUF));
        a.load(Size::B64, Reg::R9, Mem::indexed(Reg::R8, Reg::RDX, 8, 0));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RCX, 8, 0), Reg::R9);
        a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
        a.jmp(copy);
        a.bind(copied);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, Q_BUF));
        a.store(Size::B64, Mem::base(Reg::RBX, Q_BUF), Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::RBX, Q_HEAD), 0);
        a.store(Size::B64, Mem::base(Reg::RBX, Q_CAP), Reg::R13);
        a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
        a.jcc(Cond::E, no_old);
        a.call(rt.free);
        a.bind(no_old);
        a.bind(store);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_HEAD));
        a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_LEN));
        a.mov_ri(Reg::RDX, 0);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, Q_CAP));
        a.unary(Unary::Div, Size::B64, Reg::RCX);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, Q_BUF));
        a.store(Size::B64, Mem::indexed(Reg::RCX, Reg::RDX, 8, 0), Reg::R12);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_LEN));
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1);
        a.store(Size::B64, Mem::base(Reg::RBX, Q_LEN), Reg::RAX);
        a.pop(Reg::R13);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    // q_pop(rdi: queue) -> word; the queue is not empty. An emptied queue frees its buffer.
    start(a, t.q_pop);
    {
        let keep = a.new_label();
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, Q_BUF));
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_HEAD));
        a.load(Size::B64, Reg::R12, Mem::indexed(Reg::RCX, Reg::RAX, 8, 0));
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1);
        a.mov_ri(Reg::RDX, 0);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, Q_CAP));
        a.unary(Unary::Div, Size::B64, Reg::RCX);
        a.store(Size::B64, Mem::base(Reg::RBX, Q_HEAD), Reg::RDX);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_LEN));
        a.alu_ri(Alu::Sub, Size::B64, Reg::RAX, 1);
        a.store(Size::B64, Mem::base(Reg::RBX, Q_LEN), Reg::RAX);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, keep);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, Q_BUF));
        a.store_imm(Size::B64, Mem::base(Reg::RBX, Q_BUF), 0);
        a.store_imm(Size::B64, Mem::base(Reg::RBX, Q_HEAD), 0);
        a.store_imm(Size::B64, Mem::base(Reg::RBX, Q_CAP), 0);
        a.call(rt.free);
        a.bind(keep);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    // wake(rdi: kind, rsi: arg): tasks waiting for it become ready, in id order.
    start(a, t.wake);
    {
        let (top, next, done) = (a.new_label(), a.new_label(), a.new_label());
        for r in [Reg::RBX, Reg::R12, Reg::R13] {
            a.push(r);
        }
        a.mov_rr(Size::B64, Reg::R12, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R13, Reg::RSI);
        a.mov_ri(Reg::RBX, 0);
        a.bind(top);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RBX, area(NTASKS));
        a.jcc(Cond::Ae, done);
        tcb(a, Reg::RCX, Reg::RBX);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R12, Mem::base(Reg::RCX, WAIT_KIND));
        a.jcc(Cond::Ne, next);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R13, Mem::base(Reg::RCX, WAIT_ARG));
        a.jcc(Cond::Ne, next);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, WAIT_KIND), 0);
        a.lea(Reg::RDI, area(READY));
        a.mov_rr(Size::B64, Reg::RSI, Reg::RBX);
        a.call(t.q_push);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.jmp(top);
        a.bind(done);
        for r in [Reg::R13, Reg::R12, Reg::RBX] {
            a.pop(r);
        }
        a.ret();
    }

    // block: run the next ready task; with none, every task waits.
    start(a, t.block);
    {
        let some = a.new_label();
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.load(Size::B64, Reg::RAX, area(READY + Q_LEN as u32));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, some);
        fail(a, deadlock);
        a.bind(some);
        a.lea(Reg::RDI, area(READY));
        a.call(t.q_pop);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
        a.call(t.switch);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }

    // switch(rdi: task): make it current and run it; returns when this task runs again.
    start(a, t.switch);
    if target == Target::Windows {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
        a.store(Size::B64, area(CURRENT), Reg::RDI);
        tcb(a, Reg::RCX, Reg::RDI);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RCX, CTX));
        win(a, "SwitchToFiber");
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
        a.ret();
    } else {
        for r in SAVED {
            a.push(r);
        }
        a.mov_rr(Size::B64, Reg::R8, Reg::RDI);
        a.load(Size::B64, Reg::RDI, area(CURRENT));
        tcb(a, Reg::RCX, Reg::RDI);
        a.store(Size::B64, Mem::base(Reg::RCX, CTX), Reg::RSP);
        a.store(Size::B64, area(CURRENT), Reg::R8);
        tcb(a, Reg::RCX, Reg::R8);
        a.load(Size::B64, Reg::RSP, Mem::base(Reg::RCX, CTX));
        for r in SAVED.iter().rev() {
            a.pop(*r);
        }
        a.ret();
    }

    // entry: the first code of every task; it never returns.
    start(a, t.entry);
    {
        let (no_drop, integer) = (a.new_label(), a.new_label());
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.load(Size::B64, Reg::R12, area(CURRENT));
        tcb(a, Reg::RBX, Reg::R12);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, CLOSURE));
        a.load(Size::B64, Reg::R11, Mem::base(Reg::RDI, 8));
        a.call_r(Reg::R11);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, FLOAT));
        a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
        a.jcc(Cond::E, integer);
        a.movq_rx(Reg::RAX, crate::x64::Xmm(0));
        a.bind(integer);
        a.store(Size::B64, Mem::base(Reg::RBX, RESULT), Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::RBX, DONE), 1);
        a.load(Size::B64, Reg::R11, Mem::base(Reg::RBX, CLOSURE_DROP));
        a.test_rr(Size::B64, Reg::R11, Reg::R11);
        a.jcc(Cond::E, no_drop);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, CLOSURE));
        a.call_r(Reg::R11);
        a.bind(no_drop);
        a.mov_ri(Reg::RDI, WAIT_JOIN as i64);
        a.mov_rr(Size::B64, Reg::RSI, Reg::R12);
        a.call(t.wake);
        a.mov_ri(Reg::RDI, WAIT_SCOPE as i64);
        a.load(Size::B64, Reg::RSI, Mem::base(Reg::RBX, SCOPE));
        a.call(t.wake);
        a.call(t.block);
        a.int3();
    }

    start(a, t.open_scope);
    {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.call(t.init);
        a.load(Size::B64, Reg::RAX, area(NSCOPES));
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1);
        a.store(Size::B64, area(NSCOPES), Reg::RAX);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }

    // close_scope(rdi: scope): wait for its tasks, then drop results nobody joined.
    start(a, t.close_scope);
    {
        let (scan, next, wait, finished, drops, dnext, out) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        for r in [Reg::RBX, Reg::R12, Reg::R13] {
            a.push(r);
        }
        a.mov_rr(Size::B64, Reg::R12, Reg::RDI);
        a.bind(scan);
        a.mov_ri(Reg::RBX, 1);
        let top = a.new_label();
        a.bind(top);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RBX, area(NTASKS));
        a.jcc(Cond::Ae, finished);
        tcb(a, Reg::R13, Reg::RBX);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R12, Mem::base(Reg::R13, SCOPE));
        a.jcc(Cond::Ne, next);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::R13, DONE));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, wait);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.jmp(top);
        a.bind(wait);
        a.load(Size::B64, Reg::RDI, area(CURRENT));
        tcb(a, Reg::RCX, Reg::RDI);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, WAIT_KIND), WAIT_SCOPE);
        a.store(Size::B64, Mem::base(Reg::RCX, WAIT_ARG), Reg::R12);
        a.call(t.block);
        a.jmp(scan);
        a.bind(finished);
        a.mov_ri(Reg::RBX, 1);
        a.bind(drops);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RBX, area(NTASKS));
        a.jcc(Cond::Ae, out);
        tcb(a, Reg::R13, Reg::RBX);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R12, Mem::base(Reg::R13, SCOPE));
        a.jcc(Cond::Ne, dnext);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::R13, JOINED));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, dnext);
        a.store_imm(Size::B64, Mem::base(Reg::R13, JOINED), 1);
        a.load(Size::B64, Reg::R11, Mem::base(Reg::R13, RESULT_DROP));
        a.test_rr(Size::B64, Reg::R11, Reg::R11);
        a.jcc(Cond::E, dnext);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::R13, RESULT));
        a.call_r(Reg::R11);
        a.bind(dnext);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.jmp(drops);
        a.bind(out);
        for r in [Reg::R13, Reg::R12, Reg::RBX] {
            a.pop(r);
        }
        a.ret();
    }

    // spawn: a control block, a coroutine, and a place at the back of the ready queue.
    start(a, t.spawn);
    {
        let ok = a.new_label();
        for r in [Reg::RBX, Reg::R12, Reg::R13, Reg::R14, Reg::R15] {
            a.push(r);
        }
        a.mov_rr(Size::B64, Reg::R12, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R13, Reg::RSI);
        a.mov_rr(Size::B64, Reg::R14, Reg::RDX);
        a.mov_rr(Size::B64, Reg::R15, Reg::RCX);
        // Spill the float flag in a 16-byte slot, keeping calls aligned.
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 16);
        a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::R8);
        a.call(t.init);
        a.load(Size::B64, Reg::R8, Mem::base(Reg::RSP, 0));
        a.load(Size::B64, Reg::RDI, area(NTASKS));
        a.mov_ri(Reg::RAX, MAX_TASKS);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RDI, Reg::RAX);
        a.jcc(Cond::B, ok);
        fail(a, too_many);
        a.bind(ok);
        a.lea(Reg::RAX, Mem::base(Reg::RDI, 1));
        a.store(Size::B64, area(NTASKS), Reg::RAX);
        a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RDI);
        tcb(a, Reg::RBX, Reg::RDI);
        a.store(Size::B64, Mem::base(Reg::RBX, SCOPE), Reg::R12);
        a.store(Size::B64, Mem::base(Reg::RBX, CLOSURE), Reg::R13);
        a.store(Size::B64, Mem::base(Reg::RBX, CLOSURE_DROP), Reg::R14);
        a.store(Size::B64, Mem::base(Reg::RBX, RESULT_DROP), Reg::R15);
        a.store(Size::B64, Mem::base(Reg::RBX, FLOAT), Reg::R8);
        // The task holds its own reference to the closure.
        crate::runtime::emit_dup(a, Reg::R13);
        if target == Target::Windows {
            a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 32);
            a.mov_ri(Reg::RCX, STACK);
            a.lea(Reg::RDX, Mem::Label(t.entry));
            a.mov_ri(Reg::R8, 0);
            win(a, "CreateFiber");
            a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 32);
            a.store(Size::B64, Mem::base(Reg::RBX, CTX), Reg::RAX);
        } else {
            // mmap(0, STACK, READ|WRITE, PRIVATE|ANONYMOUS, -1, 0)
            a.mov_ri(Reg::RDI, 0);
            a.mov_ri(Reg::RSI, STACK);
            a.mov_ri(Reg::RDX, 3);
            a.mov_ri(Reg::R10, 0x22);
            a.mov_ri(Reg::R8, -1);
            a.mov_ri(Reg::R9, 0);
            a.mov_ri(Reg::RAX, 9);
            a.syscall();
            // The first switch pops six zeroed registers and returns into `entry`.
            a.mov_ri(Reg::RCX, STACK);
            a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RCX);
            a.lea(Reg::RCX, Mem::Label(t.entry));
            a.store(Size::B64, Mem::base(Reg::RAX, -16), Reg::RCX);
            a.alu_ri(Alu::Sub, Size::B64, Reg::RAX, 64);
            a.store(Size::B64, Mem::base(Reg::RBX, CTX), Reg::RAX);
        }
        a.load(Size::B64, Reg::RSI, Mem::base(Reg::RSP, 8));
        a.lea(Reg::RDI, area(READY));
        a.call(t.q_push);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 8));
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 16);
        for r in [Reg::R15, Reg::R14, Reg::R13, Reg::R12, Reg::RBX] {
            a.pop(r);
        }
        a.ret();
    }

    // join(rdi: task) -> result: waits until it is done.
    start(a, t.join);
    {
        let (top, ready) = (a.new_label(), a.new_label());
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_rr(Size::B64, Reg::R12, Reg::RDI);
        a.bind(top);
        tcb(a, Reg::RBX, Reg::R12);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, DONE));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, ready);
        a.load(Size::B64, Reg::RDI, area(CURRENT));
        tcb(a, Reg::RCX, Reg::RDI);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, WAIT_KIND), WAIT_JOIN);
        a.store(Size::B64, Mem::base(Reg::RCX, WAIT_ARG), Reg::R12);
        a.call(t.block);
        a.jmp(top);
        a.bind(ready);
        a.store_imm(Size::B64, Mem::base(Reg::RBX, JOINED), 1);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, RESULT));
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    start(a, t.channel);
    {
        let ok = a.new_label();
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.call(t.init);
        a.load(Size::B64, Reg::RAX, area(NCHANS));
        a.mov_ri(Reg::RCX, MAX_CHANS);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RCX);
        a.jcc(Cond::B, ok);
        fail(a, too_many);
        a.bind(ok);
        a.lea(Reg::RCX, Mem::base(Reg::RAX, 1));
        a.store(Size::B64, area(NCHANS), Reg::RCX);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }

    // send(rdi: channel, rsi: word, rdx: heap): the channel holds a new reference.
    start(a, t.send);
    {
        let (open, scalar) = (a.new_label(), a.new_label());
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.push(Reg::R13);
        a.mov_rr(Size::B64, Reg::R12, Reg::RDI);
        chan(a, Reg::RBX, Reg::RDI);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, CLOSED));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, open);
        fail(a, closed);
        a.bind(open);
        a.test_rr(Size::B64, Reg::RDX, Reg::RDX);
        a.jcc(Cond::E, scalar);
        crate::runtime::emit_dup(a, Reg::RSI);
        a.bind(scalar);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.call(t.q_push);
        a.mov_ri(Reg::RDI, WAIT_RECV as i64);
        a.mov_rr(Size::B64, Reg::RSI, Reg::R12);
        a.call(t.wake);
        a.mov_ri(Reg::RDI, WAIT_ACTIVITY as i64);
        a.mov_ri(Reg::RSI, 0);
        a.call(t.wake);
        a.pop(Reg::R13);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    // recv_wait(rdi: channel) -> 1 with a value ready, 0 once closed and empty.
    start(a, t.recv_wait);
    {
        let (top, has, empty) = (a.new_label(), a.new_label(), a.new_label());
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_rr(Size::B64, Reg::R12, Reg::RDI);
        a.bind(top);
        chan(a, Reg::RBX, Reg::R12);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, Q_LEN));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, has);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, CLOSED));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, empty);
        a.load(Size::B64, Reg::RDI, area(CURRENT));
        tcb(a, Reg::RCX, Reg::RDI);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, WAIT_KIND), WAIT_RECV);
        a.store(Size::B64, Mem::base(Reg::RCX, WAIT_ARG), Reg::R12);
        a.call(t.block);
        a.jmp(top);
        a.bind(has);
        a.mov_ri(Reg::RAX, 1);
        let out = a.new_label();
        a.jmp(out);
        a.bind(empty);
        a.mov_ri(Reg::RAX, 0);
        a.bind(out);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    start(a, t.take);
    {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        chan(a, Reg::RCX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RCX);
        a.call(t.q_pop);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }

    start(a, t.close);
    {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RDI);
        chan(a, Reg::RCX, Reg::RDI);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, CLOSED), 1);
        a.mov_ri(Reg::RDI, WAIT_RECV as i64);
        a.call(t.wake);
        a.mov_ri(Reg::RDI, WAIT_ACTIVITY as i64);
        a.mov_ri(Reg::RSI, 0);
        a.call(t.wake);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }

    start(a, t.ready);
    {
        let (empty, closed_empty) = (a.new_label(), a.new_label());
        chan(a, Reg::RCX, Reg::RDI);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, Q_LEN));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, empty);
        a.mov_ri(Reg::RAX, 1);
        a.ret();
        a.bind(empty);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, CLOSED));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, closed_empty);
        a.mov_ri(Reg::RAX, 2);
        a.ret();
        a.bind(closed_empty);
        a.mov_ri(Reg::RAX, 0);
        a.ret();
    }

    start(a, t.wait_activity);
    {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.load(Size::B64, Reg::RDI, area(CURRENT));
        tcb(a, Reg::RCX, Reg::RDI);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, WAIT_KIND), WAIT_ACTIVITY);
        a.store_imm(Size::B64, Mem::base(Reg::RCX, WAIT_ARG), 0);
        a.call(t.block);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }

    // yield_now: to the back of the ready queue, when someone else is ready.
    start(a, t.yield_now);
    {
        let alone = a.new_label();
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.load(Size::B64, Reg::RAX, area(READY + Q_LEN as u32));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, alone);
        a.lea(Reg::RDI, area(READY));
        a.load(Size::B64, Reg::RSI, area(CURRENT));
        a.call(t.q_push);
        a.call(t.block);
        a.bind(alone);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }
}
