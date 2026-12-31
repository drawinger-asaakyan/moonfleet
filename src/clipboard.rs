//! Буфер обмена Windows: мышь занята игрой, поэтому выделить и вставить код обычным путём нельзя.

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(window: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn SetClipboardData(format: u32, data: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalFree(memory: *mut c_void) -> *mut c_void;
        fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(memory: *mut c_void) -> i32;
        fn GlobalSize(memory: *mut c_void) -> usize;
    }
    const UNICODE: u32 = 13;
    const MOVEABLE: u32 = 2;

    pub fn read() -> Option<String> {
        // SAFETY: память принадлежит буферу обмена и заперта, пока читаем; размер берём у системы.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let memory = GetClipboardData(UNICODE);
            let data = if memory.is_null() {
                null_mut()
            } else {
                GlobalLock(memory)
            };
            let text = (!data.is_null()).then(|| {
                let all = std::slice::from_raw_parts(data as *const u16, GlobalSize(memory) / 2);
                let end = all.iter().position(|&c| c == 0).unwrap_or(all.len());
                let text = String::from_utf16_lossy(&all[..end]);
                GlobalUnlock(memory);
                text
            });
            CloseClipboard();
            text
        }
    }

    pub fn write(text: &str) -> bool {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: копируем ровно столько, сколько выделили; после успеха памятью владеет система.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();
            let memory = GlobalAlloc(MOVEABLE, wide.len() * 2);
            let mut done = false;
            if !memory.is_null() {
                let to = GlobalLock(memory);
                if !to.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), to as *mut u16, wide.len());
                    GlobalUnlock(memory);
                    done = !SetClipboardData(UNICODE, memory).is_null();
                }
                if !done {
                    GlobalFree(memory);
                }
            }
            CloseClipboard();
            done
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub fn read() -> Option<String> {
        None
    }
    pub fn write(_text: &str) -> bool {
        false
    }
}

pub use os::{read, write};
