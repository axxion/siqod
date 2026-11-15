//! Operating-system interface of `std.net` (see `std/net.sq`): TCP sockets,
//! UDP sockets that send one datagram, the system's resolver and DNS servers. Routines use the
//! System V convention of generated code; results below zero are statuses
//! (-1 not ready yet, -2 refused, -3 reset, -4 in use, -5 not found, -6
//! unreachable or timed out, -7 no resolver, -1000 minus other system codes).
//! A socket address travels as 28 bytes laid out as Linux's `sockaddr_in` or
//! `sockaddr_in6` (family 2 or 10, see `net.sockaddr`): the routines copy them
//! to the stack and make them the system's own (Windows calls IPv6 23, macOS
//! 30 and puts the length first), and the family picks the socket's.
//! `connect` answers a socket whose connection may still be in progress, and
//! `connected` tells how it ended.
//! `poll` waits for many sockets at once, for the scheduler of `std.task`.
//!
//! Connections are made without waiting on every system.
//!
//! The library resolves names itself (the hosts file, then DNS over UDP).
//! Linux uses system calls and has no resolver to call: `resolve` and `dns`
//! answer -7, and the library reads `/etc/resolv.conf`. Windows uses ws2_32,
//! imported only by programs that use the network (the routines that create
//! sockets call `WSAStartup` first), `GetAddrInfoW` for names DNS does not
//! know and `GetNetworkParams` of iphlpapi for the DNS servers. macOS calls
//! libSystem's socket functions, imported the same way, and has no resolver
//! to call either.

use crate::codegen::{Runtime, Strings, Target};
use crate::sys::{Sys, clamp_chunk, enter, free, leave, pair_rr, stack_arg, start, syscall};
use crate::x64::{Alu, Asm, Cond, Label, Mem, Reg, Shift, Size, Unary};

/// Entry points, one per intrinsic, plus shared internals.
#[derive(Clone, Copy)]
pub struct Net {
    /// (rdi: address, a `Bytes`) -> socket, maybe still connecting
    pub connect: Label,
    /// (rdi: socket) -> 0 once connected, or the status of the failed connection
    pub connected: Label,
    /// (rdi: address) -> socket
    pub listen: Label,
    /// (rdi: listener) -> socket
    pub accept: Label,
    /// (rdi: socket, rsi: most bytes) -> (count, Str)
    pub read: Label,
    /// (rdi: socket, rsi: Str, rdx: first byte) -> count
    pub write: Label,
    /// (rdi: socket) -> ()
    pub close: Label,
    /// (rdi: socket) -> (): no more sending
    pub shutdown: Label,
    /// (rdi: socket, rsi: 1 to wait for writing, rdx: milliseconds) -> 1 ready, 0 not yet
    pub wait: Label,
    /// (rdi: socket) -> first 4 bytes of the local address
    pub port: Label,
    /// (rdi: host name) -> (status, List[Int])
    pub resolve: Label,
    /// () -> (status, List[Str]): the system's DNS servers
    pub dns: Label,
    /// (rdi: address, rsi: Bytes) -> a non-blocking datagram socket that has sent them there
    pub udp: Label,
    /// (rdi: List of `socket * 2 + 1 to wait for writing`, rsi: milliseconds or -1) -> List of the
    /// positions of the ready ones (`task.sys_poll`)
    pub poll: Label,
    /// (rdi: positive system error code) -> status
    status: Label,
    /// Windows: `WSAStartup`.
    startup: Label,
    /// (rdi: count) -> Bytes from the system's random number generator
    pub random: Label,
    /// () -> (status, List[Bytes]): the certificates of the system's root store (Windows; elsewhere -7)
    pub roots: Label,
}

impl Net {
    pub fn new(a: &mut Asm) -> Net {
        Net {
            connect: a.new_label(),
            connected: a.new_label(),
            listen: a.new_label(),
            accept: a.new_label(),
            read: a.new_label(),
            write: a.new_label(),
            close: a.new_label(),
            shutdown: a.new_label(),
            wait: a.new_label(),
            port: a.new_label(),
            resolve: a.new_label(),
            dns: a.new_label(),
            udp: a.new_label(),
            poll: a.new_label(),
            status: a.new_label(),
            startup: a.new_label(),
            random: a.new_label(),
            roots: a.new_label(),
        }
    }
}

/// The status routine: `codes` maps system error codes to statuses.
fn emit_status(a: &mut Asm, n: Net, codes: &[(i32, i64)]) {
    start(a, n.status);
    let done = a.new_label();
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
    for &(code, status) in codes {
        let next = a.new_label();
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, code);
        a.jcc(Cond::Ne, next);
        a.mov_ri(Reg::RAX, status);
        a.jmp(done);
        a.bind(next);
    }
    a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1000);
    a.unary(Unary::Neg, Size::B64, Reg::RAX);
    a.bind(done);
    a.ret();
}

/// `rax = pair(rdi = first, the empty text)`.
fn pair_empty(a: &mut Asm, s: Sys, first: Reg, empty: Label) {
    a.lea(Reg::RSI, Mem::Label(empty));
    a.mov_rr(Size::B64, Reg::RDI, first);
    a.call(s.pair);
}

/// Copy the 28 bytes of the address `r` (a `Bytes`) to `at`.
fn sockaddr(a: &mut Asm, at: i32, r: Reg) {
    for k in [0, 8, 16] {
        a.load(Size::B64, Reg::RAX, Mem::base(r, 16 + k));
        a.store(Size::B64, Mem::base(Reg::RSP, at + k), Reg::RAX);
    }
    a.load(Size::B32, Reg::RAX, Mem::base(r, 40));
    a.store(Size::B32, Mem::base(Reg::RSP, at + 24), Reg::RAX);
}

/// `r = 16`, or 28 when the family at `at` is not IPv4 (2). Clobbers r11.
fn addr_len(a: &mut Asm, at: i32, r: Reg) {
    a.load(Size::B16, r, Mem::base(Reg::RSP, at));
    a.alu_ri(Alu::Cmp, Size::B64, r, 2);
    a.mov_ri(r, 16);
    a.mov_ri(Reg::R11, 28);
    a.cmov(Cond::Ne, Size::B64, r, Reg::R11);
}

/// poll: each entry becomes a `pollfd` of `1 << shift` bytes (the socket takes `fd_size`, then
/// the `events` for reading or writing), `call` calls the system's `poll(entries in r14, count in
/// r13, milliseconds in r12)` and leaves its result in rax; the positions of the entries with
/// any returned event (ready, closed or failed) are listed, none when the call failed.
fn emit_poll(a: &mut Asm, rt: Runtime, s: Sys, n: Net, frame: i32, shift: u8, fd_size: Size, events: (i64, i64), call: impl FnOnce(&mut Asm)) {
    start(a, n.poll);
    let (fill, filled, scan, next, done) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
    let at = if fd_size == Size::B64 { 8 } else { 4 };
    enter(a, frame);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
    a.load(Size::B64, Reg::R13, Mem::base(Reg::RBX, 8));
    a.mov_rr(Size::B64, Reg::RDI, Reg::R13);
    a.shift_ri(Shift::Shl, Size::B64, Reg::RDI, shift);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 8);
    a.call(rt.alloc);
    a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
    a.mov_ri(Reg::RCX, 0);
    a.bind(fill);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::R13);
    a.jcc(Cond::Ae, filled);
    a.load(Size::B64, Reg::RAX, Mem::indexed(Reg::RBX, Reg::RCX, 8, 24));
    a.mov_rr(Size::B64, Reg::RDX, Reg::RAX);
    a.shift_ri(Shift::Sar, Size::B64, Reg::RDX, 1);
    a.mov_rr(Size::B64, Reg::R9, Reg::RCX);
    a.shift_ri(Shift::Shl, Size::B64, Reg::R9, shift);
    a.store(fd_size, Mem::indexed(Reg::R14, Reg::R9, 1, 0), Reg::RDX);
    a.mov_ri(Reg::R10, events.0);
    a.mov_ri(Reg::R11, events.1);
    a.alu_ri(Alu::And, Size::B64, Reg::RAX, 1);
    a.cmov(Cond::Ne, Size::B64, Reg::R10, Reg::R11);
    a.store(Size::B32, Mem::indexed(Reg::R14, Reg::R9, 1, at), Reg::R10);
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.jmp(fill);
    a.bind(filled);
    call(a);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
    a.call(s.empty_list);
    a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RBX, 0);
    a.jcc(Cond::Le, done);
    a.mov_ri(Reg::R12, 0);
    a.bind(scan);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::R12, Reg::R13);
    a.jcc(Cond::Ae, done);
    a.mov_rr(Size::B64, Reg::R9, Reg::R12);
    a.shift_ri(Shift::Shl, Size::B64, Reg::R9, shift);
    a.load(Size::B16, Reg::RAX, Mem::indexed(Reg::R14, Reg::R9, 1, at + 2));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, next);
    a.mov_rr(Size::B64, Reg::RDI, Reg::R15);
    a.mov_rr(Size::B64, Reg::RSI, Reg::R12);
    a.call(s.append);
    a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
    a.bind(next);
    a.alu_ri(Alu::Add, Size::B64, Reg::R12, 1);
    a.jmp(scan);
    a.bind(done);
    free(a, rt, Reg::R14);
    a.mov_rr(Size::B64, Reg::RAX, Reg::R15);
    leave(a, frame);
}

/// The stand-in for `poll` in programs without the network, where no task ever waits for a
/// socket: an empty list.
pub fn emit_no_poll(a: &mut Asm, rt: Runtime, n: Net) {
    start(a, n.poll);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.mov_ri(Reg::RDI, 24);
    a.call(rt.alloc);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 0);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 16), 0);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
    a.ret();
}

// ------------------------------------------------------------ Linux

const SYS_POLL: i64 = 7;
const SYS_SOCKET: i64 = 41;
const SYS_CONNECT: i64 = 42;
const SYS_SENDTO: i64 = 44;
const SYS_RECVFROM: i64 = 45;
const SYS_GETRANDOM: i64 = 318;
const SYS_BIND: i64 = 49;
const SYS_LISTEN: i64 = 50;
const SYS_GETSOCKNAME: i64 = 51;
const SYS_SETSOCKOPT: i64 = 54;
const SYS_GETSOCKOPT: i64 = 55;
const SYS_ACCEPT4: i64 = 288;
const SYS_CLOSE: i64 = 3;
const SYS_SHUTDOWN: i64 = 48;
const SOCK_STREAM: i64 = 1;
const SOCK_DGRAM: i64 = 2;
const SOCK_NONBLOCK: i64 = 0x800;
const SOCK_CLOEXEC: i64 = 0x80000;
const MSG_NOSIGNAL: i64 = 0x4000;
const LINUX_CODES: [(i32, i64); 12] = [(11, -1), (4, -1), (115, -1), (111, -2), (104, -3), (32, -3), (103, -3), (107, -3), (98, -4), (110, -6), (101, -6), (113, -6)];
const L_FRAME: i32 = 48;

/// `rax = status(-rax)`.
fn neg_status(a: &mut Asm, n: Net) {
    a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
    a.unary(Unary::Neg, Size::B64, Reg::RDI);
    a.call(n.status);
}

/// `socket(family of the address at 0, kind, 0)`; jumps to `failed` with the negative error in rax.
fn l_socket(a: &mut Asm, kind: i64, failed: Label) {
    a.load(Size::B16, Reg::RDI, Mem::base(Reg::RSP, 0));
    a.mov_ri(Reg::RSI, kind);
    a.mov_ri(Reg::RDX, 0);
    syscall(a, SYS_SOCKET);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::S, failed);
}

fn l_close(a: &mut Asm, r: Reg) {
    a.mov_rr(Size::B64, Reg::RDI, r);
    syscall(a, SYS_CLOSE);
}

pub fn emit_linux(a: &mut Asm, rt: Runtime, s: Sys, n: Net, strings: &mut Strings) {
    let empty = strings.get(a, "");
    emit_status(a, n, &LINUX_CODES);

    // connect: a non-blocking socket; a connection in progress (`EINPROGRESS`, status -1) is
    // answered like a made one.
    start(a, n.connect);
    {
        let (failed, opened_failed, made) = (a.new_label(), a.new_label(), a.new_label());
        enter(a, L_FRAME);
        sockaddr(a, 0, Reg::RDI);
        l_socket(a, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, failed);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RSP);
        addr_len(a, 0, Reg::RDX);
        syscall(a, SYS_CONNECT);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, opened_failed);
        a.bind(made);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, L_FRAME);
        a.bind(opened_failed);
        neg_status(a, n);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
        a.jcc(Cond::E, made);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        l_close(a, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    // connected: the socket's pending error (`SO_ERROR`).
    start(a, n.connected);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, L_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 16), 0);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 20), 4);
        a.mov_ri(Reg::RSI, 1);
        a.mov_ri(Reg::RDX, 4);
        a.lea(Reg::R10, Mem::base(Reg::RSP, 16));
        a.lea(Reg::R8, Mem::base(Reg::RSP, 20));
        syscall(a, SYS_GETSOCKOPT);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, failed);
        a.load(Size::B32, Reg::RDI, Mem::base(Reg::RSP, 16));
        a.mov_ri(Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
        a.jcc(Cond::E, done);
        a.call(n.status);
        a.bind(done);
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    // listen: non-blocking from the start, the address reusable at once.
    start(a, n.listen);
    {
        let (failed, opened_failed) = (a.new_label(), a.new_label());
        enter(a, L_FRAME);
        sockaddr(a, 0, Reg::RDI);
        l_socket(a, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, failed);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 32), 1);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.mov_ri(Reg::RSI, 1);
        a.mov_ri(Reg::RDX, 2);
        a.lea(Reg::R10, Mem::base(Reg::RSP, 32));
        a.mov_ri(Reg::R8, 4);
        syscall(a, SYS_SETSOCKOPT);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RSP);
        addr_len(a, 0, Reg::RDX);
        syscall(a, SYS_BIND);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, opened_failed);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.mov_ri(Reg::RSI, 128);
        syscall(a, SYS_LISTEN);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, opened_failed);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, L_FRAME);
        a.bind(opened_failed);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        l_close(a, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    start(a, n.accept);
    {
        let failed = a.new_label();
        enter(a, L_FRAME);
        a.mov_ri(Reg::RSI, 0);
        a.mov_ri(Reg::RDX, 0);
        a.mov_ri(Reg::R10, SOCK_NONBLOCK | SOCK_CLOEXEC);
        syscall(a, SYS_ACCEPT4);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, failed);
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    start(a, n.read);
    {
        let failed = a.new_label();
        enter(a, L_FRAME);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        a.lea(Reg::RDI, Mem::base(Reg::R12, 16));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::R13, 0), 1);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.lea(Reg::RSI, Mem::base(Reg::R13, 16));
        a.mov_rr(Size::B64, Reg::RDX, Reg::R12);
        a.mov_ri(Reg::R10, 0);
        a.mov_ri(Reg::R8, 0);
        a.mov_ri(Reg::R9, 0);
        syscall(a, SYS_RECVFROM);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, failed);
        a.store(Size::B64, Mem::base(Reg::R13, 8), Reg::RAX);
        pair_rr(a, s, Reg::RAX, Reg::R13);
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        free(a, rt, Reg::R13);
        pair_empty(a, s, Reg::R14, empty);
        leave(a, L_FRAME);
    }

    start(a, n.write);
    {
        let done = a.new_label();
        enter(a, L_FRAME);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSI, 8));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RCX, Reg::RDX);
        a.lea(Reg::RSI, Mem::indexed(Reg::RSI, Reg::RDX, 1, 16));
        a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
        a.mov_ri(Reg::R10, MSG_NOSIGNAL);
        a.mov_ri(Reg::R8, 0);
        a.mov_ri(Reg::R9, 0);
        syscall(a, SYS_SENDTO);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ns, done);
        neg_status(a, n);
        a.bind(done);
        leave(a, L_FRAME);
    }

    start(a, n.close);
    syscall(a, SYS_CLOSE);
    a.ret();

    start(a, n.shutdown);
    a.mov_ri(Reg::RSI, 1);
    syscall(a, SYS_SHUTDOWN);
    a.ret();

    start(a, n.wait);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, L_FRAME);
        a.store(Size::B32, Mem::base(Reg::RSP, 0), Reg::RDI);
        a.mov_ri(Reg::RAX, 1);
        a.mov_ri(Reg::RCX, 4);
        a.test_rr(Size::B64, Reg::RSI, Reg::RSI);
        a.cmov(Cond::Ne, Size::B64, Reg::RAX, Reg::RCX);
        a.store(Size::B32, Mem::base(Reg::RSP, 4), Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RSP);
        a.mov_ri(Reg::RSI, 1);
        syscall(a, SYS_POLL);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, failed);
        a.jcc(Cond::E, done);
        a.mov_ri(Reg::RAX, 1);
        a.bind(done);
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    start(a, n.port);
    {
        let failed = a.new_label();
        enter(a, L_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 32), 28);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RSP);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, 32));
        syscall(a, SYS_GETSOCKNAME);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, failed);
        a.load(Size::B32, Reg::RAX, Mem::base(Reg::RSP, 0));
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    emit_no_resolver(a, s, n);
    emit_no_dns(a, s, n);

    emit_poll(a, rt, s, n, L_FRAME, 3, Size::B32, (1, 4), |a| {
        a.mov_rr(Size::B64, Reg::RDI, Reg::R14);
        a.mov_rr(Size::B64, Reg::RSI, Reg::R13);
        a.mov_rr(Size::B64, Reg::RDX, Reg::R12);
        syscall(a, SYS_POLL);
    });

    // udp: a non-blocking datagram socket that has sent `data` to the address; replies are read
    // like a connection's bytes.
    start(a, n.udp);
    {
        let (failed, opened_failed) = (a.new_label(), a.new_label());
        enter(a, L_FRAME);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        sockaddr(a, 0, Reg::RDI);
        l_socket(a, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, failed);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R14);
        a.lea(Reg::RSI, Mem::base(Reg::R12, 16));
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::R12, 8));
        a.mov_ri(Reg::R10, 0);
        a.mov_rr(Size::B64, Reg::R8, Reg::RSP);
        addr_len(a, 0, Reg::R9);
        syscall(a, SYS_SENDTO);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, opened_failed);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
        leave(a, L_FRAME);
        a.bind(opened_failed);
        neg_status(a, n);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        l_close(a, Reg::R14);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        leave(a, L_FRAME);
        a.bind(failed);
        neg_status(a, n);
        leave(a, L_FRAME);
    }

    // random: `getrandom` until the buffer is full (it may fill less, or be interrupted).
    start(a, n.random);
    {
        let (top, done) = (a.new_label(), a.new_label());
        enter(a, L_FRAME);
        random_buffer(a, rt);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R12, Reg::RBX);
        a.jcc(Cond::Ae, done);
        a.lea(Reg::RDI, Mem::indexed(Reg::R13, Reg::R12, 1, 16));
        a.mov_rr(Size::B64, Reg::RSI, Reg::RBX);
        a.alu_rr(Alu::Sub, Size::B64, Reg::RSI, Reg::R12);
        a.mov_ri(Reg::RDX, 0);
        syscall(a, SYS_GETRANDOM);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, top);
        a.alu_rr(Alu::Add, Size::B64, Reg::R12, Reg::RAX);
        a.jmp(top);
        a.bind(done);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, L_FRAME);
    }
    emit_no_roots(a, s, n);
}

/// The start of `random`: rbx = the count, r13 = a fresh `Bytes` of that length, r12 = 0 (bytes filled).
fn random_buffer(a: &mut Asm, rt: Runtime) {
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.lea(Reg::RDI, Mem::base(Reg::RBX, 16));
    a.call(rt.alloc);
    a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::R13, 0), 1);
    a.store(Size::B64, Mem::base(Reg::R13, 8), Reg::RBX);
    a.mov_ri(Reg::R12, 0);
}

/// roots: no root store to read; the library reads the certificate files.
fn emit_no_roots(a: &mut Asm, s: Sys, n: Net) {
    start(a, n.roots);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.call(s.empty_list);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
    a.mov_ri(Reg::RDI, -7);
    a.call(s.pair);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
    a.ret();
}

/// resolve: no resolver to call; the library reads `/etc/hosts` and asks a DNS server itself.
fn emit_no_resolver(a: &mut Asm, s: Sys, n: Net) {
    start(a, n.resolve);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.call(s.empty_list);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
    a.mov_ri(Reg::RDI, -7);
    a.call(s.pair);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
    a.ret();
}

/// dns: no list to ask for; the library reads `/etc/resolv.conf`.
fn emit_no_dns(a: &mut Asm, s: Sys, n: Net) {
    start(a, n.dns);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.call(s.empty_list);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
    a.mov_ri(Reg::RDI, -7);
    a.call(s.pair);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
    a.ret();
}

// ------------------------------------------------------------ macOS

const MACOS_CODES: [(i32, i64); 12] = [(35, -1), (4, -1), (36, -1), (61, -2), (54, -3), (32, -3), (53, -3), (57, -3), (48, -4), (60, -6), (51, -6), (65, -6)];
/// A variadic argument at 0 (Darwin passes them on the stack), a socket address or `pollfd` at 16, an
/// `int` at 32.
const M_FRAME: i32 = 48;
const SOL_SOCKET: i64 = 0xFFFF;
const SO_REUSEADDR: i64 = 4;
const SO_NOSIGPIPE: i64 = 0x1022;
const SO_ERROR: i64 = 0x1007;
const F_SETFD: i64 = 2;
const F_SETFL: i64 = 4;
const O_NONBLOCK: i32 = 4;
const FD_CLOEXEC: i32 = 1;

/// A call of the libSystem function `name`, imported on first use.
fn lc(a: &mut Asm, imports: &mut Vec<(String, String)>, name: &str) {
    let i = match imports.iter().position(|(_, n)| n == name) {
        Some(i) => i,
        None => {
            imports.push(("c".into(), name.into()));
            imports.len() - 1
        }
    };
    a.call_m(Mem::Sym(crate::codegen::import_base(Target::MacOS) + i as u32));
}

/// `rax = status(errno)`.
fn errno_status(a: &mut Asm, n: Net) {
    a.call_m(crate::runtime::mac("__error"));
    a.load_signed(Size::B32, Reg::RDI, Mem::base(Reg::RAX, 0));
    a.call(n.status);
}

/// `rax = socket(family of the address at 16, kind, 0)`, closed on `exec`; jumps to `failed` when it fails.
fn m_socket(a: &mut Asm, imports: &mut Vec<(String, String)>, kind: i64, failed: Label) {
    a.load(Size::B8, Reg::RDI, Mem::base(Reg::RSP, 17));
    a.mov_ri(Reg::RSI, kind);
    a.mov_ri(Reg::RDX, 0);
    lc(a, imports, "socket");
    w_check(a, failed);
    a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
    m_fcntl(a, imports, Reg::R12, F_SETFD, FD_CLOEXEC);
}

/// `fcntl(r, cmd, value)`, the value passed as a variadic argument.
fn m_fcntl(a: &mut Asm, imports: &mut Vec<(String, String)>, r: Reg, cmd: i64, value: i32) {
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 0), value);
    a.mov_rr(Size::B64, Reg::RDI, r);
    a.mov_ri(Reg::RSI, cmd);
    lc(a, imports, "fcntl");
}

/// `setsockopt(r, SOL_SOCKET, option, &1, 4)`.
fn m_option(a: &mut Asm, imports: &mut Vec<(String, String)>, r: Reg, option: i64) {
    a.store_imm(Size::B32, Mem::base(Reg::RSP, 44), 1);
    a.mov_rr(Size::B64, Reg::RDI, r);
    a.mov_ri(Reg::RSI, SOL_SOCKET);
    a.mov_ri(Reg::RDX, option);
    a.lea(Reg::RCX, Mem::base(Reg::RSP, 44));
    a.mov_ri(Reg::R8, 4);
    lc(a, imports, "setsockopt");
}

/// The address `r` as a BSD `sockaddr_in` or `sockaddr_in6` at 16: its first byte is the length,
/// the second the family (2 or 30).
fn m_sockaddr(a: &mut Asm, r: Reg) {
    sockaddr(a, 16, r);
    a.load(Size::B16, Reg::RAX, Mem::base(Reg::RSP, 16));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 10);
    a.mov_ri(Reg::RAX, 0x0210);
    a.mov_ri(Reg::R11, 0x1E1C);
    a.cmov(Cond::E, Size::B64, Reg::RAX, Reg::R11);
    a.store(Size::B16, Mem::base(Reg::RSP, 16), Reg::RAX);
}

fn m_close(a: &mut Asm, imports: &mut Vec<(String, String)>, r: Reg) {
    a.mov_rr(Size::B64, Reg::RDI, r);
    lc(a, imports, "close");
}

/// macOS: libSystem's socket functions, imported only by programs that use the network. Sockets do not
/// raise `SIGPIPE` (`SO_NOSIGPIPE`, as there is no `MSG_NOSIGNAL`); like Linux there is no resolver to
/// call, the library has its own.
pub fn emit_macos(a: &mut Asm, rt: Runtime, s: Sys, n: Net, strings: &mut Strings, imports: &mut Vec<(String, String)>) {
    let empty = strings.get(a, "");
    emit_status(a, n, &MACOS_CODES);

    // connect: a non-blocking socket, a connection in progress (`EINPROGRESS`, status -1) answered
    // like a made one; listen: non-blocking, the address reusable at once.
    for listen in [false, true] {
        start(a, if listen { n.listen } else { n.connect });
        let (failed, opened_failed, made) = (a.new_label(), a.new_label(), a.new_label());
        enter(a, M_FRAME);
        m_sockaddr(a, Reg::RDI);
        m_socket(a, imports, SOCK_STREAM, failed);
        m_option(a, imports, Reg::R12, if listen { SO_REUSEADDR } else { SO_NOSIGPIPE });
        if !listen {
            m_fcntl(a, imports, Reg::R12, F_SETFL, O_NONBLOCK);
        }
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.lea(Reg::RSI, Mem::base(Reg::RSP, 16));
        a.load(Size::B8, Reg::RDX, Mem::base(Reg::RSP, 16));
        lc(a, imports, if listen { "bind" } else { "connect" });
        w_check(a, opened_failed);
        if listen {
            a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
            a.mov_ri(Reg::RSI, 128);
            lc(a, imports, "listen");
            w_check(a, opened_failed);
            m_fcntl(a, imports, Reg::R12, F_SETFL, O_NONBLOCK);
        }
        a.bind(made);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, M_FRAME);
        a.bind(opened_failed);
        errno_status(a, n);
        if !listen {
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
            a.jcc(Cond::E, made);
        }
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        m_close(a, imports, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        leave(a, M_FRAME);
    }

    start(a, n.accept);
    {
        let failed = a.new_label();
        enter(a, M_FRAME);
        a.mov_ri(Reg::RSI, 0);
        a.mov_ri(Reg::RDX, 0);
        lc(a, imports, "accept");
        w_check(a, failed);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        m_fcntl(a, imports, Reg::R12, F_SETFD, FD_CLOEXEC);
        m_fcntl(a, imports, Reg::R12, F_SETFL, O_NONBLOCK);
        m_option(a, imports, Reg::R12, SO_NOSIGPIPE);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        leave(a, M_FRAME);
    }

    start(a, n.read);
    {
        let failed = a.new_label();
        enter(a, M_FRAME);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        a.lea(Reg::RDI, Mem::base(Reg::R12, 16));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::R13, 0), 1);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.lea(Reg::RSI, Mem::base(Reg::R13, 16));
        a.mov_rr(Size::B64, Reg::RDX, Reg::R12);
        a.mov_ri(Reg::RCX, 0);
        lc(a, imports, "recv");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, failed);
        a.store(Size::B64, Mem::base(Reg::R13, 8), Reg::RAX);
        pair_rr(a, s, Reg::RAX, Reg::R13);
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        free(a, rt, Reg::R13);
        pair_empty(a, s, Reg::R14, empty);
        leave(a, M_FRAME);
    }

    start(a, n.write);
    {
        let done = a.new_label();
        enter(a, M_FRAME);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSI, 8));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RCX, Reg::RDX);
        a.lea(Reg::RSI, Mem::indexed(Reg::RSI, Reg::RDX, 1, 16));
        a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
        a.mov_ri(Reg::RCX, 0);
        lc(a, imports, "send");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ns, done);
        errno_status(a, n);
        a.bind(done);
        leave(a, M_FRAME);
    }

    start(a, n.close);
    enter(a, 0);
    lc(a, imports, "close");
    leave(a, 0);

    start(a, n.shutdown);
    enter(a, 0);
    a.mov_ri(Reg::RSI, 1);
    lc(a, imports, "shutdown");
    leave(a, 0);

    start(a, n.wait);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, M_FRAME);
        a.store(Size::B32, Mem::base(Reg::RSP, 16), Reg::RDI);
        a.mov_ri(Reg::RAX, 1);
        a.mov_ri(Reg::RCX, 4);
        a.test_rr(Size::B64, Reg::RSI, Reg::RSI);
        a.cmov(Cond::Ne, Size::B64, Reg::RAX, Reg::RCX);
        a.store(Size::B32, Mem::base(Reg::RSP, 20), Reg::RAX);
        a.lea(Reg::RDI, Mem::base(Reg::RSP, 16));
        a.mov_ri(Reg::RSI, 1);
        lc(a, imports, "poll");
        w_check(a, failed);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, done);
        a.mov_ri(Reg::RAX, 1);
        a.bind(done);
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        leave(a, M_FRAME);
    }

    start(a, n.port);
    {
        let failed = a.new_label();
        enter(a, M_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 44), 28);
        a.lea(Reg::RSI, Mem::base(Reg::RSP, 16));
        a.lea(Reg::RDX, Mem::base(Reg::RSP, 44));
        lc(a, imports, "getsockname");
        w_check(a, failed);
        a.load(Size::B32, Reg::RAX, Mem::base(Reg::RSP, 16));
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        leave(a, M_FRAME);
    }

    emit_no_resolver(a, s, n);
    emit_no_dns(a, s, n);

    // udp: a non-blocking datagram socket that has sent `data` to the address.
    start(a, n.udp);
    {
        let (failed, opened_failed) = (a.new_label(), a.new_label());
        enter(a, M_FRAME);
        a.mov_rr(Size::B64, Reg::R14, Reg::RSI);
        m_sockaddr(a, Reg::RDI);
        m_socket(a, imports, SOCK_DGRAM, failed);
        m_fcntl(a, imports, Reg::R12, F_SETFL, O_NONBLOCK);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.lea(Reg::RSI, Mem::base(Reg::R14, 16));
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::R14, 8));
        a.mov_ri(Reg::RCX, 0);
        a.lea(Reg::R8, Mem::base(Reg::RSP, 16));
        a.load(Size::B8, Reg::R9, Mem::base(Reg::RSP, 16));
        lc(a, imports, "sendto");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, opened_failed);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, M_FRAME);
        a.bind(opened_failed);
        errno_status(a, n);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        m_close(a, imports, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        leave(a, M_FRAME);
    }

    // connected: the socket's pending error (`SO_ERROR`).
    start(a, n.connected);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, M_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 32), 0);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 36), 4);
        a.mov_ri(Reg::RSI, SOL_SOCKET);
        a.mov_ri(Reg::RDX, SO_ERROR);
        a.lea(Reg::RCX, Mem::base(Reg::RSP, 32));
        a.lea(Reg::R8, Mem::base(Reg::RSP, 36));
        lc(a, imports, "getsockopt");
        w_check(a, failed);
        a.load(Size::B32, Reg::RDI, Mem::base(Reg::RSP, 32));
        a.mov_ri(Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
        a.jcc(Cond::E, done);
        a.call(n.status);
        a.bind(done);
        leave(a, M_FRAME);
        a.bind(failed);
        errno_status(a, n);
        leave(a, M_FRAME);
    }

    emit_poll(a, rt, s, n, M_FRAME, 3, Size::B32, (1, 4), |a| {
        a.mov_rr(Size::B64, Reg::RDI, Reg::R14);
        a.mov_rr(Size::B64, Reg::RSI, Reg::R13);
        a.mov_rr(Size::B64, Reg::RDX, Reg::R12);
        lc(a, imports, "poll");
        a.movsx_rr(Size::B32, Reg::RAX, Reg::RAX);
    });

    // random: `getentropy`, at most 256 bytes a call.
    start(a, n.random);
    {
        let (top, done) = (a.new_label(), a.new_label());
        enter(a, M_FRAME);
        random_buffer(a, rt);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R12, Reg::RBX);
        a.jcc(Cond::Ae, done);
        a.mov_rr(Size::B64, Reg::R14, Reg::RBX);
        a.alu_rr(Alu::Sub, Size::B64, Reg::R14, Reg::R12);
        a.mov_ri(Reg::R11, 256);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R14, Reg::R11);
        a.cmov(Cond::A, Size::B64, Reg::R14, Reg::R11);
        a.lea(Reg::RDI, Mem::indexed(Reg::R13, Reg::R12, 1, 16));
        a.mov_rr(Size::B64, Reg::RSI, Reg::R14);
        lc(a, imports, "getentropy");
        a.test_rr(Size::B32, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, top);
        a.alu_rr(Alu::Add, Size::B64, Reg::R12, Reg::R14);
        a.jmp(top);
        a.bind(done);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, M_FRAME);
    }
    emit_no_roots(a, s, n);
}

// ------------------------------------------------------------ Windows

const WINDOWS_CODES: [(i32, i64); 12] = [(10035, -1), (10061, -2), (10054, -3), (10053, -3), (10057, -3), (10058, -3), (10048, -4), (11001, -5), (11004, -5), (10060, -6), (10051, -6), (10065, -6)];
/// Shadow space and four stack arguments, a socket address at 64 (28 bytes; another use of the frame
/// may put a scratch slot at 80), a scratch slot at 96.
const W_FRAME: i32 = 112;
const FIONBIO: i64 = 0x8004_667E;
const POLLRDNORM: i32 = 0x100;
const POLLWRNORM: i64 = 0x10;
const SO_ERROR_W: i64 = 0x1007;

/// A call of the ws2_32 function `name`, imported on first use.
fn ws(a: &mut Asm, imports: &mut Vec<(String, String)>, name: &str) {
    let i = match imports.iter().position(|(_, n)| n == name) {
        Some(i) => i,
        None => {
            imports.push(("ws2_32".into(), name.into()));
            imports.len() - 1
        }
    };
    a.call_m(Mem::Sym(crate::codegen::import_base(Target::Windows) + i as u32));
}

/// A call of the iphlpapi function `name`, imported on first use.
fn iphlp(a: &mut Asm, imports: &mut Vec<(String, String)>, name: &str) {
    let i = match imports.iter().position(|(_, n)| n == name) {
        Some(i) => i,
        None => {
            imports.push(("iphlpapi".into(), name.into()));
            imports.len() - 1
        }
    };
    a.call_m(Mem::Sym(crate::codegen::import_base(Target::Windows) + i as u32));
}

/// `rax = status(WSAGetLastError())`.
fn last_status(a: &mut Asm, n: Net, imports: &mut Vec<(String, String)>) {
    ws(a, imports, "WSAGetLastError");
    a.mov_rr(Size::B32, Reg::RDI, Reg::RAX);
    a.call(n.status);
}

/// `rax = socket(family of the address at 64, kind, protocol)`; jumps to `failed` when it fails.
fn w_socket(a: &mut Asm, imports: &mut Vec<(String, String)>, kind: i64, protocol: i64, failed: Label) {
    a.load(Size::B16, Reg::RCX, Mem::base(Reg::RSP, 64));
    a.mov_ri(Reg::RDX, kind);
    a.mov_ri(Reg::R8, protocol);
    ws(a, imports, "socket");
    a.mov_ri(Reg::R11, -1);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::R11);
    a.jcc(Cond::E, failed);
}

/// Jump to `failed` when the `int` result of the last call is -1 (`SOCKET_ERROR`); rax holds it extended.
fn w_check(a: &mut Asm, failed: Label) {
    a.movsx_rr(Size::B32, Reg::RAX, Reg::RAX);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
    a.jcc(Cond::E, failed);
}

fn w_close(a: &mut Asm, imports: &mut Vec<(String, String)>, r: Reg) {
    a.mov_rr(Size::B64, Reg::RCX, r);
    ws(a, imports, "closesocket");
}

/// `ioctlsocket(r, FIONBIO, &1)`.
fn w_nonblocking(a: &mut Asm, imports: &mut Vec<(String, String)>, r: Reg) {
    a.store_imm(Size::B32, Mem::base(Reg::RSP, 96), 1);
    a.mov_rr(Size::B64, Reg::RCX, r);
    a.mov_ri(Reg::RDX, FIONBIO);
    a.lea(Reg::R8, Mem::base(Reg::RSP, 96));
    ws(a, imports, "ioctlsocket");
}

/// The address `r` at 64, IPv6 as Windows numbers it (23).
fn w_sockaddr(a: &mut Asm, r: Reg) {
    let v4 = a.new_label();
    sockaddr(a, 64, r);
    a.load(Size::B16, Reg::RAX, Mem::base(Reg::RSP, 64));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 10);
    a.jcc(Cond::Ne, v4);
    a.store_imm(Size::B16, Mem::base(Reg::RSP, 64), 23);
    a.bind(v4);
}

pub fn emit_windows(a: &mut Asm, rt: Runtime, s: Sys, n: Net, strings: &mut Strings, imports: &mut Vec<(String, String)>) {
    let empty = strings.get(a, "");
    emit_status(a, n, &WINDOWS_CODES);

    // startup: WSAStartup(2.2, data); the data (408 bytes) is not kept.
    start(a, n.startup);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 456);
    a.mov_ri(Reg::RCX, 0x202);
    a.lea(Reg::RDX, Mem::base(Reg::RSP, 32));
    ws(a, imports, "WSAStartup");
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 456);
    a.ret();

    // connect: a non-blocking socket, a connection in progress (`WSAEWOULDBLOCK`, status -1)
    // answered like a made one; listen: `bind` and `listen`, then non-blocking.
    for listen in [false, true] {
        start(a, if listen { n.listen } else { n.connect });
        let (failed, opened_failed, made) = (a.new_label(), a.new_label(), a.new_label());
        enter(a, W_FRAME);
        w_sockaddr(a, Reg::RDI);
        a.call(n.startup);
        w_socket(a, imports, 1, 6, failed);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        if !listen {
            w_nonblocking(a, imports, Reg::R12);
        }
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, 64));
        addr_len(a, 64, Reg::R8);
        ws(a, imports, if listen { "bind" } else { "connect" });
        w_check(a, opened_failed);
        if listen {
            a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
            a.mov_ri(Reg::RDX, 128);
            ws(a, imports, "listen");
            w_check(a, opened_failed);
            w_nonblocking(a, imports, Reg::R12);
        }
        a.bind(made);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, W_FRAME);
        a.bind(opened_failed);
        last_status(a, n, imports);
        if !listen {
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
            a.jcc(Cond::E, made);
        }
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        w_close(a, imports, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        leave(a, W_FRAME);
    }

    start(a, n.accept);
    {
        let failed = a.new_label();
        enter(a, W_FRAME);
        a.mov_rr(Size::B64, Reg::RCX, Reg::RDI);
        a.mov_ri(Reg::RDX, 0);
        a.mov_ri(Reg::R8, 0);
        ws(a, imports, "accept");
        a.mov_ri(Reg::R11, -1);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::R11);
        a.jcc(Cond::E, failed);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        w_nonblocking(a, imports, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        leave(a, W_FRAME);
    }

    start(a, n.read);
    {
        let failed = a.new_label();
        enter(a, W_FRAME);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        a.lea(Reg::RDI, Mem::base(Reg::R12, 16));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::R13, 0), 1);
        a.mov_rr(Size::B64, Reg::RCX, Reg::RBX);
        a.lea(Reg::RDX, Mem::base(Reg::R13, 16));
        a.mov_rr(Size::B64, Reg::R8, Reg::R12);
        a.mov_ri(Reg::R9, 0);
        ws(a, imports, "recv");
        w_check(a, failed);
        a.store(Size::B64, Mem::base(Reg::R13, 8), Reg::RAX);
        pair_rr(a, s, Reg::RAX, Reg::R13);
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        free(a, rt, Reg::R13);
        pair_empty(a, s, Reg::R14, empty);
        leave(a, W_FRAME);
    }

    start(a, n.write);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, W_FRAME);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSI, 8));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RDX);
        clamp_chunk(a);
        a.mov_rr(Size::B64, Reg::R8, Reg::RAX);
        a.lea(Reg::RDX, Mem::indexed(Reg::RSI, Reg::RDX, 1, 16));
        a.mov_rr(Size::B64, Reg::RCX, Reg::RDI);
        a.mov_ri(Reg::R9, 0);
        ws(a, imports, "send");
        w_check(a, failed);
        a.jmp(done);
        a.bind(failed);
        last_status(a, n, imports);
        a.bind(done);
        leave(a, W_FRAME);
    }

    start(a, n.close);
    enter(a, W_FRAME);
    w_close(a, imports, Reg::RDI);
    leave(a, W_FRAME);

    start(a, n.shutdown);
    enter(a, W_FRAME);
    a.mov_rr(Size::B64, Reg::RCX, Reg::RDI);
    a.mov_ri(Reg::RDX, 1);
    ws(a, imports, "shutdown");
    leave(a, W_FRAME);

    start(a, n.wait);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, W_FRAME);
        a.mov_rr(Size::B64, Reg::R8, Reg::RDX);
        a.store(Size::B64, Mem::base(Reg::RSP, 80), Reg::RDI);
        a.mov_ri(Reg::RAX, POLLRDNORM as i64);
        a.mov_ri(Reg::RCX, POLLWRNORM);
        a.test_rr(Size::B64, Reg::RSI, Reg::RSI);
        a.cmov(Cond::Ne, Size::B64, Reg::RAX, Reg::RCX);
        a.store(Size::B32, Mem::base(Reg::RSP, 88), Reg::RAX);
        a.lea(Reg::RCX, Mem::base(Reg::RSP, 80));
        a.mov_ri(Reg::RDX, 1);
        ws(a, imports, "WSAPoll");
        w_check(a, failed);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 0);
        a.jcc(Cond::Le, done);
        a.mov_ri(Reg::RAX, 1);
        a.bind(done);
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        leave(a, W_FRAME);
    }

    start(a, n.port);
    {
        let failed = a.new_label();
        enter(a, W_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 96), 28);
        a.mov_rr(Size::B64, Reg::RCX, Reg::RDI);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, 64));
        a.lea(Reg::R8, Mem::base(Reg::RSP, 96));
        ws(a, imports, "getsockname");
        w_check(a, failed);
        a.load(Size::B32, Reg::RAX, Mem::base(Reg::RSP, 64));
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        leave(a, W_FRAME);
    }

    // resolve: GetAddrInfoW for IPv4 stream addresses; the result list holds each `sin_addr`.
    start(a, n.resolve);
    {
        let (failed, top, done) = (a.new_label(), a.new_label(), a.new_label());
        enter(a, W_FRAME);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.call(n.startup);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.mov_ri(Reg::RSI, 0);
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        for at in [64, 72, 80, 88, 96, 104] {
            a.store_imm(Size::B64, Mem::base(Reg::RSP, at), 0);
        }
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 68), 2);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 72), 1);
        a.store_imm(Size::B64, stack_arg(0), 0);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.mov_ri(Reg::RDX, 0);
        a.lea(Reg::R8, Mem::base(Reg::RSP, 64));
        a.lea(Reg::R9, stack_arg(0));
        ws(a, imports, "GetAddrInfoW");
        a.mov_rr(Size::B32, Reg::R13, Reg::RAX);
        free(a, rt, Reg::R12);
        a.test_rr(Size::B64, Reg::R13, Reg::R13);
        a.jcc(Cond::Ne, failed);
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.load(Size::B64, Reg::R14, stack_arg(0));
        a.bind(top);
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.jcc(Cond::E, done);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::R14, 32));
        a.load(Size::B32, Reg::RSI, Mem::base(Reg::RAX, 4));
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(s.append);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.load(Size::B64, Reg::R14, Mem::base(Reg::R14, 40));
        a.jmp(top);
        a.bind(done);
        a.load(Size::B64, Reg::RCX, stack_arg(0));
        ws(a, imports, "FreeAddrInfoW");
        a.mov_ri(Reg::RAX, 0);
        pair_rr(a, s, Reg::RAX, Reg::R12);
        leave(a, W_FRAME);
        a.bind(failed);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R13);
        a.call(n.status);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.call(s.empty_list);
        pair_rr(a, s, Reg::R13, Reg::RAX);
        leave(a, W_FRAME);
    }

    // dns: `GetNetworkParams` twice (for the size, then the data); the result lists the text of each
    // entry of `DnsServerList` (an `IP_ADDR_STRING` at 272 of `FIXED_INFO`: the next entry, then the
    // address). Status 0 even when the call fails, as the system has a list (an empty one then).
    start(a, n.dns);
    {
        let (top, done) = (a.new_label(), a.new_label());
        enter(a, W_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 80), 0);
        a.mov_ri(Reg::RCX, 0);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, 80));
        iphlp(a, imports, "GetNetworkParams");
        a.load(Size::B32, Reg::RDI, Mem::base(Reg::RSP, 80));
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 16);
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, 80));
        iphlp(a, imports, "GetNetworkParams");
        a.mov_rr(Size::B32, Reg::R13, Reg::RAX);
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
        a.test_rr(Size::B64, Reg::R13, Reg::R13);
        a.jcc(Cond::Ne, done);
        a.lea(Reg::R14, Mem::base(Reg::R12, 272));
        a.bind(top);
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.jcc(Cond::E, done);
        a.lea(Reg::RDI, Mem::base(Reg::R14, 8));
        crate::sys::strlen(a);
        a.call(s.from_bytes);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R15);
        a.call(s.append);
        a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
        a.load(Size::B64, Reg::R14, Mem::base(Reg::R14, 0));
        a.jmp(top);
        a.bind(done);
        free(a, rt, Reg::R12);
        a.mov_ri(Reg::RAX, 0);
        pair_rr(a, s, Reg::RAX, Reg::R15);
        leave(a, W_FRAME);
    }

    // udp: a non-blocking datagram socket that has sent `data` to the address.
    start(a, n.udp);
    {
        let (failed, opened_failed) = (a.new_label(), a.new_label());
        enter(a, W_FRAME);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        w_sockaddr(a, Reg::RDI);
        a.call(n.startup);
        w_socket(a, imports, 2, 17, failed);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        w_nonblocking(a, imports, Reg::R14);
        addr_len(a, 64, Reg::RAX);
        a.store(Size::B64, stack_arg(1), Reg::RAX);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R14);
        a.lea(Reg::RDX, Mem::base(Reg::R12, 16));
        a.load(Size::B64, Reg::R8, Mem::base(Reg::R12, 8));
        a.mov_ri(Reg::R9, 0);
        a.lea(Reg::RAX, Mem::base(Reg::RSP, 64));
        a.store(Size::B64, stack_arg(0), Reg::RAX);
        ws(a, imports, "sendto");
        w_check(a, opened_failed);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
        leave(a, W_FRAME);
        a.bind(opened_failed);
        last_status(a, n, imports);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        w_close(a, imports, Reg::R14);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        leave(a, W_FRAME);
    }

    // connected: the socket's pending error (`SO_ERROR`).
    start(a, n.connected);
    {
        let (failed, done) = (a.new_label(), a.new_label());
        enter(a, W_FRAME);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 80), 0);
        a.store_imm(Size::B32, Mem::base(Reg::RSP, 84), 4);
        a.mov_rr(Size::B64, Reg::RCX, Reg::RDI);
        a.mov_ri(Reg::RDX, 0xFFFF);
        a.mov_ri(Reg::R8, SO_ERROR_W);
        a.lea(Reg::R9, Mem::base(Reg::RSP, 80));
        a.lea(Reg::RAX, Mem::base(Reg::RSP, 84));
        a.store(Size::B64, stack_arg(0), Reg::RAX);
        ws(a, imports, "getsockopt");
        w_check(a, failed);
        a.load(Size::B32, Reg::RDI, Mem::base(Reg::RSP, 80));
        a.mov_ri(Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
        a.jcc(Cond::E, done);
        a.call(n.status);
        a.bind(done);
        leave(a, W_FRAME);
        a.bind(failed);
        last_status(a, n, imports);
        leave(a, W_FRAME);
    }

    emit_poll(a, rt, s, n, W_FRAME, 4, Size::B64, (POLLRDNORM as i64, POLLWRNORM), |a| {
        a.mov_rr(Size::B64, Reg::RCX, Reg::R14);
        a.mov_rr(Size::B64, Reg::RDX, Reg::R13);
        a.mov_rr(Size::B64, Reg::R8, Reg::R12);
        ws(a, imports, "WSAPoll");
        a.movsx_rr(Size::B32, Reg::RAX, Reg::RAX);
    });

    // random: `BCryptGenRandom` with the system's preferred generator.
    start(a, n.random);
    {
        enter(a, W_FRAME);
        random_buffer(a, rt);
        a.mov_ri(Reg::RCX, 0);
        a.lea(Reg::RDX, Mem::base(Reg::R13, 16));
        a.mov_rr(Size::B32, Reg::R8, Reg::RBX);
        a.mov_ri(Reg::R9, 2);
        import(a, imports, "bcrypt", "BCryptGenRandom");
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, W_FRAME);
    }

    // roots: the encoded certificates of the system stores `ROOT` and `AuthRoot` (crypt32), in the
    // order they list them.
    start(a, n.roots);
    {
        enter(a, W_FRAME);
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
        a.mov_ri(Reg::RBX, -5);
        // Each name as NUL-terminated ANSI text.
        for name in [[0x544F_4F52, 0, 0], [0x6874_7541, 0x746F_6F52, 0]] {
            let (top, done, closed) = (a.new_label(), a.new_label(), a.new_label());
            for (k, w) in name.iter().enumerate() {
                a.store_imm(Size::B32, Mem::base(Reg::RSP, 96 + 4 * k as i32), *w);
            }
            a.mov_ri(Reg::RCX, 0);
            a.lea(Reg::RDX, Mem::base(Reg::RSP, 96));
            import(a, imports, "crypt32", "CertOpenSystemStoreA");
            a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
            a.jcc(Cond::E, closed);
            a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
            a.mov_ri(Reg::RBX, 0);
            a.mov_ri(Reg::R14, 0);
            a.bind(top);
            a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
            a.mov_rr(Size::B64, Reg::RDX, Reg::R14);
            import(a, imports, "crypt32", "CertEnumCertificatesInStore");
            a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
            a.jcc(Cond::E, done);
            a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
            // CERT_CONTEXT: the encoded bytes at 8, their length at 16.
            a.load(Size::B64, Reg::RDI, Mem::base(Reg::R14, 8));
            a.load(Size::B32, Reg::RSI, Mem::base(Reg::R14, 16));
            a.call(s.from_bytes);
            a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
            a.mov_rr(Size::B64, Reg::RDI, Reg::R15);
            a.call(s.append);
            a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
            a.jmp(top);
            a.bind(done);
            a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
            a.mov_ri(Reg::RDX, 0);
            import(a, imports, "crypt32", "CertCloseStore");
            a.bind(closed);
        }
        pair_rr(a, s, Reg::RBX, Reg::R15);
        leave(a, W_FRAME);
    }
}

/// A call of the function `name` of the Windows library `lib`, imported on first use.
fn import(a: &mut Asm, imports: &mut Vec<(String, String)>, lib: &str, name: &str) {
    let i = match imports.iter().position(|(_, n)| n == name) {
        Some(i) => i,
        None => {
            imports.push((lib.into(), name.into()));
            imports.len() - 1
        }
    };
    a.call_m(Mem::Sym(crate::codegen::import_base(Target::Windows) + i as u32));
}
