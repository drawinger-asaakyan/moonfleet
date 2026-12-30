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
use moonfleet::net;
use moonfleet::physics::Clock;
use moonfleet::reach::{self, Door, Invite};
use moonfleet::render::Renderer;
use moonfleet::save;
use moonfleet::screen::{Buffer, Printer};
use moonfleet::wire::{self, Session, Trouble};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Заставка когитатора, любая клавиша её пропускает.
const BOOT_SECONDS: f64 = 3.5;
const FRAME: Duration = Duration::from_micros(16_667);

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(text) => {
            println!("{text}");
            return ExitCode::from(2);
        }
    };
    let result = start(args);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("moonfleet: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Как играем.
enum Mode {
    Solo,
    /// Создать игру на этом порту.
    Host(u16),
    /// Подключиться; без адреса игра спросит.
    Join(Option<String>),
    /// Через интернет, по кодам: создать или подключиться.
    Internet {
        host: bool,
    },
}

struct Args {
    config: Option<PathBuf>,
    mode: Mode,
    port: u16,
    trouble: Trouble,
}

const USAGE: &str = "Запуск:
  moonfleet                одиночная кампания
  moonfleet --host         создать игру на двоих
  moonfleet --join АДРЕС   подключиться к созданной игре
  moonfleet --host --internet, moonfleet --join --internet
                           то же через интернет, по кодам
Дополнительно:
  --config ФАЙЛ            другой файл настроек и своя кампания
  --port ЧИСЛО             другой порт у создателя, обычно 7777
  --net-test delay=150,jitter=30,loss=5,cut=20-35
                           нарочно плохая связь: мс, %, секунды от запуска";

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        config: None,
        mode: Mode::Solo,
        port: net::PORT,
        trouble: Trouble::default(),
    };
    let (mut port, mut internet) = (net::PORT, false);
    let mut rest = std::env::args_os().skip(1).peekable();
    while let Some(flag) = rest.next() {
        let text = |v: Option<std::ffi::OsString>| v.and_then(|v| v.into_string().ok());
        match flag.to_str() {
            Some("--config") => args.config = Some(rest.next().ok_or(USAGE)?.into()),
            Some("--host") => args.mode = Mode::Host(port),
            Some("--join") => {
                let address = rest.next_if(|v| !v.to_string_lossy().starts_with("--"));
                args.mode = Mode::Join(text(address));
            }
            Some("--internet") => internet = true,
            Some("--port") => {
                let number = text(rest.next()).and_then(|v| v.parse().ok());
                port = number.filter(|&p| p > 0).ok_or(USAGE)?;
            }
            Some("--net-test") => {
                args.trouble = text(rest.next())
                    .and_then(|v| Trouble::parse(&v))
                    .ok_or(USAGE)?;
            }
            _ => return Err(USAGE.into()),
        }
    }
    if let Mode::Host(p) = &mut args.mode {
        *p = port;
    }
    if internet {
        args.mode = match args.mode {
            Mode::Host(_) => Mode::Internet { host: true },
            Mode::Join(None) => Mode::Internet { host: false },
            _ => return Err(USAGE.into()),
        };
    }
    args.port = port;
    Ok(args)
}

fn start(args: Args) -> Result<(), String> {
    let solo = matches!(args.mode, Mode::Solo);
    let save = if solo {
        save::path(args.config.as_deref())
    } else {
        save::coop_path(args.config.as_deref())
    };
    let (cfg, text) = Config::load_text(args.config)?;
    let session = match args.mode {
        Mode::Solo => None,
        Mode::Host(port) => Some(
            Session::host(port, text, args.trouble)
                .map_err(|e| format!("порт {port} не открылся, игра уже создана? {e}"))?,
        ),
        Mode::Internet { host } => {
            let (door, mate) = swap_codes(host, args.port)?;
            Some(Session::meet(door, mate, text, args.trouble).map_err(|e| e.to_string())?)
        }
        Mode::Join(address) => {
            let address = wire::address(&match address {
                Some(address) => address,
                None => ask_address()?,
            })?;
            Some(Session::join(address, args.trouble).map_err(|e| e.to_string())?)
        }
    };
    run(cfg, save, session).map_err(|e| e.to_string())
}

/// Показывает свой код и ждёт код напарника.
fn swap_codes(host: bool, port: u16) -> Result<(Door, Invite), String> {
    println!("ИГРА ЧЕРЕЗ ИНТЕРНЕТ\n\nУзнаю ваш внешний адрес...");
    let door = Door::open(port, host, reach::SERVERS)?;
    let _keeper = door.keep_open().map_err(|e| e.to_string())?;
    let code = door.me.code();
    println!("\nВаш код:\n\n    {code}\n");
    println!("Отправьте его напарнику, а он пусть отправит вам свой. Окно не закрывайте.");
    println!("Код действует, пока открыто это окно. В нём ваш адрес в сети: только для своих.");
    if door.me.strict {
        println!("\nВаш роутер строгий, соединение может не получиться. Тогда поможет README.");
    }
    loop {
        print!("\nКод напарника: ");
        io::stdout().flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        if io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("код напарника не введён".into());
        }
        let Some(mate) = Invite::find(&line) else {
            if !line.trim().is_empty() {
                println!("Это не код или в нём опечатка. Скопируйте его целиком.");
            }
            continue;
        };
        if mate == door.me {
            println!("Это ваш код, а нужен код напарника.");
        } else if mate.host == host {
            println!("Вы оба выбрали одно и то же: один создаёт игру, другой подключается.");
        } else {
            if mate.strict && door.me.strict {
                println!("У обоих строгие роутеры, скорее всего не соединится. Пробую...");
                std::thread::sleep(Duration::from_secs(3));
            }
            return Ok((door, mate));
        }
    }
}

/// Спрашивает адрес создателя и помнит последний.
fn ask_address() -> Result<String, String> {
    let file = std::env::current_exe()
        .map(|p| p.with_file_name("coop-address.txt"))
        .map_err(|e| e.to_string())?;
    let last = std::fs::read_to_string(&file).unwrap_or_default();
    let last = last.trim();
    print!("Адрес создателя игры");
    if !last.is_empty() {
        print!(" (Enter: {last})");
    }
    print!(": ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let line = line.trim();
    if line.is_empty() {
        return Ok(last.to_string());
    }
    wire::address(line)?;
    // Не запомнился: спросим в следующий раз.
    let _ = std::fs::write(&file, line);
    Ok(line.to_string())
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

fn run(cfg: Config, save_path: Option<PathBuf>, mut session: Option<Session>) -> io::Result<()> {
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
    let mut keeper = match &session {
        None => Keeper::solo(&mut game, save_path),
        Some(s) => Keeper::coop(&mut game, save_path, s.is_guest()),
    };
    if session.is_none() {
        game.boot = BOOT_SECONDS;
    }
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
        if let Some(s) = &mut session {
            s.receive(&mut game);
        }
        for _ in 0..ticks {
            match &mut session {
                Some(s) => s.step(&mut game, input.command()),
                None => game.step(input.command()),
            }
        }
        if let Some(s) = &mut session {
            s.send(&mut game);
        }
        if session.as_ref().is_none_or(Session::ready) {
            keeper.keep(&mut game);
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
    if let Some(s) = &mut session {
        s.close();
    }
    Ok(())
}

/// Записывает кампанию, когда она продвинулась: одиночную и совместную в разные файлы.
struct Keeper {
    path: Option<PathBuf>,
    solo: Option<save::Save>,
    coop: Option<save::CoopSave>,
}

impl Keeper {
    fn solo(game: &mut Game, path: Option<PathBuf>) -> Keeper {
        let stored = path.as_deref().map_or(Ok(None), save::load);
        match &stored {
            Ok(Some(save)) => game.resume(save),
            _ => game.begin_campaign(),
        }
        if stored.is_err() {
            game.report(BROKEN);
        }
        Keeper {
            path,
            solo: stored.ok().flatten(),
            coop: None,
        }
    }

    fn coop(game: &mut Game, path: Option<PathBuf>, guest: bool) -> Keeper {
        let stored = path.as_deref().map_or(Ok(None), save::load_coop);
        game.guest = guest;
        if let (true, Ok(Some(save))) = (guest, &stored) {
            game.looks = save.looks;
        }
        if !guest {
            game.open_seat();
            match &stored {
                Ok(Some(save)) => game.coop_resume(save),
                _ => game.begin_campaign(),
            }
        }
        if stored.is_err() {
            game.tell(BROKEN);
        }
        Keeper {
            path,
            solo: None,
            coop: stored.ok().flatten(),
        }
    }

    fn keep(&mut self, game: &mut Game) {
        let Some(path) = &self.path else { return };
        let (solo, coop) = (game.save(), game.coop_save());
        let mut done = Ok(());
        if solo != self.solo {
            done = solo.iter().try_for_each(|s| save::store(path, s));
            self.solo = solo;
        }
        if coop != self.coop {
            // Чужая кампания не должна затереть свою, поэтому прежняя откладывается.
            done = (coop.iter()).try_for_each(|s| save::store_coop(path, s));
            self.coop = coop;
        }
        if done.is_err() {
            game.tell("КАМПАНИЯ НЕ СОХРАНИЛАСЬ");
        }
    }
}

const BROKEN: &str = "СОХРАНЕНИЕ ИСПОРЧЕНО, НАЧИНАЕМ ЗАНОВО";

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
    let silent = game.muted || game.paused || game.hold.is_some() || game.boot > 0.0 || !fighting;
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
