use crossterm::{queue, style, terminal};
use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

pub type Rgb = (u8, u8, u8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub fg: Rgb,
    pub bg: Rgb,
}

const EMPTY: Cell = Cell {
    ch: ' ',
    fg: (0, 0, 0),
    bg: (0, 0, 0),
};

/// Подложка под текстом: строки чередуются, как на экране с развёрткой.
pub const SCAN: [Rgb; 2] = [(3, 14, 7), (6, 22, 11)];

#[derive(Clone, Debug, PartialEq)]
pub struct Buffer {
    pub w: usize,
    pub h: usize,
    cells: Vec<Cell>,
}

impl Buffer {
    pub fn new(w: usize, h: usize) -> Buffer {
        Buffer {
            w,
            h,
            cells: vec![EMPTY; w * h],
        }
    }
    pub fn clear(&mut self) {
        self.cells.fill(EMPTY);
    }
    pub fn get(&self, x: usize, y: usize) -> Cell {
        self.cells[y * self.w + x]
    }
    pub fn put(&mut self, x: usize, y: usize, cell: Cell) {
        self.cells[y * self.w + x] = cell;
    }
    pub fn print(&mut self, x: i64, y: i64, text: &str, fg: Rgb, bg: Rgb) {
        for (x, ch) in (x..).zip(text.chars()) {
            if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
                self.put(x as usize, y as usize, Cell { ch, fg, bg });
            }
        }
    }
    /// Текст на тёмной подложке. Всё, что за краем, молча отбрасывается.
    pub fn text(&mut self, x: i64, y: i64, text: &str, fg: Rgb) {
        self.print(x, y, text, fg, SCAN[y.rem_euclid(2) as usize]);
    }
    /// Тёмный текст на светящейся подложке.
    pub fn inverse(&mut self, x: i64, y: i64, text: &str, glow: Rgb) {
        self.print(x, y, text, SCAN[0], glow);
    }
    pub fn centered(&mut self, y: i64, text: &str, fg: Rgb) {
        let x = (self.w as i64 - text.chars().count() as i64) / 2;
        self.text(x, y, text, fg);
    }
    pub fn rows(&self) -> impl Iterator<Item = String> + '_ {
        self.cells
            .chunks(self.w.max(1))
            .map(|r| r.iter().map(|c| c.ch).collect())
    }
}

/// Хранит то, что уже на экране, и выводит только отличия.
pub struct Screen {
    shown: Buffer,
    out: Vec<u8>,
}

impl Screen {
    pub fn new() -> Screen {
        Screen {
            shown: Buffer::new(0, 0),
            out: Vec::new(),
        }
    }

    /// Заставляет перерисовать всё в следующем кадре.
    pub fn invalidate(&mut self) {
        self.shown = Buffer::new(0, 0);
    }

    /// Готовит байты кадра. Пусто, если ничего не изменилось.
    pub fn diff(&mut self, next: &Buffer) -> io::Result<&[u8]> {
        self.out.clear();
        let full = (self.shown.w, self.shown.h) != (next.w, next.h);
        if !full && self.shown.cells == next.cells {
            return Ok(&self.out);
        }
        queue!(self.out, terminal::BeginSynchronizedUpdate)?;
        if full {
            queue!(
                self.out,
                style::ResetColor,
                terminal::Clear(terminal::ClearType::All)
            )?;
            self.shown = Buffer::new(next.w, next.h);
        }
        let (mut fg, mut bg, mut cursor_at) = (None, None, None);
        for y in 0..next.h {
            let row = y * next.w..(y + 1) * next.w;
            let (fresh, old) = (&next.cells[row.clone()], &self.shown.cells[row]);
            if !full && fresh == old {
                continue;
            }
            for (x, (cell, old)) in fresh.iter().zip(old).enumerate() {
                // У пробелов виден только фон.
                let same = cell == old || (cell.ch == ' ' && old.ch == ' ' && cell.bg == old.bg);
                if same && !full {
                    continue;
                }
                if cursor_at != Some((x, y)) {
                    self.out.extend_from_slice(b"\x1b[");
                    number(&mut self.out, y + 1);
                    self.out.push(b';');
                    number(&mut self.out, x + 1);
                    self.out.push(b'H');
                }
                let ink = (cell.ch != ' ' && fg != Some(cell.fg)).then_some(cell.fg);
                let paper = (bg != Some(cell.bg)).then_some(cell.bg);
                if ink.is_some() || paper.is_some() {
                    self.out.extend_from_slice(b"\x1b[");
                    if let Some(c) = ink {
                        color(&mut self.out, b"38;2;", c);
                        fg = ink;
                    }
                    if let Some(c) = paper {
                        if ink.is_some() {
                            self.out.push(b';');
                        }
                        color(&mut self.out, b"48;2;", c);
                        bg = paper;
                    }
                    self.out.push(b'm');
                }
                let mut utf = [0; 4];
                self.out
                    .extend_from_slice(cell.ch.encode_utf8(&mut utf).as_bytes());
                cursor_at = Some((x + 1, y));
            }
        }
        queue!(self.out, terminal::EndSynchronizedUpdate)?;
        self.shown.cells.copy_from_slice(&next.cells);
        Ok(&self.out)
    }
}

/// Число десятичными знаками без форматирования строк.
fn number(out: &mut Vec<u8>, n: usize) {
    if n >= 10 {
        number(out, n / 10);
    }
    out.push(b'0' + (n % 10) as u8);
}

fn color(out: &mut Vec<u8>, kind: &[u8], (r, g, b): Rgb) {
    out.extend_from_slice(kind);
    number(out, r as usize);
    out.push(b';');
    number(out, g as usize);
    out.push(b';');
    number(out, b as usize);
}

/// Что лежит между игрой и потоком вывода.
#[derive(Default)]
struct Slot {
    /// Самый свежий кадр. Не успевший выйти заменяется новым.
    next: Option<Buffer>,
    /// Отработавший буфер, чтобы не выделять память каждый кадр.
    spare: Option<Buffer>,
    /// Экран испорчен, следующий кадр вывести целиком.
    refresh: bool,
    stop: bool,
    failed: Option<io::Error>,
}

type Shared = Arc<(Mutex<Slot>, Condvar)>;

fn lock(shared: &Shared) -> MutexGuard<'_, Slot> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Выводит кадры в своём потоке: медленный терминал не тормозит физику и управление.
pub struct Printer {
    shared: Shared,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Printer {
    pub fn new(mut to: impl Write + Send + 'static) -> Printer {
        let shared = Shared::default();
        let own = shared.clone();
        let thread = std::thread::spawn(move || {
            let mut screen = Screen::new();
            loop {
                let mut slot = lock(&own);
                let frame = loop {
                    if let Some(frame) = slot.next.take() {
                        break frame;
                    }
                    if slot.stop {
                        return;
                    }
                    slot = own.1.wait(slot).unwrap_or_else(PoisonError::into_inner);
                };
                let refresh = std::mem::take(&mut slot.refresh);
                drop(slot);
                if refresh {
                    screen.invalidate();
                }
                let sent = screen
                    .diff(&frame)
                    .and_then(|bytes| to.write_all(bytes))
                    .and_then(|()| to.flush());
                let mut slot = lock(&own);
                slot.spare = Some(frame);
                if let Err(e) = sent {
                    slot.failed = Some(e);
                    return;
                }
            }
        });
        Printer {
            shared,
            thread: Some(thread),
        }
    }

    /// Размер окна менялся: следующий кадр выводится целиком.
    pub fn refresh(&self) {
        lock(&self.shared).refresh = true;
    }

    /// Отдаёт кадр и кладёт на его место свободный буфер того же размера.
    pub fn show(&self, frame: &mut Buffer) -> io::Result<()> {
        let (w, h) = (frame.w, frame.h);
        let mut slot = lock(&self.shared);
        if let Some(e) = slot.failed.take() {
            return Err(e);
        }
        let free = slot.next.take().or_else(|| slot.spare.take());
        let free = free.filter(|b| (b.w, b.h) == (w, h));
        let free = free.unwrap_or_else(|| Buffer::new(w, h));
        slot.next = Some(std::mem::replace(frame, free));
        self.shared.1.notify_one();
        Ok(())
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        lock(&self.shared).stop = true;
        self.shared.1.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Default for Screen {
    fn default() -> Self {
        Screen::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_are_written() {
        let (mut s, mut b) = (Screen::new(), Buffer::new(100, 30));
        b.text(0, 0, "первый кадр", (1, 2, 3));
        assert!(!s.diff(&b).unwrap().is_empty());
        assert!(s.diff(&b).unwrap().is_empty());
        b.text(50, 10, "#", (9, 9, 9));
        let bytes = String::from_utf8(s.diff(&b).unwrap().to_vec()).unwrap();
        assert!(
            bytes.contains("\u{1b}[11;51H") && bytes.contains('#') && bytes.len() < 90,
            "{bytes:?}"
        );
    }
    /// Собирает вывод, чтобы его можно было прочитать после работы потока.
    #[derive(Clone, Default)]
    struct Tape(Arc<Mutex<Vec<u8>>>);
    impl Write for Tape {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn last_frame_always_reaches_the_terminal() {
        let tape = Tape::default();
        let printer = Printer::new(tape.clone());
        let mut frame = Buffer::new(40, 5);
        for i in 0..200 {
            frame.clear();
            frame.text(0, 0, &format!("<{i}>"), (1, 2, 3));
            printer.show(&mut frame).unwrap();
            assert_eq!((frame.w, frame.h), (40, 5));
        }
        frame.clear();
        frame.text(0, 0, "КОНЕЦ", (1, 2, 3));
        printer.show(&mut frame).unwrap();
        drop(printer);
        let all = String::from_utf8(tape.0.lock().unwrap().clone()).unwrap();
        assert!(all.contains("КОНЕЦ"));
    }

    #[test]
    fn broken_terminal_is_reported() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let printer = Printer::new(Closed);
        let failed = (0..500).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(1));
            printer.show(&mut Buffer::new(4, 4)).is_err()
        });
        assert!(failed);
    }
}
