//! Буфер обмена: мышь занята игрой, поэтому выделить и вставить код обычным путём нельзя.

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

/// Под Linux буфером владеет оконная система, обращаемся к нему через её программы.
#[cfg(not(windows))]
mod os {
    use std::io::Write;
    use std::process::{Command, Stdio};

    type Tool = &'static [&'static str];
    const COPY: [Tool; 3] = [
        &["wl-copy"],
        &["xclip", "-selection", "clipboard"],
        &["xsel", "-b", "-i"],
    ];
    const PASTE: [Tool; 3] = [
        &["wl-paste", "--no-newline"],
        &["xclip", "-selection", "clipboard", "-o"],
        &["xsel", "-b", "-o"],
    ];

    /// Без экрана эти программы только зря ждут.
    fn ready(tool: Tool) -> bool {
        let screen = if tool[0].starts_with("wl-") {
            "WAYLAND_DISPLAY"
        } else {
            "DISPLAY"
        };
        std::env::var_os(screen).is_some()
    }

    fn command(tool: Tool) -> Command {
        let mut command = Command::new(tool[0]);
        command.args(&tool[1..]).stderr(Stdio::null());
        command
    }

    pub fn read() -> Option<String> {
        PASTE.into_iter().filter(|t| ready(t)).find_map(|tool| {
            let out = command(tool).stdin(Stdio::null()).output().ok()?;
            let text = String::from_utf8(out.stdout).ok()?;
            (out.status.success() && !text.is_empty()).then_some(text)
        })
    }

    pub fn write(text: &str) -> bool {
        let copy = |tool| {
            let mut child = command(tool)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .ok()?;
            // Ввод закрывается сразу после записи, иначе программа будет ждать ещё.
            let sent = child.stdin.take()?.write_all(text.as_bytes()).is_ok();
            (child.wait().ok()?.success() && sent).then_some(())
        };
        COPY.into_iter()
            .filter(|t| ready(t))
            .find_map(copy)
            .is_some()
            || ask_terminal(text)
    }

    /// Просит сам терминал (OSC 52): kitty, foot, WezTerm, Ghostty и Alacritty это умеют.
    fn ask_terminal(text: &str) -> bool {
        let order = format!("\x1b]52;c;{}\x07", base64(text.as_bytes()));
        let mut out = std::io::stdout().lock();
        out.write_all(order.as_bytes())
            .and_then(|()| out.flush())
            .is_ok()
    }

    fn base64(bytes: &[u8]) -> String {
        const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for part in bytes.chunks(3) {
            let at = |i| u32::from(part.get(i).copied().unwrap_or(0));
            let bits = at(0) << 16 | at(1) << 8 | at(2);
            for i in 0..4 {
                text.push(if i <= part.len() {
                    ABC[(bits >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        text
    }

    #[test]
    fn base64_as_in_the_standard() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
    }
}

pub use os::{read, write};
