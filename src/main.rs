use crossterm::event::{
    self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture, Event,
    KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};
use moonfleet::audio::{Audio, Cue, Sound};
use moonfleet::clipboard;
use moonfleet::config::{Config, Pixels};
use moonfleet::deck::{self, Deck, Look};
use moonfleet::dock::{Dock, Done, Purse};
use moonfleet::drill::Drill;
use moonfleet::film::{self, Film};
use moonfleet::game::{Game, Stage};
use moonfleet::input::{shift_down, Input, Key};
use moonfleet::menu::{Code, Menu, Order, Page};
use moonfleet::music::{Mood, Music};
use moonfleet::net;
use moonfleet::physics::{Clock, Command, DT};
use moonfleet::reach::{self, Door, Invite};
use moonfleet::render::{Renderer, Slip};
use moonfleet::save::{self, Slot, SLOTS};
use moonfleet::screen::{Buffer, Printer};
use moonfleet::settings::{self, Settings};
use moonfleet::title::{self, Title};
use moonfleet::ui;
use moonfleet::update::{self, Updater};
use moonfleet::wire::{self, Session, Trouble};
use moonfleet::yard;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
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
    if args.check {
        // Так обновление пробует новую игру: запускается ли она и подходят ли ей настройки.
        return match Config::load(args.config) {
            Ok(_) => {
                println!("{}", update::VERSION);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("moonfleet: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let result = start(args).and_then(|again| again.map_or(Ok(()), relaunch));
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
    check: bool,
}

const USAGE: &str = "Запуск:
  moonfleet                главное меню
  moonfleet --host         создать игру на двоих
  moonfleet --join АДРЕС   подключиться к созданной игре
  moonfleet --host --internet, moonfleet --join --internet
                           то же через интернет, по кодам
Дополнительно:
  --config ФАЙЛ            другой файл настроек и своя кампания
  --check                  проверить настройки и показать версию
  --port ЧИСЛО             другой порт у создателя, обычно 7777
  --net-test delay=150,jitter=30,loss=5,cut=20-35
                           нарочно плохая связь: мс, %, секунды от запуска";

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        config: None,
        mode: Mode::Solo,
        port: net::PORT,
        trouble: Trouble::default(),
        check: false,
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
            Some("--check") => args.check = true,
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

/// Открывает обновлённую игру с теми же параметрами.
fn relaunch(exe: PathBuf) -> Result<(), String> {
    let mut next = std::process::Command::new(exe);
    next.args(std::env::args_os().skip(1));
    let fail = |e: io::Error| format!("обновлённая игра не открылась, запустите её сами: {e}");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(fail(next.exec()))
    }
    // Ждём её конца, иначе терминал решит, что игра закрыта.
    #[cfg(not(unix))]
    next.status().map(|_| ()).map_err(fail)
}

/// Путь в ответе: игра обновилась и просит открыть её заново.
fn start(args: Args) -> Result<Option<PathBuf>, String> {
    let (cfg, text) = Config::load_text(args.config.clone())?;
    let session = match args.mode {
        Mode::Solo => None,
        Mode::Host(port) => Some(
            Session::host(port, text.clone(), args.trouble)
                .map_err(|e| format!("порт {port} не открылся, игра уже создана? {e}"))?,
        ),
        Mode::Internet { host } => {
            let (door, mate) = swap_codes(host, args.port)?;
            let session = Session::meet(door, mate, text.clone(), args.trouble);
            Some(session.map_err(|e| e.to_string())?)
        }
        Mode::Join(address) => {
            let address = wire::address(&match address {
                Some(address) => address,
                None => ask_address()?,
            })?;
            Some(Session::join(address, args.trouble).map_err(|e| e.to_string())?)
        }
    };
    let build = |view| {
        let mut app = App::new(cfg, text, args.config, (args.port, args.trouble), view);
        match session {
            Some(session) => app.play_coop(session),
            None => {
                app.open_menu();
                app.premiere();
            }
        }
        app
    };
    run(build).map_err(|e| e.to_string())
}

/// Подходят ли коды друг другу.
fn fits(me: &Invite, mate: &Invite) -> Result<(), String> {
    if mate == me {
        Err("Это ваш код, а нужен код напарника.".into())
    } else if mate.host == me.host {
        Err("Вы оба выбрали одно и то же: один создаёт игру, другой подключается.".into())
    } else {
        Ok(())
    }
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
        if let Err(why) = fits(&door.me, &mate) {
            println!("{why}");
        } else {
            if mate.strict && door.me.strict {
                println!("У обоих строгие роутеры, скорее всего не соединится. Пробую...");
                std::thread::sleep(Duration::from_secs(3));
            }
            return Ok((door, mate));
        }
    }
}

fn address_file() -> Option<PathBuf> {
    Some(
        std::env::current_exe()
            .ok()?
            .with_file_name("coop-address.txt"),
    )
}

fn last_address() -> String {
    let text = address_file().and_then(|f| std::fs::read_to_string(f).ok());
    text.unwrap_or_default().trim().to_string()
}

fn remember_address(address: &str) {
    if let Some(file) = address_file() {
        // Не запомнился: спросим в следующий раз.
        let _ = std::fs::write(file, address);
    }
}

/// Спрашивает адрес создателя и помнит последний.
fn ask_address() -> Result<String, String> {
    let last = last_address();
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
        return Ok(last);
    }
    wire::address(line)?;
    remember_address(line);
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
    let _ = execute!(
        io::stdout(),
        event::PopKeyboardEnhancementFlags,
        event::DisableBracketedPaste
    );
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
    // Вставка приходит одним куском, а не нажатиями.
    let _ = execute!(io::stdout(), event::EnableBracketedPaste);
    use event::KeyboardEnhancementFlags as F;
    if !terminal::supports_keyboard_enhancement().unwrap_or(false) {
        return false;
    }
    let flags =
        F::DISAMBIGUATE_ESCAPE_CODES | F::REPORT_EVENT_TYPES | F::REPORT_ALL_KEYS_AS_ESCAPE_CODES;
    execute!(io::stdout(), event::PushKeyboardEnhancementFlags(flags)).is_ok()
}

/// Игра вместе с меню вокруг неё.
struct App {
    cfg: Config,
    /// Текст `config.toml`: его получает второй игрок.
    text: String,
    config: Option<PathBuf>,
    port: u16,
    trouble: Trouble,
    settings: Settings,
    /// Что выбрать, когда пиксели «сами».
    fitting: Pixels,
    audio: Option<Audio>,
    music: Option<Music>,
    game: Game,
    /// Идёт игра, а не картинка главного меню.
    playing: bool,
    menu: Option<Menu>,
    /// Вступительный ролик, поверх всего остального.
    film: Option<Film>,
    dock: Option<Dock>,
    /// Мостик живёт, пока открыта игра: вещи и разговоры остаются как были.
    deck: Deck,
    /// Последний выбор в тренировочном ангаре.
    drill: Drill,
    /// Игрок сейчас на мостике.
    aboard: bool,
    /// Верфь или мостик открыты прямо из игры: закрыть вместе с меню.
    quick: bool,
    slot: Option<usize>,
    keeper: Option<Keeper>,
    session: Option<Session>,
    /// Узнаём свой внешний адрес.
    opening: Option<Receiver<Result<Door, String>>>,
    door: Option<(Door, reach::Keeper)>,
    /// Меню поставило общую паузу и само её снимет.
    held: bool,
    /// Пауза ещё в пути от создателя: снять, когда придёт.
    release: Option<Instant>,
    updater: Updater,
    /// После выхода открыть обновлённую игру.
    restart: bool,
    /// Идёт ли бой, стоит ли игра из-за связи и с какого мига это так.
    screen: (bool, bool),
    scene: Instant,
}

/// Вдвоём разговор пропускают оба, и запоздалый Esc приходит уже в бою или в миг заминки связи:
/// меню он не открывает.
const CALM: Duration = Duration::from_secs(1);
/// Дольше общую паузу из сети не ждём.
const PAUSE_TRAVEL: Duration = Duration::from_secs(2);

impl App {
    fn new(
        cfg: Config,
        text: String,
        config: Option<PathBuf>,
        (port, trouble): (u16, Trouble),
        view: (usize, usize),
    ) -> App {
        let file = settings::path(config.as_deref());
        let settings = match file {
            Some(file) => Settings::load(&file, &cfg),
            None => Settings::new(&cfg),
        };
        let audio = Audio::open(0.0);
        let music = audio.as_ref().and_then(|a| {
            let music = Music::start(&cfg.sound)?;
            a.connect(music.ring.clone());
            Some(music)
        });
        // В ангаре сразу предлагаем лучевое орудие: в кампании на него ещё копить.
        let drill = Drill {
            ship: cfg.ships.len().min(2) - 1,
            weapon: cfg.weapons.iter().position(|w| w.gun.beam > 0.0),
            ..Drill::default()
        };
        let mut app = App {
            game: Game::new(cfg.clone(), view),
            cfg,
            text,
            config,
            port,
            trouble,
            settings,
            fitting: detect_pixels(),
            audio,
            music,
            playing: false,
            menu: None,
            film: None,
            dock: None,
            deck: Deck::new(),
            drill,
            aboard: false,
            quick: false,
            slot: None,
            keeper: None,
            session: None,
            opening: None,
            door: None,
            held: false,
            release: None,
            updater: Updater::new(),
            restart: false,
            screen: (false, false),
            scene: Instant::now(),
        };
        if app.settings.updates {
            app.updater.check();
        }
        app.renew();
        app
    }

    /// Чистая игра с настройками игрока.
    fn renew(&mut self) {
        let muted = self.game.muted;
        self.game = Game::new(self.cfg.clone(), self.game.view);
        self.game.muted = muted;
        self.game.voice = self.audio.is_some();
        (self.slot, self.keeper) = (None, None);
        (self.held, self.release) = (false, None);
        self.apply();
    }

    fn pixels(&self) -> Pixels {
        match self.settings.pixels {
            Pixels::Auto => self.fitting,
            chosen => chosen,
        }
    }

    fn apply(&mut self) {
        self.game.pixels = self.pixels();
        (self.game.zoom, self.game.mono) = (self.settings.zoom, self.settings.mono);
        self.game.livery = self.settings.livery;
        self.game.designs = self.settings.designs.clone();
        self.game.fps = self.settings.fps.then(|| self.game.fps.unwrap_or(0.0));
    }

    /// Запоминает то, что игрок поменял клавишами прямо в игре.
    fn remember(&mut self) {
        let old = self.settings.clone();
        if self.game.pixels != self.pixels() {
            self.settings.pixels = self.game.pixels;
        }
        let s = &mut self.settings;
        (s.zoom, s.mono) = (self.game.zoom, self.game.mono);
        s.fps = self.game.fps.is_some();
        if *s != old {
            self.write_settings();
        }
    }

    fn write_settings(&mut self) {
        let Some(file) = settings::path(self.config.as_deref()) else {
            return;
        };
        let done = save::store(&file, &self.settings);
        if let Some(menu) = &mut self.menu {
            menu.settings = self.settings.clone();
            if done.is_err() {
                menu.note = "Настройки не записались: папка игры закрыта для записи".into();
            }
        }
    }

    fn slot_path(&self, slot: usize) -> Option<PathBuf> {
        save::slot_path(self.config.as_deref(), slot)
    }

    fn slots(&self) -> Vec<Slot> {
        (0..SLOTS)
            .map(|i| self.slot_path(i).map_or(Slot::Empty, |p| save::peek(&p)))
            .collect()
    }

    fn open_menu(&mut self) {
        let page = if self.playing {
            Page::Pause
        } else {
            Page::Main
        };
        let mut menu = Menu::new(page, self.slots(), self.settings.clone());
        menu.current = self.slot;
        menu.ships = self.game.cfg.ships.iter().map(|s| s.name.clone()).collect();
        menu.ship = self.game.ship_index();
        menu.arms = self.cfg.weapons.iter().map(|w| w.name.clone()).collect();
        menu.foes = self.cfg.enemies.iter().map(|e| e.name.clone()).collect();
        menu.drilling = self.game.drill.is_some();
        menu.news = self.updater.news.clone();
        // В бою корабль могли сменить клавишей.
        menu.drill = self.game.drill.as_ref().map_or(self.drill, |s| s.drill);
        self.menu = Some(menu);
    }

    /// Ролик при запуске, а если он выключен, заставка когитатора.
    fn premiere(&mut self) {
        if !self.settings.intro {
            self.game.boot = BOOT_SECONDS;
            return;
        }
        if let Some(audio) = &self.audio {
            let tape = film::tape();
            audio.volumes(self.settings.volumes().0, 0.0);
            audio.film(Some(tape));
        }
        self.film = Some(Film::new(self.audio.is_some()));
    }

    /// Ролик досмотрели или пропустили: сразу меню.
    fn curtain(&mut self) {
        self.film = None;
        if let Some(audio) = &self.audio {
            audio.film(None);
        }
    }

    /// Любое нажатие пропускает ролик. false: ролика нет.
    fn skip_film(&mut self, pressed: bool) -> bool {
        let Some(film) = &self.film else {
            return false;
        };
        if pressed && film.listens() {
            self.curtain();
        }
        true
    }

    /// Верфь поверх меню. Из игры меню открывается только ради неё.
    fn open_dock(&mut self) {
        // С мостика на верфь ходят, не покидая мостика.
        if !self.aboard {
            self.quick = self.menu.is_none();
        }
        if self.menu.is_none() {
            self.open_menu();
        }
        let ship = self.menu.as_ref().map_or(0, |m| m.ship);
        self.lay_keel(ship);
    }

    fn lay_keel(&mut self, ship: usize) {
        let game = &self.game;
        let purse = (self.playing && game.campaign).then_some(Purse {
            trophies: game.trophies,
            invested: game.invested,
        });
        // Корабль и настройки боя у второго игрока от создателя.
        let ship = if self.playing {
            game.ship_index()
        } else {
            ship
        };
        let design = self.settings.designs.get(&game.cfg.ships[ship].name);
        self.dock = Some(Dock::new(&game.cfg, ship, design, self.playing, purse));
    }

    /// Мостик поверх меню, как и верфь.
    fn board(&mut self) {
        self.quick = self.menu.is_none();
        if self.quick {
            self.open_menu();
        }
        let past = self.menu.as_ref().map_or(0, Menu::progress);
        let wave = if self.playing { self.game.wave } else { past };
        self.deck.enter(wave);
        self.aboard = true;
    }

    /// Мостик на экране: верфи поверх него нет.
    fn strolling(&self) -> bool {
        self.aboard && self.dock.is_none() && self.menu.is_some()
    }

    fn after_deck(&mut self, done: Option<deck::Done>) {
        match done {
            None => {}
            Some(deck::Done::Yard) => self.open_dock(),
            Some(deck::Done::Leave) => {
                self.aboard = false;
                if self.quick {
                    self.close_menu();
                }
            }
        }
    }

    /// Верфь на экране; из неё можно уйти в раскраску и вернуться.
    fn docked(&self) -> bool {
        let painting = |m: &Menu| m.page() == Page::Hangar;
        self.dock.is_some() && !self.menu.as_ref().is_some_and(painting)
    }

    /// Щелчки верфи, смена корабля и выход из неё.
    fn after_dock(&mut self, was: usize, done: Option<Done>) {
        let Some(dock) = &mut self.dock else { return };
        let (ship, clicked) = (dock.ship, std::mem::take(&mut dock.clicked));
        if clicked && !self.game.muted {
            if let Some(audio) = &self.audio {
                audio.play(Cue {
                    sound: Sound::Click,
                    pan: 0.0,
                    gain: 0.8,
                });
            }
        }
        if let Some(menu) = &mut self.menu {
            menu.ship = ship;
        }
        if ship != was {
            self.lay_keel(ship);
        }
        match done {
            None => return,
            Some(Done::Paint) => {
                if let Some(menu) = &mut self.menu {
                    menu.open(Page::Hangar);
                }
                return;
            }
            Some(Done::Leave) => {}
            Some(Done::Build { ship, art }) => {
                let base = &self.game.cfg.ships[ship];
                if yard::stock(base, &art) {
                    self.settings.designs.remove(&base.name);
                } else {
                    self.settings.designs.insert(base.name.clone(), art);
                }
                self.apply();
                self.write_settings();
                if let Some(s) = &self.game.drill {
                    // Чертёж смотрят со своими орудиями, а не с пробными.
                    let weapon = None;
                    let drill = Drill { weapon, ..s.drill };
                    self.game.set_drill(drill);
                } else if self.playing {
                    self.game.order_refit();
                }
            }
        }
        self.dock = None;
        if self.quick && !self.aboard {
            self.close_menu();
        }
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.dock = None;
        self.aboard = false;
        (self.door, self.opening) = (None, None);
        if std::mem::take(&mut self.held) {
            self.release = Some(Instant::now() + PAUSE_TRAVEL);
        }
    }

    fn leave(&mut self) {
        if let Some(mut s) = self.session.take() {
            s.close();
        }
        self.close_menu();
        self.playing = false;
        self.renew();
        self.open_menu();
    }

    fn play_solo(&mut self, slot: usize, fresh: bool) -> Result<(), String> {
        let path = self.slot_path(slot);
        if let Some(path) = path.as_deref().filter(|_| fresh) {
            save::set_aside(path)
                .map_err(|e| format!("Прежняя кампания не отложилась, не начинаю: {e}"))?;
        }
        self.renew();
        self.keeper = Some(Keeper::solo(&mut self.game, path));
        self.slot = Some(slot);
        self.playing = true;
        self.close_menu();
        Ok(())
    }

    /// Тренировка в ангаре: без кампании и без сохранений. Идущая начинается заново.
    fn practise(&mut self, drill: Drill) {
        if self.game.drill.is_some() {
            self.game.set_drill(drill);
        } else {
            self.renew();
            self.game.enter_hall(drill);
            self.playing = true;
        }
        self.drill = drill;
        self.close_menu();
    }

    fn play_coop(&mut self, session: Session) {
        self.renew();
        let path = save::coop_path(self.config.as_deref());
        self.keeper = Some(Keeper::coop(&mut self.game, path, session.is_guest()));
        self.session = Some(session);
        self.playing = true;
        self.close_menu();
    }

    fn host(&mut self) -> Result<(), String> {
        let session = Session::host(self.port, self.text.clone(), self.trouble)
            .map_err(|e| format!("Порт {} не открылся, игра уже создана? {e}", self.port))?;
        self.play_coop(session);
        Ok(())
    }

    fn join(&mut self, address: &str) -> Result<(), String> {
        let to = wire::address(address)?;
        let session = Session::join(to, self.trouble).map_err(|e| e.to_string())?;
        // Со своим --config это проба или вторая кампания: обычный адрес не трогаем.
        if self.config.is_none() {
            remember_address(address.trim());
        }
        self.play_coop(session);
        Ok(())
    }

    fn meet(&mut self, text: &str) -> Result<(), String> {
        let Some((door, _)) = &self.door else {
            return Err("Сначала дождитесь своего кода".into());
        };
        let mate =
            Invite::find(text).ok_or("Это не код или в нём опечатка. Скопируйте его целиком.")?;
        fits(&door.me, &mate)?;
        if let Some((door, _)) = self.door.take() {
            let session = Session::meet(door, mate, self.text.clone(), self.trouble)
                .map_err(|e| e.to_string())?;
            self.play_coop(session);
        }
        Ok(())
    }

    /// Выполняет просьбу меню. Не вышло: причина видна там же.
    fn obey(&mut self, order: Order) {
        let done = match order {
            Order::Play { slot, fresh } => self.play_solo(slot, fresh),
            Order::Store(slot) => self.store(slot),
            Order::Host => self.host(),
            Order::Join(address) => self.join(&address),
            Order::Meet(code) => self.meet(&code),
            Order::Resume => {
                self.close_menu();
                Ok(())
            }
            Order::Title => {
                self.leave();
                Ok(())
            }
            Order::Exit => {
                self.game.quit = true;
                Ok(())
            }
            Order::OpenDoor { host } => {
                self.open_door(host);
                Ok(())
            }
            Order::CopyCode => match &self.door {
                Some((door, _)) if clipboard::write(&door.me.code()) => {
                    self.note("Код скопирован, отправьте его напарнику");
                    Ok(())
                }
                Some(_) => Err("Не скопировалось: выделите код мышью с зажатым Shift".into()),
                None => Err("Кода ещё нет".into()),
            },
            Order::Paste => match (clipboard::read(), &mut self.menu) {
                (Some(text), Some(menu)) => {
                    menu.field.clear();
                    menu.paste(text.trim());
                    Ok(())
                }
                _ if cfg!(windows) => Err("В буфере обмена нет текста".into()),
                _ => Err("Не вставилось: вставьте клавишами терминала, Ctrl+Shift+V".into()),
            },
            Order::Tune => {
                if let Some(menu) = &self.menu {
                    self.settings = menu.settings.clone();
                }
                self.apply();
                self.write_settings();
                Ok(())
            }
            Order::Yard => {
                self.open_dock();
                Ok(())
            }
            Order::Bridge => {
                self.board();
                Ok(())
            }
            Order::Drill(drill) => {
                self.practise(drill);
                Ok(())
            }
            Order::NextTrack => {
                if let Some(music) = &self.music {
                    music.skip();
                }
                Ok(())
            }
            Order::CheckUpdate => {
                self.updater.check();
                Ok(())
            }
            Order::Update => {
                self.updater.install();
                Ok(())
            }
            Order::Restart => {
                (self.restart, self.game.quit) = (true, true);
                Ok(())
            }
            Order::Press(key) => {
                self.game.press(key);
                Ok(())
            }
        };
        if let Err(why) = done {
            self.note(&why);
        }
    }

    fn note(&mut self, text: &str) {
        if let Some(menu) = &mut self.menu {
            menu.note = text.into();
        }
    }

    /// Копия кампании в ячейку. Дальше игра пишется в прежнюю.
    fn store(&mut self, slot: usize) -> Result<(), String> {
        let (Some(save), Some(path)) = (self.game.save(), self.slot_path(slot)) else {
            return Err("Сейчас сохранять нечего".into());
        };
        if self.slot != Some(slot) {
            save::set_aside(&path)?;
        }
        save::store(&path, &save)?;
        let slots = self.slots();
        if let Some(menu) = &mut self.menu {
            menu.slots = slots;
        }
        self.note(&format!("Сохранено в ячейку {}", slot + 1));
        Ok(())
    }

    fn open_door(&mut self, host: bool) {
        self.door = None;
        let (send, receive) = mpsc::channel();
        let port = self.port;
        std::thread::spawn(move || {
            // Меню закрыли, не дождавшись: код уже никому не нужен.
            let _ = send.send(Door::open(port, host, reach::SERVERS));
        });
        self.opening = Some(receive);
    }

    /// Готов ли код для игры через интернет.
    fn check_door(&mut self) {
        let Some(menu) = &mut self.menu else { return };
        if !matches!(menu.page(), Page::Internet { .. }) {
            (self.door, self.opening) = (None, None);
            return;
        }
        let Some(result) = self.opening.as_ref().and_then(|r| r.try_recv().ok()) else {
            return;
        };
        self.opening = None;
        let kept = result.and_then(|door| {
            let keeper = door.keep_open().map_err(|e| e.to_string())?;
            Ok((door, keeper))
        });
        match kept {
            Ok((door, keeper)) => {
                menu.code = Code::Ready {
                    code: door.me.code(),
                    strict: door.me.strict,
                };
                self.door = Some((door, keeper));
                // Курсор сразу на поле для кода напарника.
                menu.hover(Some(1));
            }
            Err(why) => menu.code = Code::Failed(why),
        }
    }

    fn key(&mut self, ev: KeyEvent, fresh: Option<Key>) {
        if self.film.is_some() && fresh == Some(Key::Abort) {
            self.game.quit = true;
            return;
        }
        if self.skip_film(ev.kind != KeyEventKind::Release) {
            return;
        }
        if self.strolling() {
            match fresh {
                Some(Key::Abort) => self.game.quit = true,
                Some(key @ (Key::Mute | Key::Mono | Key::Pixels | Key::Fps)) => {
                    self.game.press(key)
                }
                _ if ev.kind == KeyEventKind::Release => {}
                _ => {
                    let done = self.deck.press(ev.code, fresh.is_some());
                    self.after_deck(done);
                }
            }
            return;
        }
        if let Some(menu) = &mut self.menu {
            if self.game.boot > 0.0 {
                match fresh {
                    Some(Key::Abort) => self.game.quit = true,
                    Some(_) => self.game.boot = 0.0,
                    None => {}
                }
                return;
            }
            if ev.kind == KeyEventKind::Release {
                return;
            }
            if self.dock.is_some() && menu.page() != Page::Hangar {
                if fresh == Some(Key::Abort) {
                    self.game.quit = true;
                } else if let Some(dock) = &mut self.dock {
                    let was = dock.ship;
                    let done = dock.press(ev.code, fresh.is_some());
                    self.after_dock(was, done);
                }
                return;
            }
            let was = menu.chosen();
            let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);
            let order = menu.press(ev.code, ctrl, fresh);
            self.click(was);
            if let Some(order) = order {
                self.obey(order);
            }
            self.enter_page();
            return;
        }
        let Some(key) = fresh else { return };
        // Сцена могла смениться в прошлом кадре уже после `watch`.
        self.watch();
        let (fight, held_up) = self.screen;
        match key {
            Key::Quit if (fight || held_up) && self.scene.elapsed() < CALM => {}
            Key::Quit if fight || held_up => self.open_menu(),
            Key::Menu => self.open_menu(),
            Key::Training if self.game.drill.is_some() => {
                self.open_menu();
                if let Some(menu) = &mut self.menu {
                    menu.open(Page::Drill);
                }
            }
            Key::Yard => self.open_dock(),
            Key::Bridge => self.board(),
            _ => self.game.press(key),
        }
    }

    /// Щелчок, когда выбор в меню сдвинулся.
    fn click(&self, was: usize) {
        let moved = self.menu.as_ref().is_some_and(|m| m.chosen() != was);
        if let Some(audio) = self.audio.as_ref().filter(|_| moved && !self.game.muted) {
            audio.play(Cue {
                sound: Sound::Click,
                pan: 0.0,
                gain: 0.8,
            });
        }
    }

    /// Открыли ввод адреса: подставляем прошлый.
    fn enter_page(&mut self) {
        if let Some(menu) = &mut self.menu {
            let usual = self.config.is_none() && menu.page() == Page::Address;
            if usual && menu.field.is_empty() && menu.note.is_empty() {
                menu.field = last_address();
            }
        }
    }

    /// Мышь в меню. false: меню нет, разбирает игра.
    fn mouse(&mut self, kind: MouseEventKind) -> bool {
        if self.skip_film(matches!(kind, MouseEventKind::Down(_))) {
            return true;
        }
        if self.strolling() {
            let done = self.deck.mouse(kind, self.game.view, self.game.aim);
            self.after_deck(done);
            return true;
        }
        let Some(menu) = &mut self.menu else {
            return false;
        };
        let down = matches!(kind, MouseEventKind::Down(_));
        if self.game.boot > 0.0 {
            if down {
                self.game.boot = 0.0;
            }
            return true;
        }
        if let Some(dock) = self.dock.as_mut().filter(|_| menu.page() != Page::Hangar) {
            let was = dock.ship;
            dock.mouse(kind, self.game.view, self.game.aim);
            self.after_dock(was, None);
            return true;
        }
        if down && title::on_notice(menu, self.game.view, self.game.aim, self.playing) {
            menu.open(Page::About);
            return true;
        }
        let was = menu.chosen();
        let row = title::row_at(menu, self.game.view, self.game.aim, self.playing);
        menu.hover(row);
        let order = match kind {
            MouseEventKind::Down(MouseButton::Left) if row == Some(menu.chosen()) => menu.go(),
            MouseEventKind::Down(MouseButton::Right) if menu.typing() => Some(Order::Paste),
            MouseEventKind::ScrollUp => menu.turn(true),
            MouseEventKind::ScrollDown => menu.turn(false),
            _ => None,
        };
        self.click(was);
        if let Some(order) = order {
            self.obey(order);
        }
        self.enter_page();
        true
    }

    /// Замечает, когда сменилась сцена.
    fn watch(&mut self) {
        let fight = matches!(self.game.stage, Stage::Fight);
        let screen = (fight, self.game.hold.is_some());
        if self.screen != screen {
            (self.screen, self.scene) = (screen, Instant::now());
        }
    }

    /// Время идёт: бой, сеть или картинка меню.
    fn tick(&mut self, ticks: u32, cmd: Command) {
        self.check_door();
        self.updater.poll();
        if let Some(menu) = &mut self.menu {
            menu.news = self.updater.news.clone();
        }
        if self.film.as_ref().is_some_and(Film::over) {
            self.curtain();
        }
        if self.strolling() {
            let stick = (cmd.thrust.x, cmd.thrust.y);
            self.deck.step(ticks as f64 * DT, stick, cmd.boost);
        }
        let still = self.menu.is_some();
        let cmd = if still { Command::default() } else { cmd };
        if !self.playing {
            let dt = ticks as f64 * DT;
            self.game.time += dt;
            self.game.boot -= dt;
            return;
        }
        self.watch();
        // Меню посреди общего боя: бой стоит, пока оно открыто.
        let running = self.screen == (true, false) && !self.game.paused;
        if still && self.session.is_some() && running && !self.held {
            self.held = true;
            self.game.press(Key::Pause);
        }
        let game = &mut self.game;
        match &mut self.session {
            Some(s) => {
                s.receive(game);
                (0..ticks).for_each(|_| s.step(game, cmd));
                if self.release.is_some_and(|until| Instant::now() > until) {
                    self.release = None;
                }
                if game.paused && self.release.take().is_some() {
                    game.press(Key::Pause);
                }
                s.send(game);
            }
            None if still => {}
            None => (0..ticks).for_each(|_| game.step(cmd)),
        }
        if self.session.as_ref().is_none_or(Session::ready) {
            if let Some(keeper) = &mut self.keeper {
                keeper.keep(game);
            }
        }
    }

    /// Отдаёт накопленные звуки, гул двигателей и пожелания к музыке.
    fn sound(&mut self) {
        let mut cues = std::mem::take(&mut self.game.cues);
        cues.append(&mut self.deck.cues);
        let Some(audio) = &self.audio else { return };
        let game = &self.game;
        let fighting = self.playing && matches!(game.stage, Stage::Fight);
        let stopped = game.paused || game.hold.is_some() || self.menu.is_some();
        let silent = game.muted || stopped || !fighting;
        let engines = &game.ship.engines[..game.ship.design.main_engines];
        let level = engines.iter().map(|e| e.level).sum::<f64>() / engines.len().max(1) as f64;
        audio.engine(if silent { 0.0 } else { level as f32 }, game.ship.boosting);
        if !game.muted {
            cues.into_iter().for_each(|c| audio.play(c));
        }
        let (music, effects) = self.settings.volumes();
        // В паузе музыка тише, но в настройках громкость слышно как есть.
        let tuning = matches!(self.menu.as_ref().map(Menu::page), Some(Page::Settings));
        let hush = match () {
            _ if game.muted => 0.0,
            _ if self.playing && stopped && !tuning && !self.aboard => 0.45,
            _ => 1.0,
        };
        audio.volumes(music * hush, effects);
        if let Some(player) = &self.music {
            player.play(self.mood(), game.wave);
            if let Some(menu) = &mut self.menu {
                menu.track = Some(player.title());
            }
        }
    }

    fn mood(&self) -> Mood {
        let game = &self.game;
        let waves = &game.cfg.battle.waves;
        match game.stage {
            _ if self.aboard => Mood::Calm,
            _ if !self.playing => Mood::Menu,
            Stage::Talk(_) | Stage::Forge(_) => Mood::Calm,
            Stage::Fight if game.wave == 0 || waves.is_empty() => Mood::Battle,
            Stage::Fight => {
                let wave = &waves[(game.wave - 1) % waves.len()];
                let flagship = |&i: &usize| game.cfg.enemies[i - 1].hangar.is_some();
                if wave.iter().any(flagship) {
                    Mood::Boss
                } else {
                    Mood::Battle
                }
            }
        }
    }
}

fn run(app: impl FnOnce((usize, usize)) -> App) -> io::Result<Option<PathBuf>> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    let _guard = TerminalGuard::enter()?;
    let _timer = FineTimer::new();
    let releases = enable_releases();
    if !releases && !confirm_fallback()? {
        return Ok(None);
    }

    let (w, h) = terminal::size()?;
    let mut app = app((w as usize, h as usize));
    let mut renderer = Renderer::default();
    let mut cover = Title::default();
    let mut slip = Slip::default();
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

    while !app.game.quit {
        // Ждём кадра, сразу разбирая ввод.
        loop {
            let wait = next_frame.saturating_duration_since(Instant::now());
            if !event::poll(wait)? {
                break;
            }
            match event::read()? {
                Event::Key(ev) => {
                    let fresh = input.key(ev, Instant::now());
                    app.key(ev, fresh);
                }
                Event::Mouse(m) => {
                    app.game.aim = (m.column, m.row);
                    let taken = app.mouse(m.kind);
                    let game = &mut app.game;
                    if !taken {
                        game.hover();
                    }
                    match m.kind {
                        _ if taken => mouse_held = false,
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
                    app.game.view = (w as usize, h as usize);
                    frame = Buffer::new(w as usize, h as usize);
                    screen.refresh();
                }
                Event::Paste(text) => {
                    if let Some(menu) = app.menu.as_mut().filter(|m| m.typing()) {
                        menu.field.clear();
                        menu.paste(text.trim());
                    }
                }
            }
            if Instant::now() >= next_frame {
                break;
            }
        }
        let now = Instant::now();
        next_frame = (next_frame + FRAME).max(now);
        input.expire(now);
        app.game.trigger = app.menu.is_none() && (mouse_held || input.firing());
        input.set_shift(focused && shift_down());

        let ticks = clock.advance(now - last);
        last = now;
        app.tick(ticks, input.command());
        app.remember();
        app.sound();
        if (app.playing && !app.aboard) || app.game.boot > 0.0 {
            renderer.draw(&app.game, &mut frame);
        }
        let (pixels, mono) = (app.game.pixels, app.game.mono);
        if let Some(film) = &mut app.film {
            film.draw(pixels, mono, &mut frame);
        } else if app.strolling() {
            let look = Look {
                looks: app.game.looks,
                pixels: app.game.pixels,
                mono: app.game.mono,
            };
            app.deck.draw(look, &mut frame);
            if let Some(fps) = app.game.fps {
                let at = frame.w as i64 - 9;
                frame.text(at, 0, &format!("FPS {fps:>3.0}"), ui::MID);
            }
        } else if let Some(menu) = app.menu.as_ref().filter(|_| app.game.boot <= 0.0) {
            match app.dock.as_ref().filter(|_| app.docked()) {
                Some(dock) => dock.draw(&app.game, &mut slip, &mut frame),
                None => cover.draw(menu, &app.game, app.playing, &mut frame),
            }
        }
        screen.show(&mut frame)?;
        frames += 1;
        let passed = (now - counted).as_secs_f64();
        if passed >= 0.5 {
            app.game.fps = app.game.fps.map(|_| frames as f64 / passed);
            (counted, frames) = (now, 0);
        }
    }
    if let Some(s) = &mut app.session {
        s.close();
    }
    Ok(app.updater.exe.take().filter(|_| app.restart))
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
        || ["xterm-kitty", "xterm-ghostty", "foot"]
            .iter()
            .any(|name| term.starts_with(name))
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

/// Предупреждает, что управление будет хуже. false: игрок передумал.
fn confirm_fallback() -> io::Result<bool> {
    use crossterm::event::KeyCode;
    let mut out = io::stdout();
    for (y, line) in [
        "Этот терминал не сообщает об отпускании клавиш.",
        "Тяга будет выключаться с задержкой 0.6 с, а несколько клавиш сразу могут не сработать.",
        if cfg!(windows) {
            "Лучше запустить игру в Windows Terminal."
        } else {
            "Лучше запустить игру в kitty, Ghostty, foot или Alacritty."
        },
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
