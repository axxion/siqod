//! Executable memory for running generated code inside tests.

#[cfg(windows)]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
}

/// Copy `code` into fresh read-write-execute memory (never freed; tests only).
pub fn alloc(code: &[u8]) -> *const u8 {
    unsafe {
        #[cfg(windows)]
        let p = VirtualAlloc(std::ptr::null_mut(), code.len().max(1), 0x3000, 0x40);
        #[cfg(target_os = "linux")]
        let p = mmap(std::ptr::null_mut(), code.len().max(1), 7, 0x22, -1, 0);
        assert!(!p.is_null() && p as isize != -1, "executable memory");
        std::ptr::copy_nonoverlapping(code.as_ptr(), p, code.len());
        p
    }
}
