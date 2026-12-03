use std::{
    ffi::{CStr, c_char, c_void},
    io,
    os::windows::ffi::OsStrExt,
    path::Path,
};

#[derive(Default)]
#[repr(C)]
struct MemoryCounters {
    size: u32,
    faults: u32,
    working_set_and_commit: [usize; 9],
    private_working_set: usize,
    shared_commit: u64,
}

pub fn private_working_set() -> io::Result<usize> {
    let size = std::mem::size_of::<MemoryCounters>() as u32;
    let mut counters = MemoryCounters {
        size,
        ..MemoryCounters::default()
    };
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(counters.private_working_set)
}

pub fn probe_steamvr(path: &Path) -> io::Result<(bool, bool)> {
    let path = path.canonicalize()?;
    let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // Resolve any dependent DLLs from the selected SDK directory or System32.
    let module = Library(unsafe { LoadLibraryExW(path.as_ptr(), 0, 0x900) });
    if module.0 == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((
        module.query(c"VR_IsRuntimeInstalled")?,
        module.query(c"VR_IsHmdPresent")?,
    ))
}

struct Library(isize);

impl Library {
    fn query(&self, name: &CStr) -> io::Result<bool> {
        let address = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        if address.is_null() {
            return Err(io::Error::last_os_error());
        }
        let function: unsafe extern "C" fn() -> bool = unsafe { std::mem::transmute(address) };
        Ok(unsafe { function() })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { FreeLibrary(self.0) };
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn K32GetProcessMemoryInfo(process: isize, counters: *mut MemoryCounters, size: u32) -> i32;
    fn LoadLibraryExW(path: *const u16, file: isize, flags: u32) -> isize;
    fn GetProcAddress(module: isize, name: *const c_char) -> *const c_void;
    fn FreeLibrary(module: isize) -> i32;
}
