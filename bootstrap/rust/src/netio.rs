//! `std.net` for the interpreter: the system interface of `std/net.sq` on the
//! host's sockets, kept in a process-wide table, and `task.sys_poll` over them.
//! Connecting waits here (`connected` then has nothing to report).
//! UDP sockets send their datagram when they are made and are read like connections.
//!
//! Statuses and addresses are those of the native routines (`net.rs`): a
//! socket address travels as 28 bytes laid out as Linux's `sockaddr_in` or
//! `sockaddr_in6`, statuses below zero name the failure. Text read from a connection
//! must be UTF-8 here: a character split between two reads waits for the rest,
//! and invalid bytes become U+FFFD.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Mutex;

enum Sock {
    /// A connection and the bytes of a character not complete yet.
    Conn(TcpStream, Vec<u8>),
    Listen(TcpListener),
    Udp(UdpSocket),
}

struct Table {
    next: i128,
    socks: HashMap<i128, Sock>,
}

static TABLE: Mutex<Option<Table>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Table) -> T) -> T {
    let mut guard = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(|| Table { next: 3, socks: HashMap::new() }))
}

fn add(s: Sock) -> i128 {
    with(|t| {
        let h = t.next;
        t.next += 1;
        t.socks.insert(h, s);
        h
    })
}

/// System error codes and the statuses they map to, as in `net.rs`.
#[cfg(windows)]
const CODES: &[(i32, i128)] = &[(10035, -1), (10061, -2), (10054, -3), (10053, -3), (10057, -3), (10058, -3), (10048, -4), (11001, -5), (11004, -5), (10060, -6), (10051, -6), (10065, -6)];
#[cfg(target_os = "macos")]
const CODES: &[(i32, i128)] = &[(35, -1), (4, -1), (36, -1), (61, -2), (54, -3), (32, -3), (53, -3), (57, -3), (48, -4), (60, -6), (51, -6), (65, -6)];
#[cfg(not(any(windows, target_os = "macos")))]
const CODES: &[(i32, i128)] = &[(11, -1), (4, -1), (115, -1), (111, -2), (104, -3), (32, -3), (103, -3), (107, -3), (98, -4), (110, -6), (101, -6), (113, -6)];

fn status(e: &std::io::Error) -> i128 {
    use std::io::ErrorKind as K;
    if let Some(code) = e.raw_os_error() {
        return CODES.iter().find(|(c, _)| *c == code).map_or(-1000 - code as i128, |(_, s)| *s);
    }
    match e.kind() {
        K::WouldBlock | K::Interrupted => -1,
        K::ConnectionRefused => -2,
        K::ConnectionReset | K::ConnectionAborted | K::BrokenPipe | K::NotConnected => -3,
        K::AddrInUse => -4,
        K::TimedOut => -6,
        _ => -1000,
    }
}

fn addr(b: &[u8]) -> SocketAddr {
    let at = |i: usize| b.get(i).copied().unwrap_or(0);
    let port = u16::from_be_bytes([at(2), at(3)]);
    if at(0) == 10 {
        let ip: [u8; 16] = std::array::from_fn(|i| at(8 + i));
        let zone = u32::from_le_bytes([at(24), at(25), at(26), at(27)]);
        SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::from(ip), port, 0, zone))
    } else {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(at(4), at(5), at(6), at(7)), port))
    }
}

pub fn connect(word: &[u8]) -> i128 {
    match TcpStream::connect(addr(word)).and_then(|s| s.set_nonblocking(true).map(|_| s)) {
        Ok(s) => add(Sock::Conn(s, vec![])),
        Err(e) => status(&e),
    }
}

/// The connection was made by `connect`.
pub fn connected(_h: i128) -> i128 {
    0
}

pub fn listen(word: &[u8]) -> i128 {
    match TcpListener::bind(addr(word)).and_then(|l| l.set_nonblocking(true).map(|_| l)) {
        Ok(l) => add(Sock::Listen(l)),
        Err(e) => status(&e),
    }
}

pub fn accept(h: i128) -> i128 {
    let r = with(|t| match t.socks.get(&h) {
        Some(Sock::Listen(l)) => Some(l.accept()),
        _ => None,
    });
    match r {
        Some(Ok((s, _))) => match s.set_nonblocking(true) {
            Ok(()) => add(Sock::Conn(s, vec![])),
            Err(e) => status(&e),
        },
        Some(Err(e)) => status(&e),
        None => -1009,
    }
}

/// (count, text): the count is the number of bytes handed over, 0 at the end.
pub fn read(h: i128, max: i128) -> (i128, String) {
    with(|t| {
        let Some(Sock::Conn(s, pending)) = t.socks.get_mut(&h) else { return (-1009, String::new()) };
        let mut buf = vec![0u8; max.clamp(1, 1 << 20) as usize];
        let n = match s.read(&mut buf) {
            Ok(n) => n,
            Err(e) => return (status(&e), String::new()),
        };
        if n == 0 {
            let rest = String::from_utf8_lossy(pending).into_owned();
            pending.clear();
            return (rest.len() as i128, rest);
        }
        pending.extend_from_slice(&buf[..n]);
        let text = match std::str::from_utf8(pending) {
            Ok(s) => s.to_string(),
            Err(e) if e.error_len().is_none() => {
                let at = e.valid_up_to();
                let s = String::from_utf8_lossy(&pending[..at]).into_owned();
                pending.drain(..at);
                if s.is_empty() {
                    return (-1, s);
                }
                return (s.len() as i128, s);
            }
            Err(_) => String::from_utf8_lossy(pending).into_owned(),
        };
        pending.clear();
        (text.len() as i128, text)
    })
}

/// What arrived next as it is: first any bytes `read` kept back from an unfinished character.
pub fn read_bytes(h: i128, max: i128) -> (i128, Vec<u8>) {
    with(|t| {
        let mut buf = vec![0u8; max.clamp(1, 1 << 20) as usize];
        let got = match t.socks.get_mut(&h) {
            Some(Sock::Conn(s, pending)) => {
                if !pending.is_empty() {
                    let rest = std::mem::take(pending);
                    return (rest.len() as i128, rest);
                }
                s.read(&mut buf)
            }
            Some(Sock::Udp(s)) => s.recv(&mut buf),
            _ => return (-1009, vec![]),
        };
        match got {
            Ok(n) => {
                buf.truncate(n);
                (n as i128, buf)
            }
            Err(e) => (status(&e), vec![]),
        }
    })
}

pub fn write_bytes(h: i128, bytes: &[u8], from: i128) -> i128 {
    with(|t| {
        let Some(Sock::Conn(s, _)) = t.socks.get_mut(&h) else { return -1009 };
        let from = (from.max(0) as usize).min(bytes.len());
        match s.write(&bytes[from..]) {
            Ok(n) => n as i128,
            Err(e) => status(&e),
        }
    })
}

pub fn shutdown(h: i128) {
    with(|t| {
        if let Some(Sock::Conn(s, _)) = t.socks.get(&h) {
            let _ = s.shutdown(std::net::Shutdown::Write);
        }
    });
}

pub fn close(h: i128) {
    with(|t| t.socks.remove(&h));
}

#[cfg(windows)]
mod os {
    #[repr(C)]
    pub struct PollFd {
        pub fd: u64,
        pub events: i16,
        pub revents: i16,
    }
    #[link(name = "ws2_32")]
    unsafe extern "system" {
        pub fn WSAPoll(fds: *mut PollFd, n: u32, timeout: i32) -> i32;
    }
    pub const READ: i16 = 0x100;
    pub const WRITE: i16 = 0x10;
    pub fn poll(fd: u64, events: i16, ms: i32) -> i32 {
        let mut p = PollFd { fd, events, revents: 0 };
        unsafe { WSAPoll(&mut p, 1, ms) }
    }
    pub fn poll_all(fds: &mut [PollFd], ms: i32) -> i32 {
        unsafe { WSAPoll(fds.as_mut_ptr(), fds.len() as u32, ms) }
    }
    pub fn raw(s: &impl std::os::windows::io::AsRawSocket) -> u64 {
        s.as_raw_socket()
    }
}

#[cfg(not(windows))]
mod os {
    #[repr(C)]
    pub struct PollFd {
        pub fd: i32,
        pub events: i16,
        pub revents: i16,
    }
    unsafe extern "C" {
        #[link_name = "poll"]
        fn sys_poll(fds: *mut PollFd, n: u64, timeout: i32) -> i32;
    }
    pub const READ: i16 = 1;
    pub const WRITE: i16 = 4;
    pub fn poll(fd: i32, events: i16, ms: i32) -> i32 {
        let mut p = PollFd { fd, events, revents: 0 };
        unsafe { sys_poll(&mut p, 1, ms) }
    }
    pub fn poll_all(fds: &mut [PollFd], ms: i32) -> i32 {
        unsafe { sys_poll(fds.as_mut_ptr(), fds.len() as u64, ms) }
    }
    pub fn raw(s: &impl std::os::fd::AsRawFd) -> i32 {
        s.as_raw_fd()
    }
}

/// 1 when ready, 0 after `ms` milliseconds; a connection with a partial character waits for more.
pub fn wait(h: i128, write: bool, ms: i128) -> i128 {
    let fd = with(|t| match t.socks.get(&h) {
        Some(Sock::Conn(s, _)) => Some(os::raw(s)),
        Some(Sock::Listen(l)) => Some(os::raw(l)),
        Some(Sock::Udp(u)) => Some(os::raw(u)),
        None => None,
    });
    let Some(fd) = fd else { return -1009 };
    let r = os::poll(fd, if write { os::WRITE } else { os::READ }, ms.clamp(-1, i32::MAX as i128) as i32);
    if r < 0 {
        return status(&std::io::Error::last_os_error());
    }
    (r > 0) as i128
}

/// `task.sys_poll`: `entries` are `socket * 2 + 1 to wait for writing`; the positions of those
/// ready (or closed, or failed) after at most `ms` milliseconds (-1: no limit). A socket that is
/// gone counts as ready, so that its task finds out.
pub fn poll(entries: &[i128], ms: i128) -> Vec<i128> {
    let socks: Vec<_> = with(|t| {
        entries
            .iter()
            .map(|e| match t.socks.get(&(e >> 1)) {
                Some(Sock::Conn(s, _)) => Some(os::raw(s)),
                Some(Sock::Listen(l)) => Some(os::raw(l)),
                Some(Sock::Udp(u)) => Some(os::raw(u)),
                None => None,
            })
            .collect()
    });
    if socks.iter().any(|s| s.is_none()) {
        return (0..entries.len() as i128).filter(|&i| socks[i as usize].is_none()).collect();
    }
    let mut fds: Vec<os::PollFd> = socks.iter().zip(entries).map(|(s, e)| os::PollFd { fd: s.unwrap(), events: if e & 1 == 1 { os::WRITE } else { os::READ }, revents: 0 }).collect();
    if os::poll_all(&mut fds, ms.clamp(-1, i32::MAX as i128) as i32) <= 0 {
        return vec![];
    }
    (0..fds.len() as i128).filter(|&i| fds[i as usize].revents != 0).collect()
}

pub fn port(h: i128) -> i128 {
    let local = with(|t| match t.socks.get(&h) {
        Some(Sock::Conn(s, _)) => s.local_addr().ok(),
        Some(Sock::Listen(l)) => l.local_addr().ok(),
        Some(Sock::Udp(u)) => u.local_addr().ok(),
        None => None,
    });
    match local {
        Some(a) => 2 | (((a.port() >> 8) as i128) << 16) | (((a.port() & 255) as i128) << 24),
        None => -1009,
    }
}

pub fn resolve(host: &str) -> (i128, Vec<i128>) {
    match (host, 0).to_socket_addrs() {
        Ok(addrs) => {
            let mut out = vec![];
            for a in addrs {
                if let std::net::SocketAddr::V4(v4) = a {
                    let raw = u32::from_le_bytes(v4.ip().octets()) as i128;
                    if !out.contains(&raw) {
                        out.push(raw);
                    }
                }
            }
            (0, out)
        }
        Err(_) => (-5, vec![]),
    }
}

/// A non-blocking UDP socket that has sent `data` to the address.
pub fn udp(word: &[u8], data: &[u8]) -> i128 {
    let run = || -> std::io::Result<UdpSocket> {
        let s = UdpSocket::bind(if addr(word).is_ipv6() { "[::]:0" } else { "0.0.0.0:0" })?;
        s.set_nonblocking(true)?;
        s.send_to(data, addr(word))?;
        Ok(s)
    };
    match run() {
        Ok(s) => add(Sock::Udp(s)),
        Err(e) => status(&e),
    }
}

/// The system's DNS servers: on Windows those of `GetNetworkParams`, elsewhere -7 (the library
/// reads `/etc/resolv.conf`).
#[cfg(windows)]
pub fn dns() -> (i128, Vec<String>) {
    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn GetNetworkParams(info: *mut u8, len: *mut u32) -> u32;
    }
    let mut len = 0u32;
    unsafe { GetNetworkParams(std::ptr::null_mut(), &mut len) };
    let mut buf = vec![0u64; len as usize / 8 + 2];
    if unsafe { GetNetworkParams(buf.as_mut_ptr() as *mut u8, &mut len) } != 0 {
        return (0, vec![]);
    }
    let mut out = vec![];
    // `FIXED_INFO.DnsServerList` at 272: an `IP_ADDR_STRING`, the next entry, then the address text.
    let mut entry = unsafe { (buf.as_ptr() as *const u8).add(272) };
    while !entry.is_null() {
        let text = unsafe { std::ffi::CStr::from_ptr(entry.add(8) as *const std::ffi::c_char) };
        out.push(text.to_string_lossy().into_owned());
        entry = unsafe { *(entry as *const *const u8) };
    }
    (0, out)
}

#[cfg(not(windows))]
pub fn dns() -> (i128, Vec<String>) {
    (-7, vec![])
}

/// `n` bytes from the system's random number generator.
pub fn random(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(alg: *mut u8, buf: *mut u8, len: u32, flags: u32) -> i32;
        }
        // BCRYPT_USE_SYSTEM_PREFERRED_RNG
        unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), n as u32, 2) };
    }
    #[cfg(not(windows))]
    {
        let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf));
    }
    buf
}

/// The encoded certificates of the system's root stores (`ROOT` and `AuthRoot`, Windows);
/// elsewhere status -7.
#[cfg(windows)]
pub fn roots() -> (i128, Vec<Vec<u8>>) {
    #[repr(C)]
    #[allow(dead_code)]
    struct CertContext {
        kind: u32,
        encoded: *const u8,
        len: u32,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CertOpenSystemStoreA(prov: usize, name: *const u8) -> *mut u8;
        fn CertEnumCertificatesInStore(store: *mut u8, prev: *const CertContext) -> *const CertContext;
        fn CertCloseStore(store: *mut u8, flags: u32) -> i32;
    }
    let mut out = vec![];
    let mut status = -5;
    for name in [c"ROOT", c"AuthRoot"] {
        unsafe {
            let store = CertOpenSystemStoreA(0, name.as_ptr().cast());
            if store.is_null() {
                continue;
            }
            status = 0;
            let mut c: *const CertContext = std::ptr::null();
            loop {
                c = CertEnumCertificatesInStore(store, c);
                if c.is_null() {
                    break;
                }
                out.push(std::slice::from_raw_parts((*c).encoded, (*c).len as usize).to_vec());
            }
            CertCloseStore(store, 0);
        }
    }
    (status, out)
}

#[cfg(not(windows))]
pub fn roots() -> (i128, Vec<Vec<u8>>) {
    (-7, vec![])
}
