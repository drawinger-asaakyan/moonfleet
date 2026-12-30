use crossterm::event::{
    self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture, Event,
    MouseButton, MouseEventKind,
};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};
use moonfleet::audio::Audio;
use moonfleet::config::{Config, Pixels};
use moonfleet::game::{Game, Stage};
use moonfleet::input::{shift_down, Input, Key};
use moonfleet::physics::Clock;
use moonfleet::render::Renderer;
use moonfleet::save;
use moonfleet::screen::{Buffer, Printer};
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Заставка когитатора, любая клавиша её пропускает.
const BOOT_SECONDS: f64 = 3.5;
const FRAME: Duration = Duration::from_micros(16_667);

fn main() -> ExitCode {
    let path = match parse_args() {
        Ok(p) => p,
        Err(text) => {
            println!("{text}");
            return ExitCode::from(2);
        }
    };
    let save = save::path(path.as_deref());
    let result = Config::load(path).and_then(|cfg| run(cfg, save).map_err(|e| e.to_string()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("moonfleet: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args() -> Result<Option<PathBuf>, String> {
    let usage = "Запуск: moonfleet [--config ФАЙЛ]";
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => Ok(None),
        [flag, path] if flag == "--config" => Ok(Some(path.into())),
        _ => Err(usage.into()),
    }
}

/// Возвращает терминал в обычный вид при любом выходе, включая panic.
struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<TerminalGuard> {
        terminal::enable_raw_mode()?;
        let guard = TerminalGuard;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            cursor::Hide,
            EnableMouseCapture,
            EnableFocusChange
        )?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore();
    }
}

fn restore() {
    // Ошибки не важны: делаем всё, что получится.
    #[cfg(not(windows))]
    let _ = execute!(io::stdout(), event::PopKeyboardEnhancementFlags);
    let _ = execute!(io::stdout(), DisableFocusChange);
    let _ = execute!(io::stdout(), DisableMouseCapture);
    let _ = execute!(io::stdout(), cursor::Show, LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
}

/// Включает события отпускания клавиш. false: терминал их не умеет.
#[cfg(windows)]
fn enable_releases() -> bool {
    true
}

#[cfg(not(windows))]
fn enable_releases() -> bool {
    use event::KeyboardEnhancementFlags as F;
    if !terminal::supports_keyboard_enhancement().unwrap_or(false) {
        return false;
    }
    let flags =
        F::DISAMBIGUATE_ESCAPE_CODES | F::REPORT_EVENT_TYPES | F::REPORT_ALL_KEYS_AS_ESCAPE_CODES;
    execute!(io::stdout(), event::PushKeyboardEnhancementFlags(flags)).is_ok()
}

fn run(cfg: Config, save_path: Option<PathBuf>) -> io::Result<()> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    let _guard = TerminalGuard::enter()?;
    let _timer = FineTimer::new();
    let releases = enable_releases();
    if !releases && !confirm_fallback()? {
        return Ok(());
    }

    let (w, h) = terminal::size()?;
    let mut game = Game::new(cfg, (w as usize, h as usize));
    let stored = save_path.as_deref().map_or(Ok(None), save::load);
    match &stored {
        Ok(Some(save)) => game.resume(save),
        _ => game.begin_campaign(),
    }
    if stored.is_err() {
        game.report("СОХРАНЕНИЕ ИСПОРЧЕНО, НАЧИНАЕМ ЗАНОВО");
    }
    let mut saved = stored.ok().flatten();
    game.boot = BOOT_SECONDS;
    let volume = game.cfg.sound.volume;
    let audio = (volume > 0.0).then(|| Audio::open(volume as f32)).flatten();
    game.voice = audio.is_some();
    if game.pixels == Pixels::Auto {
        game.pixels = detect_pixels();
    }
    let mut renderer = Renderer::default();
    let mut frame = Buffer::new(w as usize, h as usize);
    // Объявлен после охраны терминала, поэтому заканчивает вывод до неё.
    let screen = Printer::new(io::stdout());
    let mut input = Input::new(releases);
    let mut clock = Clock::default();
    let mut focused = true;
    let mut mouse_held = false;
    let mut last = Instant::now();
    let mut next_frame = last;
    let (mut counted, mut frames) = (last, 0);

    while !game.quit {
        // Ждём кадра, сразу разбирая ввод.
        loop {
            let wait = next_frame.saturating_duration_since(Instant::now());
            if !event::poll(wait)? {
                break;
            }
            match event::read()? {
                Event::Key(ev) => {
                    if let Some(key) = input.key(ev, Instant::now()) {
                        game.press(key);
                    }
                }
                Event::Mouse(m) => {
                    game.aim = (m.column, m.row);
                    game.hover();
                    match m.kind {
                        MouseEventKind::ScrollUp => game.press(Key::ZoomIn),
                        MouseEventKind::ScrollDown => game.press(Key::ZoomOut),
                        MouseEventKind::Down(MouseButton::Left) => mouse_held = !game.click(),
                        MouseEventKind::Down(MouseButton::Right) => game.press(Key::Missile),
                        MouseEventKind::Up(MouseButton::Left) => mouse_held = false,
                        _ => {}
                    }
                }
                Event::FocusLost => {
                    focused = false;
                    mouse_held = false;
                    input.clear();
                }
                Event::FocusGained => focused = true,
                Event::Resize(w, h) => {
                    game.view = (w as usize, h as usize);
                    frame = Buffer::new(w as usize, h as usize);
                    screen.refresh();
                }
                Event::Paste(_) => {}
            }
            if Instant::now() >= next_frame {
                break;
            }
        }
        let now = Instant::now();
        next_frame = (next_frame + FRAME).max(now);
        input.expire(now);
        game.trigger = mouse_held || input.firing();
        input.set_shift(focused && shift_down());

        let ticks = clock.advance(now - last);
        last = now;
        for _ in 0..ticks {
            game.step(input.command());
        }
        let progress = game.save();
        if progress != saved {
            if let (Some(path), Some(save)) = (&save_path, &progress) {
                if save::store(path, save).is_err() {
                    game.report("КАМПАНИЯ НЕ СОХРАНИЛАСЬ");
                }
            }
            saved = progress;
        }
        sound(&mut game, audio.as_ref());
        renderer.draw(&game, &mut frame);
        screen.show(&mut frame)?;
        frames += 1;
        let passed = (now - counted).as_secs_f64();
        if passed >= 0.5 {
            game.fps = game.fps.map(|_| frames as f64 / passed);
            (counted, frames) = (now, 0);
        }
    }
    Ok(())
}

/// Windows будит поток раз в 15.6 мс, и кадры идут рывками. Просим точность в 1 мс.
struct FineTimer;

#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}

impl FineTimer {
    fn new() -> FineTimer {
        // SAFETY: функция принимает число и ничего не хранит.
        #[cfg(windows)]
        unsafe {
            timeBeginPeriod(1);
        }
        FineTimer
    }
}

impl Drop for FineTimer {
    fn drop(&mut self) {
        // SAFETY: парный вызов к `new` с тем же числом.
        #[cfg(windows)]
        unsafe {
            timeEndPeriod(1);
        }
    }
}

/// Самые мелкие пиксели есть в шрифте Windows Terminal, половинки клеток почти везде.
fn detect_pixels() -> Pixels {
    let has = |name| std::env::var_os(name).is_some();
    let program = std::env::var("TERM_PROGRAM").unwrap_or_default();
    let term = std::env::var("TERM").unwrap_or_default();
    if has("WT_SESSION")
        || ["ghostty", "WezTerm"].contains(&program.as_str())
        || ["xterm-kitty", "foot"].contains(&term.as_str())
    {
        Pixels::Octant
    } else if program.is_empty() && cfg!(windows) && behind_terminal() {
        // Windows Terminal, открытый двойным щелчком по игре, WT_SESSION не задаёт.
        Pixels::Octant
    } else if cfg!(windows) && program.is_empty() {
        // В Consolas старой консоли четвертинок нет.
        Pixels::Half
    } else {
        Pixels::Quadrant
    }
}

/// У старой консоли своё видимое окно, у современных терминалов скрытая заглушка.
#[cfg(windows)]
fn behind_terminal() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleWindow() -> isize;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetClassNameW(window: isize, text: *mut u16, size: i32) -> i32;
    }
    let mut name = [0u16; 64];
    // SAFETY: буфер живёт всё время вызова, его размер передан верно; окно 0 даёт ответ 0.
    let len = unsafe { GetClassNameW(GetConsoleWindow(), name.as_mut_ptr(), 64) };
    String::from_utf16_lossy(&name[..len.max(0) as usize]) == "PseudoConsoleWindow"
}

#[cfg(not(windows))]
fn behind_terminal() -> bool {
    false
}

/// Отдаёт накопленные звуки и гул двигателей.
fn sound(game: &mut Game, audio: Option<&Audio>) {
    let cues = std::mem::take(&mut game.cues);
    let Some(audio) = audio else { return };
    let fighting = matches!(game.stage, Stage::Fight);
    let silent = game.muted || game.paused || game.boot > 0.0 || !fighting;
    let engines = &game.ship.engines[..game.ship.design.main_engines];
    let level = engines.iter().map(|e| e.level).sum::<f64>() / engines.len().max(1) as f64;
    audio.engine(if silent { 0.0 } else { level as f32 }, game.ship.boosting);
    if !game.muted {
        cues.into_iter().for_each(|c| audio.play(c));
    }
}

/// Предупреждает, что управление будет хуже. false: игрок передумал.
fn confirm_fallback() -> io::Result<bool> {
    use crossterm::event::KeyCode;
    let mut out = io::stdout();
    for (y, line) in [
        "Этот терминал не сообщает об отпускании клавиш.",
        "Тяга будет выключаться с задержкой 0.6 с, а несколько клавиш сразу могут не сработать.",
        "Лучше запустить игру в Windows Terminal, kitty, foot, WezTerm или Ghostty.",
        "",
        "Enter: играть так, Esc: выйти.",
    ]
    .iter()
    .enumerate()
    {
        execute!(
            out,
            cursor::MoveTo(2, 1 + y as u16),
            crossterm::style::Print(line)
        )?;
    }
    loop {
        if let Event::Key(k) = event::read()? {
            match k.code {
                KeyCode::Enter => return Ok(true),
                KeyCode::Esc => return Ok(false),
                _ => {}
            }
        }
    }
}
