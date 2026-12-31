//! `std.uefi` (9.578) in-process: the program is a UEFI image mapped into this process and called as a firmware would call it, with a fake `EFI_SYSTEM_TABLE`, a fake
//! `EFI_BOOT_SERVICES` whose every entry is a stub that records the call (the slot, the arguments, the alignment of the stack) and answers as the specification says,
//! fake protocols (the text input, the Graphics Output Protocol with a framebuffer of this process, the loaded image), a fake memory map, configuration tables and
//! runtime services. The offsets of every structure are checked against tables transcribed from the specification (4.3, 4.4, 4.5, 7.2, 8.3, 9.1, 12.3, 12.9), not
//! against the library's own: a program prints each field of a structure filled with a pattern of its own offsets. What only a firmware can show is `tests/uefi_qemu.rs`.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

mod common;

#[path = "uefi/host.rs"]
mod host;
use host::*;
use std::arch::naked_asm;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const ERROR_BIT: u64 = 1 << 63;
const UNSUPPORTED: u64 = ERROR_BIT | 3;
const BUFFER_TOO_SMALL: u64 = ERROR_BIT | 5;
const NOT_READY: u64 = ERROR_BIT | 6;
const INVALID_PARAMETER: u64 = ERROR_BIT | 2;
const NOT_FOUND: u64 = ERROR_BIT | 14;
const OUT_OF_RESOURCES: u64 = ERROR_BIT | 9;

fn build(src: &str) -> Vec<u8> {
    match common::build_target("t.sq", src, "uefi-x86_64", false) {
        Some(Ok(image)) => image,
        other => panic!("not built: {:?}", other.map(|r| r.err())),
    }
}

fn norm(s: &str) -> String {
    s.replace("\r\n", "\n")
}

// ---------------------------------------------------------------- the fake firmware
/// A GUID as the 16 bytes it has in memory: the first three groups little-endian, the last two as written (UEFI 2.10, appendix A).
fn guid(text: &str) -> [u8; 16] {
    let h: Vec<u8> = text.replace('-', "").as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
    let mut g = [0u8; 16];
    for (i, k) in [3, 2, 1, 0, 5, 4, 7, 6].iter().enumerate() {
        g[i] = h[*k];
    }
    g[8..].copy_from_slice(&h[8..]);
    g
}
const GOP_GUID: &str = "9042a9de-23dc-4a38-96fb-7aded080516a";
const LOADED_IMAGE_GUID: &str = "5b1b31a1-9562-11d2-8e3f-00a0c969723b";
const ACPI20_GUID: &str = "8868e871-e4f1-11d3-bc22-0080c73c8881";
const ACPI10_GUID: &str = "eb9d2d30-2d88-11d3-9a16-0090273fc14d";
const SFS_GUID: &str = "964e5b22-6459-11d2-8e39-00a0c969723b";
const FILE_INFO_GUID: &str = "09576e92-6d3f-11d2-8e39-00a0c969723b";
const ACCESS_DENIED: u64 = ERROR_BIT | 15;

#[derive(Default)]
struct State {
    /// (slot, the six argument registers) of every call, in order.
    calls: Vec<(usize, [usize; 6])>,
    map: Vec<[u64; 5]>,
    key: u64,
    /// The first `stale_exits` calls of `ExitBootServices` find the map changed (the key is stale).
    stale_exits: usize,
    /// How many entries the map grows by right after the first `GetMemoryMap` (a size query).
    grow_after_query: usize,
    queried: bool,
    keys: VecDeque<(u16, u16)>,
    not_ready_first: bool,
    gop: usize,
    /// The handles `LocateHandleBuffer` finds for the Graphics Output Protocol (each answers `HandleProtocol` with `gop`).
    gop_handles: Vec<usize>,
    loaded_image: usize,
    mode_set: Vec<usize>,
    /// (type, memory type, pages, address) of every `AllocatePages`.
    allocs: Vec<(usize, usize, usize, usize)>,
    frees: Vec<(usize, usize)>,
    /// `AllocatePages` refuses after this many calls.
    alloc_limit: usize,
    exits: Vec<(usize, u64)>,
    exited: bool,
    /// Slots of the boot services called after `ExitBootServices` succeeded (there must be none).
    after_exit: Vec<usize>,
    stalls: Vec<usize>,
    resets: Vec<(usize, usize)>,
    waits: Vec<(usize, usize)>,
    wait_for_key: usize,
    /// The volume: the files by path (no leading separator, `/` between components); a directory is a path that is a prefix of one, or the root `""`.
    files: BTreeMap<String, Vec<u8>>,
    /// Open handles: the interface address -> (path, position, opened for writing).
    open: HashMap<usize, (String, usize, bool)>,
    /// Every call of the file protocol, as text (`open root x mode 1`, `read x 5`, `close x`).
    fs_log: Vec<String>,
    sfs: usize,
    /// (the ten arguments of `Blt` after `This`).
    blts: Vec<[usize; 9]>,
    queries: Vec<usize>,
    pool_frees: Vec<usize>,
    /// The graphics modes `QueryMode` knows: width, height, pixels per line, format, red, green and blue masks.
    modes: Vec<[u32; 7]>,
    /// The screen the fake `Blt` works on, as 0x00RRGGBB words: (address, width, height, stride).
    screen: (usize, usize, usize, usize),
    /// (type, notify function, notify context) of every `CreateEvent`; the events are 0xE000 and up.
    events: Vec<(usize, usize, usize)>,
    /// (event, type, ticks) of every `SetTimer`.
    timers: Vec<(usize, usize, usize)>,
    closed_events: Vec<usize>,
    signaled: Vec<usize>,
    /// `CheckEvent` answers `NOT_READY` this many times, then success.
    check_not_ready: usize,
    checks: Vec<usize>,
    wait_lists: Vec<Vec<usize>>,
    wait_index: usize,
    /// The variables: (name, vendor GUID) -> (attributes, bytes).
    vars: BTreeMap<(String, [u8; 16]), (u32, Vec<u8>)>,
    /// (name, DataSize in, Data pointer) of every `GetVariable`.
    var_gets: Vec<(String, usize, usize)>,
    /// (size, descriptor size, version, the descriptors) of every `SetVirtualAddressMap`.
    vams: Vec<(usize, usize, usize, Vec<[u64; 5]>)>,
}
static ST: Mutex<Option<State>> = Mutex::new(None);
static CUR_SLOT: AtomicUsize = AtomicUsize::new(0);

fn st<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = ST.lock().unwrap_or_else(|e| e.into_inner());
    f(g.as_mut().expect("no fake firmware is set up"))
}
unsafe fn w64(p: usize, v: u64) {
    unsafe { (p as *mut u64).write_unaligned(v) }
}
unsafe fn w32(p: usize, v: u32) {
    unsafe { (p as *mut u32).write_unaligned(v) }
}
unsafe fn r64(p: usize) -> u64 {
    unsafe { (p as *const u64).read_unaligned() }
}
unsafe fn bytes_at(p: usize, n: usize) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(p as *const u8, n).to_vec() }
}

/// The fake boot service called through slot `CUR_SLOT` (the stub put it there): the specification's behaviour, as far as the tests need.
extern "win64" fn service(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize, i: usize, j: usize) -> usize {
    let slot = CUR_SLOT.load(Ordering::SeqCst);
    st(|s| {
        s.calls.push((slot, [a, b, c, d, e, f]));
        if s.exited && slot < 44 {
            s.after_exit.push(slot);
        }
    });
    unsafe {
        match slot {
            // AllocatePages(Type, MemoryType, Pages, *Memory)
            2 => {
                let refuse = st(|s| s.allocs.len() >= s.alloc_limit);
                if refuse {
                    return OUT_OF_RESOURCES as usize;
                }
                let layout = std::alloc::Layout::from_size_align(c * 4096, 4096).unwrap();
                let p = std::alloc::alloc(layout) as usize;
                // Firmware memory is not zeroed: the heap must clear what it takes.
                std::ptr::write_bytes(p as *mut u8, 0xAA, c * 4096);
                w64(d, p as u64);
                st(|s| {
                    s.allocs.push((a, b, c, p));
                    s.key += 1;
                });
                0
            }
            // FreePages(Memory, Pages)
            3 => {
                st(|s| {
                    s.frees.push((a, b));
                    s.key += 1;
                });
                0
            }
            // GetMemoryMap(*Size, *Map, *Key, *DescriptorSize, *DescriptorVersion)
            4 => {
                let (map, key, grow, first) = st(|s| {
                    let first = !s.queried;
                    s.queried = true;
                    (s.map.clone(), s.key, s.grow_after_query, first)
                });
                let need = map.len() * 48;
                let have = r64(a) as usize;
                if have < need || b == 0 {
                    w64(a, need as u64);
                    if first && grow > 0 {
                        st(|s| {
                            for k in 0..grow {
                                let last = s.map.last().copied().unwrap();
                                s.map.push([7, last[1] + last[3] * 4096 + (k as u64) * 0x100000, 0, 1, 0xF]);
                            }
                            s.key += 1;
                        });
                    }
                    return BUFFER_TOO_SMALL as usize;
                }
                for (i, m) in map.iter().enumerate() {
                    let at = b + i * 48;
                    w32(at, m[0] as u32);
                    w32(at + 4, 0);
                    w64(at + 8, m[1]);
                    w64(at + 16, m[2]);
                    w64(at + 24, m[3]);
                    w64(at + 32, m[4]);
                    w64(at + 40, 0xDEADBEEF);
                }
                w64(a, need as u64);
                w64(c, key);
                w64(d, 48);
                w32(e, 1);
                0
            }
            // FreePool(Buffer)
            6 => {
                st(|s| s.pool_frees.push(a));
                0
            }
            // CreateEvent(Type, NotifyTpl, NotifyFunction, NotifyContext, *Event)
            7 => {
                let id = st(|s| {
                    s.events.push((a, c, d));
                    0xE000 + s.events.len() - 1
                });
                w64(e, id as u64);
                0
            }
            // SetTimer(Event, Type, TriggerTime)
            8 => {
                st(|s| s.timers.push((a, b, c)));
                0
            }
            // WaitForEvent(NumberOfEvents, *Event, *Index)
            9 => {
                let list: Vec<usize> = (0..a).map(|k| r64(b + 8 * k) as usize).collect();
                let idx = st(|s| {
                    s.waits.push((a, r64(b) as usize));
                    s.wait_lists.push(list);
                    s.wait_index
                });
                w64(c, idx as u64);
                0
            }
            // SignalEvent(Event)
            10 => {
                st(|s| s.signaled.push(a));
                0
            }
            // CloseEvent(Event)
            11 => {
                st(|s| s.closed_events.push(a));
                0
            }
            // CheckEvent(Event)
            12 => {
                let ready = st(|s| {
                    s.checks.push(a);
                    if s.check_not_ready > 0 {
                        s.check_not_ready -= 1;
                        false
                    } else {
                        true
                    }
                });
                if ready { 0 } else { NOT_READY as usize }
            }
            // HandleProtocol(Handle, *Protocol, **Interface)
            16 => {
                let g = bytes_at(b, 16);
                if g == guid(LOADED_IMAGE_GUID) {
                    let li = st(|s| s.loaded_image);
                    w64(c, li as u64);
                    0
                } else if g == guid(GOP_GUID) && st(|s| s.gop_handles.contains(&a)) {
                    let gop = st(|s| s.gop);
                    w64(c, gop as u64);
                    0
                } else if g == guid(SFS_GUID) && a == 0xD0D0 {
                    let sfs = st(|s| s.sfs);
                    w64(c, sfs as u64);
                    0
                } else {
                    UNSUPPORTED as usize
                }
            }
            // ExitBootServices(ImageHandle, MapKey)
            26 => {
                st(|s| {
                    s.exits.push((a, b as u64));
                    if s.stale_exits > 0 {
                        s.stale_exits -= 1;
                        // The map changed between the two calls: the next `GetMemoryMap` gives a new key.
                        s.key += 1;
                        return INVALID_PARAMETER as usize;
                    }
                    if b as u64 != s.key {
                        return INVALID_PARAMETER as usize;
                    }
                    s.exited = true;
                    EXITED.store(1, Ordering::SeqCst);
                    0
                })
            }
            // Stall(Microseconds)
            28 => {
                st(|s| s.stalls.push(a));
                0
            }
            // LocateHandleBuffer(SearchType, *Protocol, *SearchKey, *NoHandles, **Buffer)
            36 => {
                let g = bytes_at(b, 16);
                let handles = st(|s| s.gop_handles.clone());
                if a == 2 && g == guid(GOP_GUID) && !handles.is_empty() {
                    let buf: Vec<u64> = handles.iter().map(|h| *h as u64).collect();
                    let at = buf.as_ptr() as usize;
                    std::mem::forget(buf);
                    w64(d, handles.len() as u64);
                    w64(e, at as u64);
                    0
                } else {
                    NOT_FOUND as usize
                }
            }
            // LocateProtocol(*Protocol, *Registration, **Interface)
            37 => {
                let g = bytes_at(a, 16);
                let gop = st(|s| s.gop);
                if g == guid(GOP_GUID) && gop != 0 {
                    w64(c, gop as u64);
                    0
                } else {
                    NOT_FOUND as usize
                }
            }
            // ConIn.ReadKeyStroke(This, *Key)
            50 => {
                let (first, key) = st(|s| {
                    let first = s.not_ready_first;
                    s.not_ready_first = false;
                    (first, if first { None } else { s.keys.pop_front() })
                });
                if first {
                    return NOT_READY as usize;
                }
                match key {
                    Some((scan, ch)) => {
                        (b as *mut u16).write_unaligned(scan);
                        (b as *mut u16).add(1).write_unaligned(ch);
                        0
                    }
                    None => NOT_READY as usize,
                }
            }
            // GraphicsOutput.SetMode(This, ModeNumber)
            51 => {
                st(|s| s.mode_set.push(b));
                0
            }
            // RuntimeServices.GetTime(*Time, *Capabilities)
            52 => {
                let t = a;
                (t as *mut u16).write_unaligned(2026);
                let day = [12u8, 16, 10, 30, 15, 0];
                for (i, v) in day.iter().enumerate() {
                    *((t + 2 + i) as *mut u8) = *v;
                }
                w32(t + 8, 5);
                (( t + 12) as *mut i16).write_unaligned(-180);
                *((t + 14) as *mut u8) = 1;
                0
            }
            // RuntimeServices.ResetSystem(ResetType, ResetStatus, DataSize, *ResetData): the fake returns
            53 => {
                st(|s| s.resets.push((a, b)));
                0
            }
            // GraphicsOutput.QueryMode(This, ModeNumber, *SizeOfInfo, **Info)
            54 => {
                let mode = st(|s| s.modes.get(b).copied());
                match mode {
                    None => INVALID_PARAMETER as usize,
                    Some(m) => {
                        st(|s| s.queries.push(b));
                        let info = words(5);
                        let at = info.as_ptr() as usize;
                        std::mem::forget(info);
                        // Version, HorizontalResolution, VerticalResolution, PixelFormat, the four masks, PixelsPerScanLine.
                        for (k, v) in [0, m[0], m[1], m[3], m[4], m[5], m[6], 0, m[2]].iter().enumerate() {
                            w32(at + 4 * k, *v);
                        }
                        w64(c, 36);
                        w64(d, at as u64);
                        0
                    }
                }
            }
            // GraphicsOutput.Blt(This, BltBuffer, BltOperation, SrcX, SrcY, DstX, DstY, Width, Height, Delta)
            55 => {
                st(|s| s.blts.push([b, c, d, e, f, g, h, i, j]));
                blt(b, c, d, e, f, g, h, i, j)
            }
            // File.Open(This, **NewHandle, *FileName, OpenMode, Attributes)
            56 => {
                let name = utf16_at(c);
                let (dir, mode) = (a, d as u64);
                let res = st(|s| {
                    let base = s.open.get(&dir).map(|o| o.0.clone()).unwrap_or_default();
                    let norm = name.replace('\\', "/");
                    let full = if norm.starts_with('/') { norm.trim_matches('/').to_string() } else if base.is_empty() { norm.trim_matches('/').to_string() } else { format!("{base}/{}", norm.trim_matches('/')) };
                    s.fs_log.push(format!("open {} {} mode {}", if base.is_empty() { "root" } else { &base }, full, mode));
                    let is_dir = full.is_empty() || s.files.keys().any(|k| k.starts_with(&format!("{full}/")));
                    if !is_dir && !s.files.contains_key(&full) {
                        if mode & (1 << 63) != 0 {
                            s.files.insert(full.clone(), vec![]);
                        } else {
                            return Err(NOT_FOUND as usize);
                        }
                    }
                    Ok((full, mode & 2 != 0))
                });
                match res {
                    Err(e) => e,
                    Ok((full, write)) => {
                        let h = make_file();
                        st(|s| s.open.insert(h, (full, 0, write)));
                        w64(b, h as u64);
                        0
                    }
                }
            }
            // File.Close(This)
            57 => {
                st(|s| {
                    let p = s.open.remove(&a).map(|o| o.0).unwrap_or_default();
                    s.fs_log.push(format!("close {p}"));
                });
                0
            }
            // File.Read(This, *BufferSize, *Buffer)
            58 => {
                let want = r64(b) as usize;
                let got = st(|s| {
                    let (path, pos, _) = s.open.get(&a).cloned().unwrap();
                    let data = s.files.get(&path).cloned().unwrap_or_default();
                    let n = want.min(data.len().saturating_sub(pos));
                    std::ptr::copy_nonoverlapping(data[pos.min(data.len())..].as_ptr(), c as *mut u8, n);
                    s.open.get_mut(&a).unwrap().1 = pos + n;
                    s.fs_log.push(format!("read {path} {want} -> {n}"));
                    n
                });
                w64(b, got as u64);
                0
            }
            // File.Write(This, *BufferSize, *Buffer)
            59 => {
                let want = r64(b) as usize;
                let res = st(|s| {
                    let (path, pos, write) = s.open.get(&a).cloned().unwrap();
                    s.fs_log.push(format!("write {path} {want}"));
                    if !write {
                        return Err(ACCESS_DENIED as usize);
                    }
                    let data = s.files.get_mut(&path).unwrap();
                    if data.len() < pos + want {
                        data.resize(pos + want, 0);
                    }
                    std::ptr::copy_nonoverlapping(c as *const u8, data[pos..].as_mut_ptr(), want);
                    s.open.get_mut(&a).unwrap().1 = pos + want;
                    Ok(())
                });
                match res {
                    Ok(()) => 0,
                    Err(e) => e,
                }
            }
            // File.GetPosition(This, *Position)
            60 => {
                let pos = st(|s| s.open.get(&a).unwrap().1);
                w64(b, pos as u64);
                0
            }
            // File.SetPosition(This, Position): all ones is the end of the file
            61 => {
                st(|s| {
                    let path = s.open.get(&a).unwrap().0.clone();
                    let len = s.files.get(&path).map(|d| d.len()).unwrap_or(0);
                    s.open.get_mut(&a).unwrap().1 = if b == usize::MAX { len } else { b };
                    s.fs_log.push(format!("seek {path} {}", if b == usize::MAX { "end".to_string() } else { b.to_string() }));
                });
                0
            }
            // File.GetInfo(This, *InformationType, *BufferSize, *Buffer)
            62 => {
                if bytes_at(b, 16) != guid(FILE_INFO_GUID) {
                    return UNSUPPORTED as usize;
                }
                let (path, len, dir) = st(|s| {
                    let path = s.open.get(&a).unwrap().0.clone();
                    let dir = path.is_empty() || s.files.keys().any(|k| k.starts_with(&format!("{path}/")));
                    let len = s.files.get(&path).map(|d| d.len()).unwrap_or(0);
                    (path, len, dir)
                });
                let leaf = path.rsplit('/').next().unwrap_or("").to_string();
                let units: Vec<u16> = leaf.encode_utf16().chain(std::iter::once(0)).collect();
                let need = 80 + 2 * units.len();
                let have = r64(c) as usize;
                w64(c, need as u64);
                if have < need {
                    return BUFFER_TOO_SMALL as usize;
                }
                w64(d, need as u64);
                w64(d + 8, len as u64);
                w64(d + 16, len.div_ceil(512) as u64 * 512);
                for k in 24..72 {
                    *((d + k) as *mut u8) = 0;
                }
                w64(d + 72, if dir { 0x10 } else { 0x20 });
                for (k, u) in units.iter().enumerate() {
                    ((d + 80 + 2 * k) as *mut u16).write_unaligned(*u);
                }
                0
            }
            // SimpleFileSystem.OpenVolume(This, **Root)
            63 => {
                let h = make_file();
                st(|s| {
                    s.open.insert(h, (String::new(), 0, true));
                    s.fs_log.push("open_volume".to_string());
                });
                w64(b, h as u64);
                0
            }
            // RuntimeServices.GetVariable(*VariableName, *VendorGuid, *Attributes, *DataSize, *Data)
            64 => {
                let key = (utf16_at(a), <[u8; 16]>::try_from(bytes_at(b, 16)).unwrap());
                let have = r64(d) as usize;
                st(|s| s.var_gets.push((key.0.clone(), have, e)));
                match st(|s| s.vars.get(&key).cloned()) {
                    None => NOT_FOUND as usize,
                    Some((attr, data)) => {
                        w64(d, data.len() as u64);
                        if have < data.len() {
                            return BUFFER_TOO_SMALL as usize;
                        }
                        w32(c, attr);
                        std::ptr::copy_nonoverlapping(data.as_ptr(), e as *mut u8, data.len());
                        0
                    }
                }
            }
            // RuntimeServices.SetVariable(*VariableName, *VendorGuid, Attributes, DataSize, *Data)
            65 => {
                let key = (utf16_at(a), <[u8; 16]>::try_from(bytes_at(b, 16)).unwrap());
                let data = bytes_at(e, d);
                st(|s| {
                    if d == 0 {
                        if s.vars.remove(&key).is_none() {
                            return NOT_FOUND as usize;
                        }
                    } else {
                        s.vars.insert(key, (c as u32, data));
                    }
                    0
                })
            }
            // RuntimeServices.SetVirtualAddressMap(MemoryMapSize, DescriptorSize, DescriptorVersion, *VirtualMap)
            66 => {
                let n = a / b.max(1);
                let descs: Vec<[u64; 5]> = (0..n)
                    .map(|k| {
                        let at = d + k * b;
                        [(r64(at) & 0xFFFF_FFFF), r64(at + 8), r64(at + 16), r64(at + 24), r64(at + 32)]
                    })
                    .collect();
                st(|s| s.vams.push((a, b, c, descs)));
                0
            }
            _ => 0,
        }
    }
}

/// The text of the NUL-terminated UTF-16 string at `p`.
unsafe fn utf16_at(p: usize) -> String {
    let mut units = vec![];
    let mut k = 0;
    loop {
        let u = unsafe { ((p + 2 * k) as *const u16).read_unaligned() };
        if u == 0 {
            break;
        }
        units.push(u);
        k += 1;
    }
    String::from_utf16(&units).unwrap()
}

/// The interface of a new `EFI_FILE_PROTOCOL` of the fake (the entries 56 to 62 of the stubs), at an address that is the handle.
fn make_file() -> usize {
    let all = stubs();
    let mut t = words(11);
    t[0] = 0x0001_0000;
    for (k, id) in [56usize, 57, 0, 58, 59, 60, 61, 62].iter().enumerate() {
        if *id != 0 {
            t[1 + k] = stub_of(*id, &all) as u64;
        }
    }
    let at = t.as_ptr() as usize;
    std::mem::forget(t);
    at
}

/// The fake graphics device's `Blt`: the screen is 0x00RRGGBB words (blue in the low byte, as the Blt pixel is); a rectangle outside it is `INVALID_PARAMETER`.
unsafe fn blt(buf: usize, op: usize, sx: usize, sy: usize, dx: usize, dy: usize, w: usize, h: usize, delta: usize) -> usize {
    let (fb, sw, sh, stride) = st(|s| s.screen);
    if fb == 0 || w == 0 || h == 0 {
        return INVALID_PARAMETER as usize;
    }
    let scr = |x: usize, y: usize| (fb + 4 * (y * stride + x)) as *mut u32;
    let row = if delta == 0 { w * 4 } else { delta };
    unsafe {
        match op {
            0 => {
                if dx + w > sw || dy + h > sh {
                    return INVALID_PARAMETER as usize;
                }
                let px = (buf as *const u32).read_unaligned();
                for y in 0..h {
                    for x in 0..w {
                        scr(dx + x, dy + y).write(px);
                    }
                }
            }
            1 => {
                if sx + w > sw || sy + h > sh {
                    return INVALID_PARAMETER as usize;
                }
                for y in 0..h {
                    for x in 0..w {
                        ((buf + y * row + 4 * x) as *mut u32).write_unaligned(scr(sx + x, sy + y).read());
                    }
                }
            }
            2 => {
                if dx + w > sw || dy + h > sh {
                    return INVALID_PARAMETER as usize;
                }
                for y in 0..h {
                    for x in 0..w {
                        scr(dx + x, dy + y).write(((buf + (sy + y) * row + 4 * (sx + x)) as *const u32).read_unaligned());
                    }
                }
            }
            3 => {
                if sx + w > sw || sy + h > sh || dx + w > sw || dy + h > sh {
                    return INVALID_PARAMETER as usize;
                }
                let mut tmp = vec![];
                for y in 0..h {
                    for x in 0..w {
                        tmp.push(scr(sx + x, sy + y).read());
                    }
                }
                for y in 0..h {
                    for x in 0..w {
                        scr(dx + x, dy + y).write(tmp[y * w + x]);
                    }
                }
            }
            _ => return INVALID_PARAMETER as usize,
        }
    }
    0
}

/// Every call goes through here: the slot is in r10 (put there by the stub), the stack must be 16-aligned before the call (rsp % 16 == 8 now).
#[unsafe(naked)]
unsafe extern "win64" fn service_common() {
    naked_asm!(
        "mov qword ptr [rip + {slot}], r10",
        "mov rax, rsp",
        "and eax, 15",
        "cmp eax, 8",
        "je 2f",
        "lock inc qword ptr [rip + {bad}]",
        "2:",
        "jmp {real}",
        slot = sym CUR_SLOT,
        bad = sym MISALIGNED,
        real = sym service,
    );
}

macro_rules! stub {
    ($n:literal) => {{
        #[unsafe(naked)]
        unsafe extern "win64" fn s() {
            naked_asm!("mov r10d, {n}", "jmp {c}", n = const $n, c = sym service_common);
        }
        s as unsafe extern "win64" fn() as usize
    }};
}

/// The entry points of the fake: 0 to 43 are the slots of `EFI_BOOT_SERVICES` in order (offset 24 + 8 * slot), 50 `ConIn.ReadKeyStroke`, 51 `GOP.SetMode`, 52
/// `GetTime`, 53 `ResetSystem`, 54 `GOP.QueryMode`, 55 `GOP.Blt`, 56 to 62 `File.Open Close Read Write GetPosition SetPosition GetInfo`, 63 `SimpleFileSystem.OpenVolume`,
/// 64 `GetVariable`, 65 `SetVariable`, 66 `SetVirtualAddressMap`.
fn stubs() -> Vec<usize> {
    vec![
        stub!(0),
        stub!(1),
        stub!(2),
        stub!(3),
        stub!(4),
        stub!(5),
        stub!(6),
        stub!(7),
        stub!(8),
        stub!(9),
        stub!(10),
        stub!(11),
        stub!(12),
        stub!(13),
        stub!(14),
        stub!(15),
        stub!(16),
        stub!(17),
        stub!(18),
        stub!(19),
        stub!(20),
        stub!(21),
        stub!(22),
        stub!(23),
        stub!(24),
        stub!(25),
        stub!(26),
        stub!(27),
        stub!(28),
        stub!(29),
        stub!(30),
        stub!(31),
        stub!(32),
        stub!(33),
        stub!(34),
        stub!(35),
        stub!(36),
        stub!(37),
        stub!(38),
        stub!(39),
        stub!(40),
        stub!(41),
        stub!(42),
        stub!(43),
        stub!(50),
        stub!(51),
        stub!(52),
        stub!(53),
        stub!(54),
        stub!(55),
        stub!(56),
        stub!(57),
        stub!(58),
        stub!(59),
        stub!(60),
        stub!(61),
        stub!(62),
        stub!(63),
        stub!(64),
        stub!(65),
        stub!(66)
    ]
}

fn stub_of(id: usize, all: &[usize]) -> usize {
    if id < 44 { all[id] } else { all[44 + id - 50] }
}

/// What a test sets up.
struct Setup {
    state: State,
    /// The framebuffer: width, height, pixels per line, pixel format (0 RGBX, 1 BGRX, 3 BLT only); none for a machine without graphics.
    fb: Option<(u32, u32, u32, u32)>,
    /// Configuration tables: (guid, vendor table).
    config: Vec<([u8; 16], u64)>,
    /// The color masks of the mode (red, green, blue): the RGBX ones unless a test sets a bit-mask format.
    fb_masks: (u32, u32, u32),
}

impl Setup {
    fn new() -> Setup {
        let mut state = State::default();
        state.alloc_limit = usize::MAX;
        // A small memory map in the descriptors' own layout (EFI_MEMORY_DESCRIPTOR, 7.2): type, physical start, virtual start, pages, attributes.
        state.map = vec![[3, 0x0, 0, 160, 0xF], [7, 0x100000, 0, 4096, 0xF], [2, 0x2000000, 0, 64, 0xF], [9, 0x3000000, 0, 8, 0xF], [11, 0xFEC00000, 0, 1, 1]];
        Setup { state, fb: None, config: vec![], fb_masks: (0xFF, 0xFF00, 0xFF0000) }
    }
}

/// The tables the fake firmware owns for one run.
struct Machine {
    _keep: Vec<Box<[u64]>>,
    fb: Vec<u32>,
    system_table: usize,
}

fn words(n: usize) -> Box<[u64]> {
    vec![0u64; n].into_boxed_slice()
}

fn build_machine(setup: &mut Setup) -> Machine {
    let all = stubs();
    let mut keep: Vec<Box<[u64]>> = vec![];
    let place = |b: Box<[u64]>, keep: &mut Vec<Box<[u64]>>| -> usize {
        let p = b.as_ptr() as usize;
        keep.push(b);
        p
    };
    // EFI_BOOT_SERVICES (4.4): the header (24 bytes), then 44 entries.
    let mut bs = words(48);
    bs[0] = 0x56524553544f4f42;
    bs[1] = 0x0002_000A | (376u64 << 32);
    for k in 0..44 {
        bs[3 + k] = stub_of(k, &all) as u64;
    }
    let bs_at = place(bs, &mut keep);
    // EFI_RUNTIME_SERVICES (4.5): 24 + 14 * 8 = 136 bytes.
    let mut rt = words(20);
    rt[0] = 0x56524553544e5552;
    rt[3] = stub_of(52, &all) as u64;
    rt[3 + 4] = stub_of(66, &all) as u64;
    rt[3 + 6] = stub_of(64, &all) as u64;
    rt[3 + 8] = stub_of(65, &all) as u64;
    rt[3 + 10] = stub_of(53, &all) as u64;
    let rt_at = place(rt, &mut keep);
    // Text input: Reset, ReadKeyStroke, WaitForKey.
    let mut conin = words(4);
    conin[1] = stub_of(50, &all) as u64;
    conin[2] = 0xE0E0_0001;
    let conin_at = place(conin, &mut keep);
    setup.state.wait_for_key = 0xE0E0_0001;
    // Text output (the console of the existing tests).
    let mut conout = words(10);
    conout[1] = output_string_stub as *const () as usize as u64;
    let conout_at = place(conout, &mut keep);
    CONOUT_AT.store(conout_at, Ordering::SeqCst);
    let mut stderr = words(10);
    stderr[1] = output_string_stub as *const () as usize as u64;
    let stderr_at = place(stderr, &mut keep);
    STDERR_AT.store(stderr_at, Ordering::SeqCst);
    // Configuration tables (4.6): 24 bytes each.
    let mut cfg = words(3 * setup.config.len().max(1));
    for (i, (g, v)) in setup.config.iter().enumerate() {
        cfg[3 * i] = u64::from_le_bytes(g[..8].try_into().unwrap());
        cfg[3 * i + 1] = u64::from_le_bytes(g[8..].try_into().unwrap());
        cfg[3 * i + 2] = *v;
    }
    let cfg_at = place(cfg, &mut keep);
    // The loaded image protocol (9.1): the system table pointer at 16, the image base at 64 and size at 72.
    let mut li = words(12);
    // DeviceHandle (offset 24): the handle that has the Simple File System Protocol.
    li[3] = 0xD0D0;
    let li_at = place(li, &mut keep);
    setup.state.loaded_image = li_at;
    // The Simple File System Protocol (13.4): the revision and `OpenVolume`.
    let mut sfs = words(2);
    sfs[0] = 0x0001_0000;
    sfs[1] = stub_of(63, &all) as u64;
    setup.state.sfs = place(sfs, &mut keep);
    // The Graphics Output Protocol (12.9).
    let mut fb: Vec<u32> = vec![];
    if let Some((w, h, stride, fmt)) = setup.fb {
        fb = vec![0u32; (stride * h) as usize];
        let mut gop = words(4);
        gop[0] = stub_of(54, &all) as u64;
        gop[1] = stub_of(51, &all) as u64;
        gop[2] = stub_of(55, &all) as u64;
        let mut mode = words(6);
        let mut info = words(5);
        // EFI_GRAPHICS_OUTPUT_MODE_INFORMATION: Version, HorizontalResolution, VerticalResolution, PixelFormat, PixelInformation (4 masks), PixelsPerScanLine.
        let ib = unsafe { std::slice::from_raw_parts_mut(info.as_mut_ptr() as *mut u32, 10) };
        ib[0] = 0;
        ib[1] = w;
        ib[2] = h;
        ib[3] = fmt;
        ib[4] = setup.fb_masks.0;
        ib[5] = setup.fb_masks.1;
        ib[6] = setup.fb_masks.2;
        ib[7] = 0;
        ib[8] = stride;
        let info_at = place(info, &mut keep);
        // EFI_GRAPHICS_OUTPUT_PROTOCOL_MODE: MaxMode 3, Mode 1, Info, SizeOfInfo 36, FrameBufferBase, FrameBufferSize.
        let mb = unsafe { std::slice::from_raw_parts_mut(mode.as_mut_ptr() as *mut u32, 2) };
        mb[0] = 3;
        mb[1] = 1;
        mode[1] = info_at as u64;
        mode[2] = 36;
        mode[3] = fb.as_ptr() as u64;
        mode[4] = (fb.len() * 4) as u64;
        let gop_mode_at = place(mode, &mut keep);
        gop[3] = gop_mode_at as u64;
        setup.state.gop = place(gop, &mut keep);
        setup.state.screen = (fb.as_ptr() as usize, w as usize, h as usize, stride as usize);
        // QueryMode: mode 1 is the one set; the others are what a firmware might also offer.
        setup.state.modes = vec![[640, 480, 640, 1, 0xFF, 0xFF00, 0xFF0000], [w, h, stride, fmt, setup.fb_masks.0, setup.fb_masks.1, setup.fb_masks.2], [800, 600, 800, 0, 0xFF, 0xFF00, 0xFF0000]];
    }
    // EFI_SYSTEM_TABLE (4.3).
    let mut sys = words(16);
    sys[0] = 0x5453595320494249;
    sys[1] = 0x0002_000A | (120u64 << 32);
    let vendor: Vec<u16> = "FakeFW\0".encode_utf16().collect();
    let vendor_at = vendor.as_ptr() as u64;
    std::mem::forget(vendor);
    sys[3] = vendor_at;
    sys[4] = 0x0001_0002;
    sys[5] = 0xC1C1;
    sys[6] = conin_at as u64;
    sys[7] = 0xC0C0;
    sys[8] = conout_at as u64;
    sys[9] = 0xEEEE;
    sys[10] = stderr_at as u64;
    sys[11] = rt_at as u64;
    sys[12] = bs_at as u64;
    sys[13] = setup.config.len() as u64;
    sys[14] = cfg_at as u64;
    let system_table = place(sys, &mut keep);
    // The loaded image knows the system table.
    unsafe { w64(li_at + 16, system_table as u64) };
    unsafe { w64(li_at + 64, 0x7000_0000) };
    unsafe { w64(li_at + 72, 0x20000) };
    Machine { _keep: keep, fb, system_table }
}

/// What a run gave back.
struct Run {
    status: u64,
    out: String,
    err: String,
    state: State,
    fb: Vec<u32>,
}

fn boot_with(src: &str, mut setup: Setup) -> Run {
    let img = build(src);
    boot_image(&img, &mut setup)
}

fn boot_image(img: &[u8], setup: &mut Setup) -> Run {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    CONOUT.lock().unwrap().clear();
    STDERR.lock().unwrap().clear();
    CALLS.lock().unwrap().clear();
    MISALIGNED.store(0, Ordering::SeqCst);
    EXITED.store(0, Ordering::SeqCst);
    CONSOLE_AFTER_EXIT.store(0, Ordering::SeqCst);
    let mut machine = build_machine(setup);
    // The state the machine builder filled in (addresses) is the one the stubs see.
    let filled = std::mem::take(&mut setup.state);
    *ST.lock().unwrap_or_else(|e| e.into_inner()) = Some(filled);
    let (mapped, entry) = load(img);
    let kept = unsafe { call_efi(mapped.mem as usize + entry, 0xABCD, machine.system_table) };
    assert_eq!(kept.gpr, GPR_SENTINELS, "a register the firmware expects back was changed");
    for (k, lanes) in kept.xmm.iter().enumerate() {
        let n = (k + 6) as u64;
        assert_eq!(*lanes, [0x00AA_0000_0000_0000 + n, 0x0F0F_0000_0000_0000 + n], "xmm{} was changed", k + 6);
    }
    assert_eq!(MISALIGNED.load(Ordering::SeqCst), 0, "a firmware function was called with a stack that is not 16-aligned before the call");
    assert_eq!(CONSOLE_AFTER_EXIT.load(Ordering::SeqCst), 0, "the console was called after ExitBootServices");
    let text = |v: &Mutex<Vec<u16>>| String::from_utf16(&v.lock().unwrap()).expect("the console text is not valid UTF-16");
    let (o, e) = (text(&CONOUT), text(&STDERR));
    drop(mapped);
    let state = ST.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap();
    Run { status: kept.status, out: norm(&o), err: norm(&e), state, fb: std::mem::take(&mut machine.fb) }
}

// ---------------------------------------------------------------- the offsets, from the specification
/// (Siqod expression after the variable, byte offset, size, signed): transcribed from the UEFI 2.10 specification.
type Field = (&'static str, usize, usize, bool);

const SYSTEM_TABLE: &[Field] = &[
    ("hdr.signature", 0, 8, false),
    ("hdr.revision", 8, 4, false),
    ("hdr.header_size", 12, 4, false),
    ("hdr.crc32", 16, 4, false),
    ("hdr.reserved", 20, 4, false),
    ("firmware_vendor.addr()", 24, 8, false),
    ("firmware_revision", 32, 4, false),
    ("console_in_handle", 40, 8, false),
    ("con_in", 48, 8, false),
    ("console_out_handle", 56, 8, false),
    ("con_out", 64, 8, false),
    ("standard_error_handle", 72, 8, false),
    ("std_err", 80, 8, false),
    ("runtime_services", 88, 8, false),
    ("boot_services", 96, 8, false),
    ("number_of_table_entries", 104, 8, false),
    ("configuration_table", 112, 8, false),
];
const BOOT_SERVICES: &[Field] = &[
    ("hdr.signature", 0, 8, false),
    ("hdr.revision", 8, 4, false),
    ("raise_tpl.addr()", 24, 8, false),
    ("restore_tpl.addr()", 32, 8, false),
    ("allocate_pages.addr()", 40, 8, false),
    ("free_pages.addr()", 48, 8, false),
    ("get_memory_map.addr()", 56, 8, false),
    ("allocate_pool.addr()", 64, 8, false),
    ("free_pool.addr()", 72, 8, false),
    ("create_event.addr()", 80, 8, false),
    ("set_timer.addr()", 88, 8, false),
    ("wait_for_event.addr()", 96, 8, false),
    ("signal_event.addr()", 104, 8, false),
    ("close_event.addr()", 112, 8, false),
    ("check_event.addr()", 120, 8, false),
    ("install_protocol_interface.addr()", 128, 8, false),
    ("reinstall_protocol_interface.addr()", 136, 8, false),
    ("uninstall_protocol_interface.addr()", 144, 8, false),
    ("handle_protocol.addr()", 152, 8, false),
    ("reserved.addr()", 160, 8, false),
    ("register_protocol_notify.addr()", 168, 8, false),
    ("locate_handle.addr()", 176, 8, false),
    ("locate_device_path.addr()", 184, 8, false),
    ("install_configuration_table.addr()", 192, 8, false),
    ("load_image.addr()", 200, 8, false),
    ("start_image.addr()", 208, 8, false),
    ("exit_image.addr()", 216, 8, false),
    ("unload_image.addr()", 224, 8, false),
    ("exit_boot_services.addr()", 232, 8, false),
    ("get_next_monotonic_count.addr()", 240, 8, false),
    ("stall.addr()", 248, 8, false),
    ("set_watchdog_timer.addr()", 256, 8, false),
    ("connect_controller.addr()", 264, 8, false),
    ("disconnect_controller.addr()", 272, 8, false),
    ("open_protocol.addr()", 280, 8, false),
    ("close_protocol.addr()", 288, 8, false),
    ("open_protocol_information.addr()", 296, 8, false),
    ("protocols_per_handle.addr()", 304, 8, false),
    ("locate_handle_buffer.addr()", 312, 8, false),
    ("locate_protocol.addr()", 320, 8, false),
    ("install_multiple_protocol_interfaces.addr()", 328, 8, false),
    ("uninstall_multiple_protocol_interfaces.addr()", 336, 8, false),
    ("calculate_crc32.addr()", 344, 8, false),
    ("copy_mem.addr()", 352, 8, false),
    ("set_mem.addr()", 360, 8, false),
    ("create_event_ex.addr()", 368, 8, false),
];
const RUNTIME_SERVICES: &[Field] = &[
    ("hdr.signature", 0, 8, false),
    ("get_time.addr()", 24, 8, false),
    ("set_time.addr()", 32, 8, false),
    ("get_wakeup_time.addr()", 40, 8, false),
    ("set_wakeup_time.addr()", 48, 8, false),
    ("set_virtual_address_map.addr()", 56, 8, false),
    ("convert_pointer.addr()", 64, 8, false),
    ("get_variable.addr()", 72, 8, false),
    ("get_next_variable_name.addr()", 80, 8, false),
    ("set_variable.addr()", 88, 8, false),
    ("get_next_high_monotonic_count.addr()", 96, 8, false),
    ("reset_system.addr()", 104, 8, false),
    ("update_capsule.addr()", 112, 8, false),
    ("query_capsule_capabilities.addr()", 120, 8, false),
    ("query_variable_info.addr()", 128, 8, false),
];
const TEXT_INPUT: &[Field] = &[("reset.addr()", 0, 8, false), ("read_key_stroke.addr()", 8, 8, false), ("wait_for_key", 16, 8, false)];
const TEXT_OUTPUT: &[Field] = &[
    ("reset.addr()", 0, 8, false),
    ("output_string.addr()", 8, 8, false),
    ("test_string.addr()", 16, 8, false),
    ("query_mode.addr()", 24, 8, false),
    ("set_mode.addr()", 32, 8, false),
    ("set_attribute.addr()", 40, 8, false),
    ("clear_screen.addr()", 48, 8, false),
    ("set_cursor_position.addr()", 56, 8, false),
    ("enable_cursor.addr()", 64, 8, false),
    ("mode", 72, 8, false),
];
const INPUT_KEY: &[Field] = &[("scan_code", 0, 2, false), ("unicode_char", 2, 2, false)];
const GRAPHICS_OUTPUT: &[Field] = &[("query_mode.addr()", 0, 8, false), ("set_mode.addr()", 8, 8, false), ("blt.addr()", 16, 8, false), ("mode", 24, 8, false)];
const GOP_MODE: &[Field] = &[("max_mode", 0, 4, false), ("mode", 4, 4, false), ("info", 8, 8, false), ("size_of_info", 16, 8, false), ("frame_buffer_base", 24, 8, false), ("frame_buffer_size", 32, 8, false)];
const GOP_INFO: &[Field] = &[
    ("version", 0, 4, false),
    ("horizontal_resolution", 4, 4, false),
    ("vertical_resolution", 8, 4, false),
    ("pixel_format", 12, 4, false),
    ("red_mask", 16, 4, false),
    ("green_mask", 20, 4, false),
    ("blue_mask", 24, 4, false),
    ("reserved_mask", 28, 4, false),
    ("pixels_per_scan_line", 32, 4, false),
];
const LOADED_IMAGE: &[Field] = &[
    ("revision", 0, 4, false),
    ("parent_handle", 8, 8, false),
    ("system_table", 16, 8, false),
    ("device_handle", 24, 8, false),
    ("file_path", 32, 8, false),
    ("reserved", 40, 8, false),
    ("load_options_size", 48, 4, false),
    ("load_options", 56, 8, false),
    ("image_base", 64, 8, false),
    ("image_size", 72, 8, false),
    ("image_code_type", 80, 4, false),
    ("image_data_type", 84, 4, false),
    ("unload.addr()", 88, 8, false),
];
const SIMPLE_FILE_SYSTEM: &[Field] = &[("revision", 0, 8, false), ("open_volume.addr()", 8, 8, false)];
/// EFI_FILE_PROTOCOL (13.5): the revision and the eleven entries of version 1 (`Open` to `Flush`).
const FILE_PROTOCOL: &[Field] = &[
    ("revision", 0, 8, false),
    ("open.addr()", 8, 8, false),
    ("close.addr()", 16, 8, false),
    ("delete.addr()", 24, 8, false),
    ("read.addr()", 32, 8, false),
    ("write.addr()", 40, 8, false),
    ("get_position.addr()", 48, 8, false),
    ("set_position.addr()", 56, 8, false),
    ("get_info.addr()", 64, 8, false),
    ("set_info.addr()", 72, 8, false),
    ("flush.addr()", 80, 8, false),
];
const CONFIGURATION_TABLE: &[Field] = &[("guid_lo", 0, 8, false), ("guid_hi", 8, 8, false), ("vendor_table", 16, 8, false)];
const TIME: &[Field] = &[
    ("year", 0, 2, false),
    ("month", 2, 1, false),
    ("day", 3, 1, false),
    ("hour", 4, 1, false),
    ("minute", 5, 1, false),
    ("second", 6, 1, false),
    ("pad1", 7, 1, false),
    ("nanosecond", 8, 4, false),
    ("time_zone", 12, 2, true),
    ("daylight", 14, 1, false),
    ("pad2", 15, 1, false),
];

/// A block of memory in which every byte is a function of its offset and not repeated: the field a view reads from offset `o` is then known from the offsets alone.
fn pattern_block(len: usize) -> Box<[u8]> {
    (0..len).map(|o| (o as u8).wrapping_mul(37).wrapping_add(11)).collect::<Vec<u8>>().into_boxed_slice()
}

fn expected(block: &[u8], off: usize, size: usize, signed: bool) -> String {
    let mut v: u64 = 0;
    for k in 0..size {
        v |= (block[off + k] as u64) << (8 * k);
    }
    if signed {
        let shift = 64 - 8 * size as u32;
        format!("{}", ((v << shift) as i64) >> shift)
    } else {
        format!("{v}")
    }
}

/// Print every field of the type `ty` (a Siqod type of the module) read through a pointer to a block of the pattern, and compare with the specification's offsets.
fn check_view(ty: &str, fields: &[Field]) {
    let block = pattern_block(512);
    let at = block.as_ptr() as usize;
    let mut src = format!("use std.uefi\nfn main()!unsafe{{\nunsafe{{\nlet p:Ptr[uefi.{ty}]=Ptr.from_addr({at})\nlet v=p.read()\n");
    for (name, _, _, _) in fields {
        src.push_str(&format!("io.print(\"{{v.{name}}}\")\n"));
    }
    src.push_str("}\n}\n");
    let run = boot_with(&src, Setup::new());
    assert_eq!(run.status, 0, "{ty}: {}", run.err);
    let got: Vec<&str> = run.out.lines().collect();
    assert_eq!(got.len(), fields.len(), "{ty}: {}", run.out);
    for (i, (name, off, size, signed)) in fields.iter().enumerate() {
        assert_eq!(got[i], expected(&block, *off, *size, *signed), "{ty}.{name} at offset {off}");
    }
}

#[test]
fn the_views_read_the_offsets_of_the_specification() {
    check_view("SystemTable", SYSTEM_TABLE);
    check_view("BootServices", BOOT_SERVICES);
    check_view("RuntimeServices", RUNTIME_SERVICES);
    check_view("TextInput", TEXT_INPUT);
    check_view("TextOutput", TEXT_OUTPUT);
    check_view("InputKey", INPUT_KEY);
    check_view("GraphicsOutput", GRAPHICS_OUTPUT);
    check_view("GopMode", GOP_MODE);
    check_view("GopInfo", GOP_INFO);
    check_view("LoadedImage", LOADED_IMAGE);
    check_view("SimpleFileSystem", SIMPLE_FILE_SYSTEM);
    check_view("FileProtocol", FILE_PROTOCOL);
    check_view("ConfigurationTable", CONFIGURATION_TABLE);
    check_view("Time", TIME);
}

// ---------------------------------------------------------------- the library against the fake firmware
#[test]
fn the_system_table_and_the_services_are_found_and_called_in_the_convention() {
    let src = "use std.uefi
fn main()!unsafe{
let st=uefi.system_table()
io.print(\"rev {st.hdr.revision} fw {st.firmware_revision} handle {uefi.image_handle()}\")
let bs=uefi.boot_services()
io.print(\"bs {bs.hdr.signature} {bs.stall.addr()>0}\")
let rt=uefi.runtime_services()
io.print(\"rt {rt.hdr.signature}\")
match uefi.stall(1234){
ok(_)=>io.print(\"stalled\")
err(e)=>io.print(\"stall failed {e}\")
}
match uefi.set_watchdog(0){
ok(_)=>io.print(\"watchdog off\")
err(e)=>io.print(\"watchdog failed {e}\")
}
match uefi.get_time(){
ok(t)=>io.print(\"time {t.year}-{t.month}-{t.day} {t.hour}:{t.minute}:{t.second} ns {t.nanosecond} tz {t.time_zone} dst {t.daylight}\")
err(e)=>io.print(\"time failed {e}\")
}
match uefi.loaded_image(){
ok(li)=>io.print(\"image {li.image_base} {li.image_size} {li.system_table==uefi.system_table_address()}\")
err(e)=>io.print(\"image failed {e}\")
}
let r=uefi.reset_system(uefi.RESET_SHUTDOWN,7)
io.print(\"reset returned {r}\")
}
";
    let run = boot_with(src, Setup::new());
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(
        run.out,
        "rev 131082 fw 65538 handle 43981\nbs 6220110259551162178 true\nrt 6220110259551098194\nstalled\nwatchdog off\ntime 2026-12-16 10:30:15 ns 5 tz -180 dst 1\nimage 1879048192 131072 true\nreset returned EFI_SUCCESS\n"
    );
    assert_eq!(run.state.stalls, vec![1234]);
    // SetWatchdogTimer is slot 29: (Timeout 0, WatchdogCode 0, DataSize 0, WatchdogData 0).
    assert!(run.state.calls.iter().any(|(s, a)| *s == 29 && a[0] == 0));
    // HandleProtocol (slot 16) was given the image handle the entry received.
    assert!(run.state.calls.iter().any(|(s, a)| *s == 16 && a[0] == 0xABCD));
    // ResetSystem(ResetType 2, ResetStatus 7).
    assert_eq!(run.state.resets, vec![(2, 7)]);
}

#[test]
fn locate_handles_lists_every_graphics_handle_and_gop_of_reads_one() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.locate_handles(uefi.gop_guid()){
ok(hs)=>{
io.print(\"{hs.len()} handles\")
var i=0
while i<hs.len(){
match uefi.gop_of(hs[i]){
ok(g)=>io.print(\"{hs[i]} {g.fb.width}x{g.fb.height} stride {g.fb.stride}\")
err(e)=>io.print(\"{hs[i]} no gop {e}\")
}
i+=1
}
}
err(e)=>io.print(\"none: {e}\")
}
match uefi.locate_handles(uefi.simple_file_system_guid()){
ok(_)=>io.print(\"a file system?\")
err(e)=>io.print(\"fs: {e}\")
}
match uefi.gop_of(77){
ok(_)=>io.print(\"a gop on 77?\")
err(e)=>io.print(\"77: {e}\")
}
}
";
    let mut setup = Setup::new();
    setup.fb = Some((64, 48, 80, 1));
    setup.state.gop_handles = vec![0x6001, 0x6002];
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(run.out, "2 handles\n24577 64x48 stride 80\n24578 64x48 stride 80\nfs: EFI_NOT_FOUND\n77: EFI_UNSUPPORTED\n");
    // LocateHandleBuffer is slot 36 with SearchType ByProtocol (2) and no search key; the firmware's buffer is returned to the pool.
    let loc: Vec<_> = run.state.calls.iter().filter(|(s, _)| *s == 36).collect();
    assert_eq!(loc.len(), 2);
    assert!(loc.iter().all(|(_, a)| a[0] == 2 && a[2] == 0));
    assert_eq!(run.state.pool_frees.len(), 1, "the handle buffer is freed once");
}

#[test]
fn locate_protocol_finds_the_graphics_output_protocol_by_its_guid() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.locate_protocol(uefi.gop_guid()){
ok(a)=>io.print(\"gop at {a>0}\")
err(e)=>io.print(\"gop failed {e}\")
}
match uefi.locate_protocol(uefi.simple_file_system_guid()){
ok(_)=>io.print(\"a file system?\")
err(e)=>io.print(\"fs: {e}\")
}
let g=uefi.gop_guid()
io.print(\"{g.lo} {g.hi}\")
}
";
    let mut setup = Setup::new();
    setup.fb = Some((64, 48, 80, 1));
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    let want_lo = u64::from_le_bytes(guid(GOP_GUID)[..8].try_into().unwrap());
    let want_hi = u64::from_le_bytes(guid(GOP_GUID)[8..].try_into().unwrap());
    assert_eq!(run.out, format!("gop at true\nfs: EFI_NOT_FOUND\n{want_lo} {want_hi}\n"));
    // LocateProtocol is slot 37: the first argument points at the 16 bytes of the GUID, the registration is NULL.
    assert!(run.state.calls.iter().filter(|(s, _)| *s == 37).all(|(_, a)| a[1] == 0));
    assert_eq!(run.state.calls.iter().filter(|(s, _)| *s == 37).count(), 2);
}

#[test]
fn the_memory_map_is_read_with_the_firmware_s_descriptor_size_and_retried_when_it_grows() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.get_memory_map(){
ok(m)=>{
io.print(\"n {m.len()} dsz {m.desc_size} ver {m.desc_version} size {m.size}\")
for e in m.entries(){
io.print(\"{e.kind} {e.phys_start} {e.virt_start} {e.num_pages} {e.attr} {uefi.memory_type_name(e.kind.to[Int]())}\")
}
let b=m.bytes()
io.print(\"bytes {b.len()} {b[8]} {b[48+8+2]} {b[b.len()-1]}\")
}
err(e)=>io.print(\"map failed {e}\")
}
}
";
    let mut setup = Setup::new();
    setup.state.grow_after_query = 20;
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    let lines: Vec<&str> = run.out.lines().collect();
    // The map grew by 20 entries after the size query: the first buffer was too small, and the second try read the final map.
    assert_eq!(lines[0], "n 25 dsz 48 ver 1 size 1200");
    assert_eq!(lines[1], "3 0 0 160 15 BOOT_SERVICES_CODE");
    assert_eq!(lines[2], "7 1048576 0 4096 15 CONVENTIONAL");
    assert_eq!(lines[5], "11 4273995776 0 1 1 MMIO");
    assert_eq!(lines[6], "7 4273999872 0 1 15 CONVENTIONAL");
    assert_eq!(lines.len(), 1 + 25 + 1);
    // Descriptor 1 starts at byte 48: its physical start 0x100000 has the byte 0x10 at +10 (bytes 8 + 2 of the record).
    assert_eq!(lines[26], "bytes 1200 0 16 0");
    let maps = run.state.calls.iter().filter(|(s, _)| *s == 4).count();
    assert_eq!(maps, 3, "the size query, the buffer that was too small, the buffer that was enough");
}

#[test]
fn allocate_pages_and_free_pages_pass_the_arguments_of_the_specification() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.allocate_pages(3,uefi.LOADER_DATA){
ok(a)=>{
io.print(\"got {a>0} {a%4096}\")
match uefi.free_pages(a,3){
ok(_)=>io.print(\"freed\")
err(e)=>io.print(\"free failed {e}\")
}
}
err(e)=>io.print(\"alloc failed {e}\")
}
match uefi.allocate_pages_below(0xFFFFFFFF,1,uefi.BOOT_SERVICES_DATA){
ok(_)=>io.print(\"below ok\")
err(e)=>io.print(\"below failed {e}\")
}
match uefi.allocate_pages_at(0x12340000,2,uefi.LOADER_CODE){
ok(a)=>io.print(\"at {a>0}\")
err(e)=>io.print(\"at failed {e}\")
}
}
";
    let run = boot_with(src, Setup::new());
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(run.out, "got true 0\nfreed\nbelow ok\nat true\n");
    // AllocatePages(Type, MemoryType, Pages, *Memory): AllocateAnyPages 0 / AllocateMaxAddress 1 / AllocateAddress 2, then the memory type.
    let calls: Vec<_> = run.state.calls.iter().filter(|(s, _)| *s == 2).map(|(_, a)| (a[0], a[1], a[2])).collect();
    assert_eq!(calls, vec![(0, 2, 3), (1, 4, 1), (2, 1, 2)]);
    assert_eq!(run.state.frees.len(), 1);
    assert_eq!(run.state.frees[0].1, 3);
}

#[test]
fn the_acpi_pointer_comes_from_the_configuration_tables() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.acpi_rsdp(){
some(a)=>io.print(\"rsdp {a}\")
none=>io.print(\"no rsdp\")
}
let other=uefi.guid(\"00000000-0000-0000-0000-000000000001\")
match uefi.config_table(other){
some(a)=>io.print(\"other {a}\")
none=>io.print(\"no other\")
}
}
";
    let mut both = Setup::new();
    both.config = vec![(guid("00000000-0000-0000-0000-000000000001"), 0x111), (guid(ACPI10_GUID), 0x1000), (guid(ACPI20_GUID), 0x2000)];
    let run = boot_with(src, both);
    assert_eq!(run.out, "rsdp 8192\nother 273\n");
    let mut old = Setup::new();
    old.config = vec![(guid(ACPI10_GUID), 0x1000)];
    let run = boot_with(src, old);
    assert_eq!(run.out, "rsdp 4096\nno other\n");
    let none = boot_with(src, Setup::new());
    assert_eq!(none.out, "no rsdp\nno other\n");
}

#[test]
fn keys_are_read_and_waited_for() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.read_key(){
ok(k)=>match k{
some(x)=>io.print(\"early {x.unicode}\")
none=>io.print(\"no key yet\")
}
err(e)=>io.print(\"read failed {e}\")
}
match uefi.wait_for_key(){
ok(k)=>io.print(\"key scan {k.scan_code} char {k.unicode}\")
err(e)=>io.print(\"wait failed {e}\")
}
match uefi.wait_for_key(){
ok(k)=>io.print(\"key scan {k.scan_code} char {k.unicode}\")
err(e)=>io.print(\"wait failed {e}\")
}
}
";
    let mut setup = Setup::new();
    setup.state.not_ready_first = true;
    setup.state.keys = VecDeque::from(vec![(0, 0x71), (0x17, 0)]);
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(run.out, "no key yet\nkey scan 0 char 113\nkey scan 23 char 0\n");
    // WaitForEvent(1, [ConIn.WaitForKey], &index) once per wait.
    assert_eq!(run.state.waits, vec![(1, 0xE0E0_0001), (1, 0xE0E0_0001)]);
}

#[test]
fn the_framebuffer_is_drawn_and_read_back_in_both_pixel_orders() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.gop(){
ok(g)=>{
let fb=g.fb
io.print(\"mode {g.mode}/{g.max_mode} {fb.width}x{fb.height} stride {fb.stride} format {fb.format} size {fb.size} linear {fb.linear()}\")
fb.fill(0x112233)
fb.fill_rect(10,10,20,5,0xFF0000)
fb.fill_rect(-5,-5,10,10,0x0000FF)
fb.fill_rect(60,44,100,100,0x00FF00)
fb.put_pixel(0,0,0xABCDEF)
fb.put_pixel(99,99,1)
io.print(\"p {fb.pixel(0,0)} {fb.pixel(10,10)} {fb.pixel(29,14)} {fb.pixel(30,15)} {fb.pixel(63,47)} {fb.pixel(64,0)} {fb.pixel(-1,0)}\")
io.print(\"sum {fb.checksum()}\")
match g.set_mode(2){
ok(h)=>io.print(\"set {h.mode}\")
err(e)=>io.print(\"set failed {e}\")
}
}
err(e)=>io.print(\"no gop {e}\")
}
}
";
    for fmt in [1u32, 0] {
        let mut setup = Setup::new();
        setup.fb = Some((64, 48, 80, fmt));
        let run = boot_with(src, setup);
        assert_eq!(run.status, 0, "{}", run.err);
        let (w, h, stride) = (64usize, 48usize, 80usize);
        // The picture the program meant, as 0x00RRGGBB, drawn here by the rules of the drawing calls.
        let mut want = vec![0u32; w * h];
        for p in want.iter_mut() {
            *p = 0x112233;
        }
        let rect = |want: &mut Vec<u32>, x: i32, y: i32, rw: i32, rh: i32, c: u32| {
            for yy in y.max(0)..(y + rh).min(h as i32) {
                for xx in x.max(0)..(x + rw).min(w as i32) {
                    want[yy as usize * w + xx as usize] = c;
                }
            }
        };
        rect(&mut want, 10, 10, 20, 5, 0xFF0000);
        rect(&mut want, -5, -5, 10, 10, 0x0000FF);
        rect(&mut want, 60, 44, 100, 100, 0x00FF00);
        want[0] = 0xABCDEF;
        let sum: u64 = want.iter().map(|c| *c as u64).sum();
        let lines: Vec<&str> = run.out.lines().collect();
        assert_eq!(lines[0], format!("mode 1/3 64x48 stride 80 format {fmt} size {} linear true", 80 * 48 * 4));
        assert_eq!(lines[1], format!("p {} {} {} {} {} -1 -1", want[0], want[10 * w + 10], want[14 * w + 29], want[15 * w + 30], want[47 * w + 63]));
        assert_eq!(lines[2], format!("sum {sum}"));
        assert_eq!(lines[3], "set 1");
        // The memory of the framebuffer: a pixel is 32 bits, byte order by the format (BGRX: 0x00RRGGBB as is; RGBX: red in the lowest byte), `stride` pixels a line,
        // and the padding of a line (pixels 64 to 79) never written.
        for y in 0..h {
            for x in 0..stride {
                let got = run.fb[y * stride + x];
                if x >= w {
                    assert_eq!(got, 0, "padding at {x},{y}");
                } else {
                    let c = want[y * w + x];
                    let native = if fmt == 1 { c } else { ((c & 0xFF) << 16) | (c & 0xFF00) | (c >> 16) };
                    assert_eq!(got, native, "pixel {x},{y} format {fmt}");
                }
            }
        }
        // SetMode(This, 2) was called.
        assert_eq!(run.state.mode_set, vec![2]);
    }
}

#[test]
fn a_machine_without_graphics_or_with_a_blt_only_mode_is_reported() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.gop(){
ok(g)=>{
g.fb.put_pixel(1,1,0xFFFFFF)
io.print(\"blt only: linear {g.fb.linear()} pixel {g.fb.pixel(1,1)} sum {g.fb.checksum()}\")
}
err(e)=>io.print(\"no gop: {e}\")
}
}
";
    let run = boot_with(src, Setup::new());
    assert_eq!(run.out, "no gop: EFI_NOT_FOUND\n");
    let mut setup = Setup::new();
    setup.fb = Some((8, 8, 8, 3));
    let run = boot_with(src, setup);
    assert_eq!(run.out, "blt only: linear false pixel -1 sum 0\n");
    assert!(run.fb.iter().all(|p| *p == 0), "nothing is drawn in a mode that has no linear framebuffer");
}

#[test]
fn the_heap_can_come_from_allocate_pages_and_the_default_stays_the_arena_of_the_image() {
    let src = "use std.uefi
@arena(0)
fn main()!unsafe{
// (known before the first allocation, when the heap has no region yet)
let at_the_start=uefi.heap_is_pool()
var xs:List[Int]=[]
for i in 0..1000{
xs.push(i)
}
io.print(\"at the start {at_the_start}\")
io.print(\"sum {xs.sum()} pool {uefi.heap_is_pool()} regions {uefi.heap_regions().len()}\")
let first=uefi.heap_regions()[0]
io.print(\"first {first.1>=1024} {first.0%4096}\")
var big:List[Int]=[]
for i in 0..700000{
big.push(i)
}
io.print(\"big {big.len()} {big[699999]} regions {uefi.heap_regions().len()>1}\")
unsafe{
let p:Ptr[U64]=Ptr.alloc(10000)
var z=0
for i in 0..10000{
if p.offset(i).read()!=0{
z+=1
}
}
io.print(\"nonzero {z}\")
}
}
";
    let img = build(src);
    // No arena in the image: the data section is small.
    let pe = parse(&img);
    assert!(pe.sections[1].1 < (1 << 20), "the image holds an arena of {} bytes", pe.sections[1].1);
    let mut setup = Setup::new();
    let run = boot_image(&img, &mut setup);
    assert_eq!(run.status, 0, "{}", run.err);
    let lines: Vec<&str> = run.out.lines().collect();
    assert_eq!(lines[0], "at the start true");
    assert_eq!(lines[1], "sum 499500 pool true regions 1");
    assert_eq!(lines[2], "first true 0");
    assert_eq!(lines[3], "big 700000 699999 regions true");
    assert_eq!(lines[4], "nonzero 0");
    // AllocatePages(AllocateAnyPages, EfiLoaderData, pages, ..): at least 4 MiB each time, and what the heap took is cleared (the fake fills new pages with 0xAA).
    assert!(run.state.allocs.len() >= 2);
    for (kind, mem, pages, addr) in &run.state.allocs {
        assert_eq!((*kind, *mem), (0, 2));
        assert!(*pages >= 1024);
        let words = unsafe { std::slice::from_raw_parts(*addr as *const u64, pages * 512) };
        assert!(words.iter().all(|w| *w != 0xAAAA_AAAA_AAAA_AAAA), "a page the heap took was not cleared");
    }
    // The default program still has its arena in the image and calls no AllocatePages.
    let plain = build("use std.uefi\nfn main()!unsafe{\nvar xs:List[Int]=[]\nfor i in 0..1000{\nxs.push(i)\n}\nio.print(\"{xs.len()} {uefi.heap_is_pool()} {uefi.heap_regions().len()}\")\n}\n");
    assert!(parse(&plain).sections[1].1 >= 16 << 20);
    let run = boot_image(&plain, &mut Setup::new());
    assert_eq!(run.out, "1000 false 0\n");
    assert!(run.state.allocs.is_empty());
}

#[test]
fn a_heap_from_pages_fails_cleanly_when_the_firmware_refuses() {
    let src = "use std.uefi
@arena(0)
fn main()!unsafe{
var big:List[Int]=[]
for i in 0..2000000{
big.push(i)
}
io.print(\"unreachable {big.len()}\")
}
";
    let mut setup = Setup::new();
    // The first region is given (4 MiB), the next is refused: the heap says `out of memory` and the program ends with the trap's status.
    setup.state.alloc_limit = 1;
    let run = boot_with(src, setup);
    assert_eq!(run.status, ERROR_BIT | 101, "{}", run.err);
    assert!(run.err.starts_with("error: out of memory"), "{:?}", run.err);
    assert_eq!(run.state.allocs.len(), 1);
}

#[test]
fn exit_boot_services_retries_with_a_fresh_key_and_the_program_keeps_what_it_may() {
    let src = "use std.proc
use std.uefi
fn main()!unsafe{
io.print(\"before exit\")
var flags=0
// The text after the exit goes to COM1 (`out` is a ring 0 instruction: tests/uefi_qemu.rs shows that on a machine); in this process there is no serial port, so it is turned off.
uefi.set_serial_after_exit(false)
match uefi.exit_boot_services(){
ok(m)=>{
flags+=1
io.print(\"after the exit nothing is written (serial off)\")
if uefi.exited(){
flags+=2
}
match uefi.allocate_pages(1,uefi.LOADER_DATA){
ok(_)=>{}
err(e)=>{
if e.code==uefi.UNSUPPORTED{
flags+=4
}
}
}
match uefi.stall(10){
ok(_)=>{}
err(e)=>{
if e.code==uefi.UNSUPPORTED{
flags+=8
}
}
}
match uefi.get_time(){
ok(t)=>{
if t.year==2026{
flags+=16
}
}
err(_)=>{}
}
if m.len()==5{
flags+=32
}
if m.bytes().len()==240{
flags+=64
}
match uefi.wait_for_key(){
ok(_)=>{}
err(e)=>{
if e.code==uefi.UNSUPPORTED{
flags+=128
}
}
}
}
err(_)=>{}
}
proc.exit(flags)
}
";
    let mut setup = Setup::new();
    // The first two calls find the map changed: the key the loop took is stale and a new map has to be got each time.
    setup.state.stale_exits = 2;
    let run = boot_with(src, setup);
    assert_eq!(run.status, ERROR_BIT | 255, "{}", run.err);
    assert_eq!(run.out, "before exit\n");
    let exits = &run.state.exits;
    assert_eq!(exits.len(), 3, "{exits:?}");
    assert!(exits.iter().all(|(h, _)| *h == 0xABCD), "ExitBootServices is given the image handle");
    assert!(exits[0].1 < exits[1].1 && exits[1].1 < exits[2].1, "every try uses the key of a map got after the previous failure: {exits:?}");
    // Between the last GetMemoryMap and the successful ExitBootServices nothing else was called: the map key was still good.
    let at = run.state.calls.iter().rposition(|(s, _)| *s == 26).unwrap();
    assert_eq!(run.state.calls[at - 1].0, 4);
    assert!(run.state.after_exit.is_empty(), "boot services were called after ExitBootServices: {:?}", run.state.after_exit);
}

#[test]
fn exit_boot_services_gives_up_after_eight_stale_keys_and_the_console_still_works() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.exit_boot_services(){
ok(_)=>io.print(\"exited\")
err(e)=>io.print(\"not exited: {e} {uefi.exited()}\")
}
io.print(\"still printing\")
}
";
    let mut setup = Setup::new();
    setup.state.stale_exits = 100;
    let run = boot_with(src, setup);
    assert_eq!(run.out, "not exited: EFI_INVALID_PARAMETER false\nstill printing\n");
    assert_eq!(run.state.exits.len(), 8);
}

#[test]
fn boot_info_is_plain_data_in_the_layout_the_kernel_side_parses() {
    let src = "use std.uefi
fn main()!unsafe{
match uefi.boot_info(){
ok(i)=>{
io.print(\"bytes {i.map_bytes.len()} dsz {i.desc_size} ver {i.desc_version} n {i.entries.len()} rsdp {i.rsdp}\")
match i.fb{
some(f)=>io.print(\"fb {f.width}x{f.height} stride {f.stride} fmt {f.format} base {f.base>0}\")
none=>io.print(\"no fb\")
}
var line=\"\"
for k in 0..48{
line=\"{line}{i.map_bytes[48+k]},\"
}
io.print(line)
let e=i.entries[1]
io.print(\"{e.kind} {e.phys_start} {e.num_pages}\")
}
err(e)=>io.print(\"failed {e}\")
}
}
";
    let mut setup = Setup::new();
    setup.fb = Some((32, 16, 32, 0));
    setup.config = vec![(guid(ACPI20_GUID), 0xE0000)];
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    let lines: Vec<&str> = run.out.lines().collect();
    assert_eq!(lines[0], "bytes 240 dsz 48 ver 1 n 5 rsdp 917504");
    assert_eq!(lines[1], "fb 32x16 stride 32 fmt 0 base true");
    // The second record, byte for byte as the firmware wrote it (type 7, padding, phys 0x100000, virt 0, 4096 pages, attribute 0xF, 8 bytes of padding).
    let mut rec: Vec<u8> = vec![];
    rec.extend_from_slice(&7u32.to_le_bytes());
    rec.extend_from_slice(&[0, 0, 0, 0]);
    for v in [0x100000u64, 0, 4096, 0xF, 0xDEADBEEF] {
        rec.extend_from_slice(&v.to_le_bytes());
    }
    let want: String = rec.iter().map(|b| format!("{b},")).collect();
    assert_eq!(lines[2], want);
    assert_eq!(lines[3], "7 1048576 4096");
}

#[test]
fn exit_with_boot_info_returns_the_final_map_and_the_program_keeps_the_framebuffer() {
    let src = "use std.proc
use std.uefi
fn main()!unsafe{
match uefi.exit_with_boot_info(){
ok(i)=>{
match i.fb{
some(f)=>f.fill_rect(0,0,4,4,0x00FF00)
none=>{}
}
proc.exit(if i.entries.len()==5 and i.rsdp==0xE0000 and i.map_bytes.len()==240{77}else{1})
}
err(_)=>proc.exit(2)
}
}
";
    let mut setup = Setup::new();
    setup.fb = Some((16, 8, 16, 1));
    setup.config = vec![(guid(ACPI20_GUID), 0xE0000)];
    setup.state.stale_exits = 1;
    let run = boot_with(src, setup);
    assert_eq!(run.status, ERROR_BIT | 77, "{}", run.err);
    assert_eq!(run.state.exits.len(), 2);
    assert!(run.state.after_exit.is_empty());
    assert_eq!(run.fb[0], 0x00FF00);
    assert_eq!(run.fb[3 * 16 + 3], 0x00FF00);
    assert_eq!(run.fb[4], 0);
}

#[test]
fn the_stack_check_traps_a_deep_recursion_before_it_reaches_the_firmware() {
    let src = "use std.uefi
fn down(n:Int)->Int!unsafe{
if n==0{
uefi.stack_left()
}else{
1+down(n-1)
}
}
fn main()!unsafe{
io.print(\"budget {uefi.stack_budget()} left {uefi.stack_left()>50000} {uefi.stack_left()<=65536}\")
io.print(\"depth 100 leaves {down(100)>50000}\")
uefi.set_stack_budget(16384)
io.print(\"budget {uefi.stack_budget()} left {uefi.stack_left()<=16384} {uefi.stack_left()>8000}\")
uefi.set_stack_budget(100)
io.print(\"budget {uefi.stack_budget()}\")
uefi.set_stack_budget(65536)
io.print(\"now deep\")
io.print(\"{down(10000000)}\")
}
";
    let run = boot_with(src, Setup::new());
    assert_eq!(run.status, ERROR_BIT | 101, "{}", run.err);
    assert_eq!(run.out, "budget 65536 left true true\ndepth 100 leaves true\nbudget 16384 left true true\nbudget 8192\nnow deep\n");
    assert!(run.err.starts_with("error: stack overflow: recursion too deep for the firmware's stack\n"), "{:?}", run.err);
    assert!(run.err.contains("in down"), "{:?}", run.err);
}

/// Uses 512 KiB of this thread's stack page by page. Windows commits a stack one guard page at a time, and a program made for UEFI, where the whole stack is mapped, does not
/// touch the pages of a large frame in order.
#[inline(never)]
fn commit_stack() {
    let mut pages = [0u8; 512 << 10];
    std::hint::black_box(&mut pages);
}

/// A frame larger than what is left of the stack is found before it is taken (that nothing is written under the limit is tested in `freestanding.rs`, the prologue is the same), and
/// the report (its message and its trace go through the firmware's calls) runs on a stack of the image. A frame that fits runs.
#[test]
fn a_frame_larger_than_the_stack_that_is_left_traps_before_it_is_taken() {
    // (every element another number: equal ones are computed once and the frame shrinks to a few values, which would test nothing)
    let arrays: String = (0..30).map(|i| format!("let a{i}: Array[Int, 256] = [{}]\n", (0..256).map(|j| format!("n + {}", i * 256 + j)).collect::<Vec<_>>().join(", "))).collect();
    let sum: Vec<String> = (0..30).map(|i| format!("a{i}[n % 256]")).collect();
    let program = |fits: &str| format!("use std.uefi\nfn wide(n:Int)->Int{{\n{arrays}let r=if n==0{{0}}else{{wide(n-1)}}\nr+{}\n}}\nfn main()!unsafe{{\nlet n=if uefi.stack_pointer()>0{{0}}else{{1}}\n{fits}uefi.set_stack_limit(uefi.stack_pointer()-30000)\nio.print(\"now one\")\nio.print(\"{{wide(n)}}\")\n}}\n", sum.join("+"));
    let traps = |src: &str, out: &str| {
        let run = boot_with(src, Setup::new());
        assert_eq!(run.status, ERROR_BIT | 101, "{}", run.err);
        assert_eq!(run.out, out);
        assert!(run.err.starts_with("error: stack overflow: recursion too deep for the firmware's stack\n  in wide at t.sq:"), "{:?}", run.err);
        assert!(run.err.contains("  in main at t.sq:"), "{:?}", run.err);
    };
    // The refused frame touches nothing, so this one needs no stack that is committed.
    traps(&program(""), "now one\n");
    commit_stack();
    traps(&program("uefi.set_stack_limit(uefi.stack_pointer()-200000)\nio.print(\"{wide(n+1)>0}\")\n"), "true\nnow one\n");
}

/// The C memory of a struct that a call passes by value or gets back has the check of a frame, also when it is larger than what is left, and one that fits runs.
#[test]
fn a_struct_larger_than_the_stack_that_is_left_traps_before_the_call() {
    let head = "use std.uefi\nuse std.x86\n@layout(c)\nstruct Big {\na: Array[U64, 1300]\n}\nextern \"c\" {\n@fnptr\nfn give(f: Ptr[U8], s: Big) -> U64\n@fnptr\nfn get(f: Ptr[U8]) -> Big\n}\n@naked\nfn same() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"mov rax, rcx; ret\")\n}\n}\n";
    commit_stack();
    for call in ["give(Ptr.from_addr(x86.fn_addr(same)), Big { a: Array.fill(7) }) > 0", "get(Ptr.from_addr(x86.fn_addr(same))).a[0] >= 0"] {
        let src = format!("{head}fn once() -> Bool !ring0 !unsafe !ffi {{\nunsafe {{ {call} }}\n}}\nfn main() !ring0 !unsafe !ffi {{\nuefi.set_stack_limit(uefi.stack_pointer() - 60000)\nio.print(\"{{unsafe {{ once() }}}}\")\nuefi.set_stack_limit(uefi.stack_pointer() - 6000)\nio.print(\"{{unsafe {{ once() }}}}\")\n}}\n");
        let run = boot_with(&src, Setup::new());
        assert_eq!((run.status, run.out.as_str()), (ERROR_BIT | 101, "true\n"), "{call}: {}", run.err);
        assert!(run.err.starts_with("error: stack overflow: recursion too deep for the firmware's stack\n") && run.err.contains("  in main at t.sq:"), "{call}: {:?}", run.err);
    }
}

/// A pattern of bytes of `n` that is not periodic in a small number (the sum and the bytes tell a wrong offset or length).
fn pattern(n: usize, mul: usize, add: usize) -> Vec<u8> {
    (0..n).map(|i| ((i * mul + add + i / 251) % 256) as u8).collect()
}

fn log_of(run: &Run) -> Vec<String> {
    run.state.fs_log.clone()
}

#[test]
fn files_of_the_volume_are_opened_read_in_pieces_and_whole_and_written() {
    let src = r#"use std.uefi
fn sum(b:List[U8])->Int{
var s=0
for x in b{
s=s+x.to[Int]()
}
s
}
fn main()!unsafe{
match uefi.open_volume(){
err(e)=>io.print("volume {e}")
ok(root)=>{
match root.info(){
ok(i)=>io.print("root dir {i.is_directory()} name [{i.name}]")
err(e)=>io.print("root info {e}")
}
match root.open("kernel.bin",uefi.OPEN_READ){
err(e)=>io.print("open {e}")
ok(f)=>{
match f.info(){
ok(i)=>io.print("info {i.name} {i.file_size} {i.physical_size} {i.is_directory()} {i.size}")
err(e)=>io.print("info {e}")
}
match f.size(){
ok(n)=>io.print("size {n}")
err(e)=>io.print("size {e}")
}
match f.read(4){
ok(b)=>io.print("first {b}")
err(e)=>io.print("read {e}")
}
match f.position(){
ok(p)=>io.print("pos {p}")
err(e)=>io.print("pos {e}")
}
let _s=f.set_position(3000)
match f.read(100){
ok(b)=>io.print("tail {b.len()} sum {sum(b)}")
err(e)=>io.print("tail {e}")
}
match f.read(5){
ok(b)=>io.print("past the end {b.len()}")
err(e)=>io.print("past {e}")
}
match f.read_all(){
ok(b)=>io.print("all {b.len()} sum {sum(b)}")
err(e)=>io.print("all {e}")
}
match uefi.allocate_pages(1,uefi.LOADER_DATA){
ok(a)=>{
let _p=f.set_position(2)
match f.read_to(a,6){
ok(n)=>io.print("read_to {n} {uefi.read_bytes(a,n)}")
err(e)=>io.print("read_to {e}")
}
}
err(e)=>io.print("pages {e}")
}
match f.write([1]){
ok(_)=>io.print("wrote to a read-only file")
err(e)=>io.print("write {e}")
}
let _c=f.close()
}
}
match root.open("boot/deep/\u{fc}\u{20ac}\u{1d11e}.txt",uefi.OPEN_READ){
ok(f)=>{
match f.info(){
ok(i)=>io.print("name [{i.name}] {i.file_size}")
err(e)=>io.print("name {e}")
}
let _c=f.close()
}
err(e)=>io.print("deep {e}")
}
match root.open("\\boot\\deep",uefi.OPEN_READ){
ok(d)=>{
match d.info(){
ok(i)=>io.print("dir {i.name} {i.is_directory()}")
err(e)=>io.print("dir {e}")
}
let _c=d.close()
}
err(e)=>io.print("dir open {e}")
}
match root.open("missing.bin",uefi.OPEN_READ){
ok(_)=>io.print("found a missing file")
err(e)=>io.print("missing {e}")
}
match root.open("made.txt",uefi.OPEN_CREATE){
ok(w)=>{
match w.write([104,105,33]){
ok(n)=>io.print("wrote {n}")
err(e)=>io.print("write {e}")
}
let _c=w.close()
}
err(e)=>io.print("create {e}")
}
let _r=root.close()
}
}
match uefi.read_file("made.txt"){
ok(b)=>io.print("read_file {b}")
err(e)=>io.print("read_file {e}")
}
match uefi.read_file("nothing"){
ok(_)=>io.print("read a missing file")
err(e)=>io.print("read_file {e}")
}
match uefi.read_file("big.bin"){
ok(b)=>io.print("big {b.len()} sum {sum(b)}")
err(e)=>io.print("big {e}")
}
}
"#;
    let kernel = pattern(3100, 7, 3);
    let big = pattern(3 * 65536 + 1000, 13, 5);
    let sum = |b: &[u8]| b.iter().map(|x| *x as u64).sum::<u64>();
    let mut setup = Setup::new();
    setup.state.files.insert("kernel.bin".into(), kernel.clone());
    setup.state.files.insert("big.bin".into(), big.clone());
    setup.state.files.insert("boot/deep/\u{fc}\u{20ac}\u{1d11e}.txt".into(), b"deep".to_vec());
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    let lines: Vec<&str> = run.out.lines().collect();
    let want = vec![
        "root dir true name []".to_string(),
        format!("info kernel.bin 3100 3584 false {}", 80 + 2 * 11),
        "size 3100".to_string(),
        format!("first {:?}", &kernel[..4]),
        "pos 4".to_string(),
        format!("tail 100 sum {}", sum(&kernel[3000..3100])),
        "past the end 0".to_string(),
        format!("all 3100 sum {}", sum(&kernel)),
        format!("read_to 6 {:?}", &kernel[2..8]),
        "write EFI_ACCESS_DENIED".to_string(),
        "name [\u{fc}\u{20ac}\u{1d11e}.txt] 4".to_string(),
        "dir deep true".to_string(),
        "missing EFI_NOT_FOUND".to_string(),
        "wrote 3".to_string(),
        "read_file [104, 105, 33]".to_string(),
        "read_file EFI_NOT_FOUND".to_string(),
        format!("big {} sum {}", big.len(), sum(&big)),
    ];
    assert_eq!(lines, want.iter().map(|s| s.as_str()).collect::<Vec<_>>(), "{}", run.out);
    let log = log_of(&run);
    // The volume is opened from the loaded image's device; the file is closed; the whole file is read in pieces of at most 64 KiB.
    assert_eq!(log[0], "open_volume");
    assert!(log.contains(&"open root kernel.bin mode 1".to_string()), "{log:?}");
    assert!(log.contains(&"open root boot/deep/\u{fc}\u{20ac}\u{1d11e}.txt mode 1".to_string()), "a / and a astral character in a path: {log:?}");
    assert!(log.contains(&"open root boot/deep mode 1".to_string()), "a path with the firmware's separator: {log:?}");
    assert!(log.contains(&"open root made.txt mode 9223372036854775811".to_string()), "OPEN_CREATE is read, write and create: {log:?}");
    assert!(log.iter().filter(|l| *l == "read big.bin 65536 -> 65536").count() == 3 && log.contains(&"read big.bin 1000 -> 1000".to_string()), "{log:?}");
    // Every handle that was opened is closed: the volume four times and six files (the two names that are not there give no handle).
    let handles = log.iter().filter(|l| l.starts_with("open_volume")).count() + log.iter().filter(|l| l.starts_with("open ")).count() - 2;
    assert_eq!(handles, log.iter().filter(|l| l.starts_with("close")).count(), "{log:?}");
    assert_eq!(run.state.files["made.txt"], b"hi!");
    assert!(run.state.open.is_empty());
}

#[test]
fn a_file_cannot_be_opened_once_boot_services_have_ended() {
    let src = r#"use std.uefi
fn main()!unsafe{
let root=match uefi.open_volume(){
ok(r)=>r
err(_)=>return
}
uefi.set_serial_after_exit(false)
match uefi.exit_boot_services(){
ok(_)=>{
match root.open("kernel.bin",uefi.OPEN_READ){
ok(_)=>io.print("opened")
err(e)=>io.print("open {e}")
}
match uefi.open_volume(){
ok(_)=>io.print("volume")
err(e)=>io.print("volume {e}")
}
match uefi.read_file("kernel.bin"){
ok(_)=>io.print("read")
err(e)=>io.print("read_file {e}")
}
}
err(e)=>io.print("exit {e}")
}
}
"#;
    let mut setup = Setup::new();
    setup.state.files.insert("kernel.bin".into(), vec![1, 2, 3]);
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(log_of(&run), vec!["open_volume".to_string()]);
}

#[test]
fn blt_fills_copies_and_reads_back_a_screen_that_has_no_linear_framebuffer() {
    let src = r#"use std.uefi
fn main()!unsafe{
match uefi.gop(){
err(e)=>io.print("no gop {e}")
ok(g)=>{
io.print("linear {g.fb.linear()} format {g.fb.format}")
match g.blt_fill(0x336699,2,1,3,2){
ok(_)=>io.print("filled")
err(e)=>io.print("fill {e}")
}
match g.blt_to_video([0xFF0000,0x00FF00,0x0000FF,0xFFFFFF],2,2,6,4){
ok(_)=>io.print("sent")
err(e)=>io.print("send {e}")
}
match g.blt_from_video(4,3,4,3){
ok(px)=>io.print("read {px}")
err(e)=>io.print("read {e}")
}
match g.blt_video(2,1,0,5,3,2){
ok(_)=>io.print("copied")
err(e)=>io.print("copy {e}")
}
match g.blt_fill(1,6,6,5,5){
ok(_)=>io.print("clipped")
err(e)=>io.print("outside {e}")
}
match g.blt_to_video([1,2,3],2,2,0,0){
ok(_)=>io.print("short buffer accepted")
err(e)=>io.print("short buffer {e}")
}
let n=g.max_mode
for k in 0..n{
match g.query_mode(k){
ok(m)=>io.print("mode {k} {m.width}x{m.height} stride {m.stride} format {m.format}")
err(e)=>io.print("mode {k} {e}")
}
}
match g.query_mode(n){
ok(_)=>io.print("a mode past the end")
err(e)=>io.print("mode {n} {e}")
}
}
}
}
"#;
    let mut setup = Setup::new();
    setup.fb = Some((8, 8, 8, 3));
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    let want = "linear false format 3\nfilled\nsent\nread [0, 0, 0, 0, 0, 0, 16711680, 65280, 0, 0, 255, 16777215]\ncopied\nclipped\n\
short buffer EFI_INVALID_PARAMETER\nmode 0 640x480 stride 640 format 1\nmode 1 8x8 stride 8 format 3\nmode 2 800x600 stride 800 format 0\nmode 3 EFI_INVALID_PARAMETER\n";
    // (the screen is 8 by 8; the rectangle at (6, 6) of 5 by 5 does not fit, which the firmware says and the program reports)
    let want = want.replace("clipped\n", "outside EFI_INVALID_PARAMETER\n");
    assert_eq!(run.out, want);
    let blts = &run.state.blts;
    assert_eq!(blts.len(), 5, "{blts:?}");
    // [buffer, operation, src x, src y, dst x, dst y, width, height, delta]: fill takes one pixel and delta 0; the buffer calls pass the row length in bytes.
    assert_eq!(&blts[0][1..], &[0, 0, 0, 2, 1, 3, 2, 0]);
    assert_eq!(&blts[1][1..], &[2, 0, 0, 6, 4, 2, 2, 8]);
    assert_eq!(&blts[2][1..], &[1, 4, 3, 0, 0, 4, 3, 16]);
    assert_eq!(&blts[3][1..], &[3, 2, 1, 0, 5, 3, 2, 0]);
    // The ten arguments of `Blt` (four in registers, six on the stack) arrive in order, and the stack is aligned for the call.
    assert_eq!(run.state.queries, vec![0, 1, 2]);
    assert_eq!(run.state.pool_frees.len(), 3, "the information `QueryMode` allocated is freed");
    let screen = |x: usize, y: usize| run.fb[y * 8 + x];
    assert_eq!(screen(2, 1), 0x336699);
    assert_eq!(screen(4, 2), 0x336699);
    assert_eq!(screen(6, 4), 0xFF0000);
    assert_eq!(screen(7, 5), 0xFFFFFF);
    // `blt_video(2, 1, 0, 5, 3, 2)` copied the 3 by 2 block of 0x336699 to (0, 5).
    assert_eq!(screen(0, 5), 0x336699);
    assert_eq!(screen(2, 6), 0x336699);
    assert_eq!(screen(3, 5), 0);
}

#[test]
fn the_bit_mask_pixel_format_puts_each_color_where_the_masks_say() {
    // Ten bits to a channel and two reserved, the format of a deep-color display: red 0x3FF00000, green 0x000FFC00, blue 0x000003FF.
    let src = r#"use std.uefi
fn main()!unsafe{
match uefi.gop(){
err(e)=>io.print("no gop {e}")
ok(g)=>{
let fb=g.fb
io.print("linear {fb.linear()} format {fb.format} pack {fb.pack(0xFF8001)} {fb.pack(0)} {fb.pack(0xFFFFFF)}")
fb.put_pixel(1,0,0xFF8001)
fb.fill_rect(0,1,3,1,0x102030)
io.print("pixel {fb.pixel(1,0)} {fb.pixel(2,1)} {fb.pixel(9,9)}")
io.print("sum {fb.checksum()}")
}
}
}
"#;
    let mut setup = Setup::new();
    setup.fb = Some((4, 2, 4, 2));
    setup.fb_masks = (0x3FF0_0000, 0x000F_FC00, 0x0000_03FF);
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    // A channel of 10 bits is the 8-bit color scaled up with its high bits repeated below (0xFF is 0x3FF).
    let ch = |c: u32| (c << 2) | (c >> 6);
    let word = |r: u32, g: u32, b: u32| (ch(r) << 20) | (ch(g) << 10) | ch(b);
    let (w0, w1) = (word(0xFF, 0x80, 0x01), word(0xFF, 0xFF, 0xFF));
    assert_eq!(run.out, format!("linear true format 2 pack {w0} 0 {w1}\npixel 16744449 1056816 -1\nsum {}\n", 16744449u64 + 3 * 1056816u64));
    assert_eq!(run.fb[1], w0);
    assert_eq!(run.fb[4], word(0x10, 0x20, 0x30));
    assert_eq!(run.fb[6], word(0x10, 0x20, 0x30));
    assert_eq!(run.fb[7], 0);
    // A mask of fewer than 8 bits is the high bits of the color: 5-6-5 in the low 16 bits.
    let src565 = r#"use std.uefi
fn main()!unsafe{
match uefi.gop(){
ok(g)=>{
let fb=g.fb
io.print("pack {fb.pack(0xFF0000)} {fb.pack(0x00FF00)} {fb.pack(0x0000FF)} {fb.pack(0xFFFFFF)} unpack {fb.unpack(63488.to[U32]())} {fb.unpack(2016.to[U32]())}")
}
err(e)=>io.print("no gop {e}")
}
}
"#;
    let mut setup = Setup::new();
    setup.fb = Some((4, 2, 4, 2));
    setup.fb_masks = (0xF800, 0x07E0, 0x001F);
    let run = boot_with(src565, setup);
    assert_eq!(run.out, "pack 63488 2016 31 65535 unpack 16711680 65280\n");
}

#[test]
fn events_and_timers_are_made_armed_checked_waited_for_and_closed() {
    let src = r#"use std.uefi
fn main()!unsafe{
let ev=match uefi.create_event(uefi.EVT_TIMER){
ok(e)=>e
err(e)=>{
io.print("create {e}")
return
}
}
match uefi.set_timer(ev,uefi.TIMER_RELATIVE,5000000){
ok(_)=>io.print("armed")
err(e)=>io.print("arm {e}")
}
match uefi.check_event(ev){
ok(b)=>io.print("first check {b}")
err(e)=>io.print("check {e}")
}
match uefi.check_event(ev){
ok(b)=>io.print("second check {b}")
err(e)=>io.print("check {e}")
}
match uefi.timer_event(250,true){
ok(t)=>{
match uefi.wait_for_events([ev,t]){
ok(i)=>io.print("woke {i}")
err(e)=>io.print("wait {e}")
}
let _c=uefi.set_timer(t,uefi.TIMER_CANCEL,0)
let _s=uefi.signal_event(t)
let _d=uefi.close_event(t)
}
err(e)=>io.print("timer {e}")
}
match uefi.wait_for_events([]){
ok(_)=>io.print("waited for nothing")
err(e)=>io.print("empty {e}")
}
let _d=uefi.close_event(ev)
}
"#;
    let mut setup = Setup::new();
    setup.state.check_not_ready = 1;
    setup.state.wait_index = 1;
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(run.out, "armed\nfirst check false\nsecond check true\nwoke 1\nempty EFI_INVALID_PARAMETER\n");
    // CreateEvent(Type = EVT_TIMER, NotifyTpl, no notification function, no context): the firmware never calls back into the program.
    assert_eq!(run.state.events, vec![(0x80000000, 0, 0), (0x80000000, 0, 0)]);
    // SetTimer: relative 500 ms in units of 100 ns is 5,000,000; periodic 250 ms is 2,500,000; cancel.
    assert_eq!(run.state.timers, vec![(0xE000, 2, 5000000), (0xE001, 1, 2500000), (0xE001, 0, 0)]);
    assert_eq!(run.state.wait_lists, vec![vec![0xE000, 0xE001]]);
    assert_eq!(run.state.signaled, vec![0xE001]);
    assert_eq!(run.state.closed_events, vec![0xE001, 0xE000]);
}

#[test]
fn variables_are_read_in_two_calls_written_deleted_and_work_after_the_exit() {
    let src = r#"use std.uefi
fn show(r:Res[uefi.Variable,uefi.Status])->Str{
match r{
ok(v)=>"{v.attributes} {v.data}"
err(e)=>"{e}"
}
}
fn main()!unsafe{
let g=uefi.global_variable_guid()
let nv=uefi.VARIABLE_NON_VOLATILE|uefi.VARIABLE_BOOTSERVICE_ACCESS|uefi.VARIABLE_RUNTIME_ACCESS
io.print("absent {show(uefi.get_variable("Boot0001",g))}")
match uefi.set_variable("Boot0001",g,nv,[10,20,30,40,50]){
ok(_)=>io.print("set")
err(e)=>io.print("set {e}")
}
io.print("read {show(uefi.get_variable("Boot0001",g))}")
io.print("lang {show(uefi.get_variable("PlatformLang",g))}")
io.print("other vendor {show(uefi.get_variable("Boot0001",uefi.acpi20_guid()))}")
match uefi.set_variable("Boot0001",g,0,[]){
ok(_)=>io.print("deleted")
err(e)=>io.print("delete {e}")
}
io.print("after delete {show(uefi.get_variable("Boot0001",g))}")
uefi.set_serial_after_exit(false)
match uefi.exit_boot_services(){
ok(_)=>{
let _s=uefi.set_variable("Late",g,nv,[7])
io.print("after the exit {show(uefi.get_variable("Late",g))}")
}
err(e)=>io.print("exit {e}")
}
}
"#;
    let mut setup = Setup::new();
    setup.state.vars.insert(("PlatformLang".into(), guid("8be4df61-93ca-11d2-aa0d-00e098032b8c")), (3, b"en-US".to_vec()));
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(
        run.out,
        "absent EFI_NOT_FOUND\nset\nread 7 [10, 20, 30, 40, 50]\nlang 3 [101, 110, 45, 85, 83]\nother vendor EFI_NOT_FOUND\ndeleted\nafter delete EFI_NOT_FOUND\n"
    );
    // A variable that is there is asked for twice: the first call has no room (size 0, no buffer) and the firmware says how much.
    let gets: Vec<(String, usize, bool)> = run.state.var_gets.iter().map(|(n, have, data)| (n.clone(), *have, *data != 0)).collect();
    assert_eq!(&gets[1..3], &[("Boot0001".to_string(), 0, false), ("Boot0001".to_string(), 5, true)]);
    assert!(run.state.vars.contains_key(&("Late".to_string(), guid("8be4df61-93ca-11d2-aa0d-00e098032b8c"))), "a runtime service works after the exit");
    assert!(run.state.after_exit.is_empty());
}

#[test]
fn set_virtual_address_map_is_given_the_exit_map_with_the_runtime_regions_converted() {
    let src = r#"use std.uefi
fn main()!unsafe{
uefi.set_serial_after_exit(false)
match uefi.get_memory_map(){
ok(m)=>{
match uefi.set_virtual_address_map(m){
ok(_)=>io.print("before the exit it worked")
err(e)=>io.print("before the exit {e}")
}
}
err(e)=>io.print("map {e}")
}
match uefi.exit_boot_services(){
ok(m)=>{
m.set_virtual_start(2,0x1234)
match uefi.set_virtual_address_map_identity(m){
ok(_)=>{}
err(e)=>io.print("vam {e}")
}
}
err(e)=>io.print("exit {e}")
}
}
"#;
    let mut setup = Setup::new();
    // Two regions of the runtime services (attribute bit 63): the code and data of the firmware itself.
    setup.state.map = vec![[3, 0x0, 0, 160, 0xF], [5, 0x100000, 0, 16, 0x8000000000000009], [7, 0x200000, 0, 4096, 0xF], [6, 0x300000, 0, 8, 0x8000000000000009]];
    let run = boot_with(src, setup);
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(run.out, "before the exit EFI_UNSUPPORTED\n");
    assert_eq!(run.state.vams.len(), 1);
    let (size, dsz, ver, descs) = &run.state.vams[0];
    assert_eq!((*size, *dsz, *ver), (4 * 48, 48, 1));
    // The runtime regions have their virtual start set to the physical one (identity); the others are left as they were.
    assert_eq!(descs[0], [3, 0, 0, 160, 0xF]);
    assert_eq!(descs[1], [5, 0x100000, 0x100000, 16, 0x8000000000000009]);
    assert_eq!(descs[2], [7, 0x200000, 0x1234, 4096, 0xF], "a region that is not the runtime's keeps the address the program gave it");
    assert_eq!(descs[3], [6, 0x300000, 0x300000, 8, 0x8000000000000009]);
}

#[test]
fn set_stack_limit_moves_the_check_and_disable_turns_it_off() {
    // The limit is read and written as an address: the default is the budget under the entry, a new one is what `stack_left` is measured from.
    let src = "use std.uefi
fn down(n:Int)->Int!unsafe{
if n==0{
uefi.stack_left()
}else{
1+down(n-1)
}
}
fn main()!unsafe{
let sp=uefi.stack_pointer()
io.print(\"default {uefi.stack_limit()<sp} {sp-uefi.stack_limit()<=65536+4096} {sp-uefi.stack_limit()>60000}\")
uefi.set_stack_limit(sp-100000)
io.print(\"set {sp-uefi.stack_limit()>=99000} {sp-uefi.stack_limit()<=100000} left {uefi.stack_left()>90000} {uefi.stack_left()<=100000}\")
io.print(\"depth 50 leaves {down(50)>90000}\")
uefi.set_stack_limit(sp-30000)
io.print(\"closer {uefi.stack_left()<=30000} {uefi.stack_left()>20000}\")
uefi.set_stack_limit(sp-100000)
io.print(\"now deep\")
io.print(\"{down(10000000)}\")
}
";
    let run = boot_with(src, Setup::new());
    assert_eq!(run.status, ERROR_BIT | 101, "{}", run.err);
    assert_eq!(run.out, "default true true true\nset true true left true true\ndepth 50 leaves true\ncloser true true\nnow deep\n");
    assert!(run.err.starts_with("error: stack overflow: recursion too deep for the firmware's stack\n"), "{:?}", run.err);
    assert!(run.err.contains("in down"), "{:?}", run.err);
    // A limit above the stack pointer makes the next call that checks trap.
    let src = "use std.uefi
fn down(n:Int)->Int!unsafe{
if n==0{
0
}else{
1+down(n-1)
}
}
fn main()!unsafe{
uefi.set_stack_limit(uefi.stack_pointer()+65536)
io.print(\"set\")
let n=if uefi.stack_pointer()>0{3}else{0}
io.print(\"{down(n)}\")
}
";
    let run = boot_with(src, Setup::new());
    assert_eq!(run.status, ERROR_BIT | 101, "{}", run.err);
    assert!(run.out.ends_with("set\n") || run.out.is_empty(), "{}", run.out);
    // Off: 12,000 frames of a recursion go further than the 64 KiB of the default (which stops the same program), the limit reads 0.
    let off = "use std.uefi
fn down(n:Int)->Int!unsafe{
if n==0{
uefi.stack_left()
}else{
1+down(n-1)
}
}
fn main()!unsafe{
MAYBE
io.print(\"limit {uefi.stack_limit()} depth {down(12000)>12000}\")
}
";
    let run = boot_with(&off.replace("MAYBE", ""), Setup::new());
    assert_eq!(run.status, ERROR_BIT | 101, "the default stops 12000 frames: {}{}", run.out, run.err);
    let run = boot_with(&off.replace("MAYBE", "uefi.disable_stack_check()"), Setup::new());
    assert_eq!(run.status, 0, "{}", run.err);
    assert_eq!(run.out, "limit 0 depth true\n");
    // Set again, the check is back; the budget is measured from the entry as before.
    let on = off.replace("MAYBE", "uefi.disable_stack_check()\nuefi.set_stack_limit(uefi.stack_pointer()-8192)\nuefi.set_stack_budget(65536)\nio.print(\"budget {uefi.stack_budget()}\")");
    let run = boot_with(&on, Setup::new());
    assert_eq!(run.status, ERROR_BIT | 101, "{}{}", run.out, run.err);
    assert!(run.out.starts_with("budget 65536\n"), "{}", run.out);
}

#[test]
fn std_uefi_is_refused_on_every_other_target_and_by_the_interpreter() {
    let src = "use std.uefi\nfn main()!unsafe{\nio.print(\"{uefi.image_handle()}\")\n}\n";
    for target in ["freestanding", "freestanding-riscv64", "linux", "linux-arm64", "windows", "macos", "wasm"] {
        let errs = common::build_target("t.sq", src, target, false).unwrap_or_else(|| panic!("{target}: a diagnostic of the checker")).expect_err(target);
        assert!(errs[0].contains("E0218"), "{target}: {errs:?}");
        assert!(errs[0].contains("uefi"), "{target}: {errs:?}");
    }
    let err = common::interp(src).expect_err("the interpreter has no firmware");
    assert!(err.contains("uefi-x86_64"), "{err}");
}
