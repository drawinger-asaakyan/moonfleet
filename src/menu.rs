//! Главное меню и пауза: страницы, выбор, ввод. О терминале и сети не знает, просит через `Order`.

use crate::config::{Pixels, ZOOM_STEPS};
use crate::drill::{Conduct, Drill, MOST_FOES};
use crate::input::Key;
use crate::livery::{Livery, PARTS};
use crate::save::{Slot, SLOTS};
use crate::settings::{Settings, LOUDEST};
use crate::update::{self, News};
use crossterm::event::KeyCode;

/// Зачем открыт список ячеек.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    New,
    Load,
    Store,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Main,
    Pause,
    Slots(Why),
    /// Ячейка занята: точно?
    Sure(Why, usize),
    Coop,
    Address,
    Internet {
        host: bool,
    },
    Settings,
    Controls,
    /// Раскраска корабля.
    Hangar,
    /// Тренировочный ангар: корабль, орудие, враги.
    Drill,
    /// Об игре: версия и обновление.
    About,
}

/// О чём меню просит игру.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Play {
        slot: usize,
        fresh: bool,
    },
    Store(usize),
    Resume,
    Title,
    Exit,
    Host,
    Join(String),
    /// Узнать свой код для игры через интернет.
    OpenDoor {
        host: bool,
    },
    Meet(String),
    CopyCode,
    Paste,
    /// Настройки поменялись.
    Tune,
    NextTrack,
    /// Верфь: сборка корабля.
    Yard,
    /// Мостик: прогулка и разговоры.
    Bridge,
    /// Начать тренировку или сменить в ней мишени.
    Drill(Drill),
    /// Узнать, нет ли новой версии.
    CheckUpdate,
    Update,
    /// Закрыть игру и открыть обновлённую.
    Restart,
    /// Обычная клавиша игры: звук, пиксели, зелёный экран.
    Press(Key),
}

/// Свой код для игры через интернет.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Code {
    #[default]
    Wait,
    Ready {
        code: String,
        strict: bool,
    },
    Failed(String),
}

/// Строка меню. Выбирать можно только те, у которых есть номер.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub row: Option<usize>,
    pub on: bool,
}

/// Что нарисовать.
pub struct Sheet {
    pub title: &'static str,
    pub wide: usize,
    pub lines: Vec<Line>,
}

pub struct Menu {
    /// Открытые страницы и выбранная строка на каждой.
    pages: Vec<(Page, usize)>,
    pub slots: Vec<Slot>,
    /// Ячейка, в которую пишется нынешняя кампания. В кооперативе её нет.
    pub current: Option<usize>,
    pub settings: Settings,
    pub code: Code,
    /// Набранный адрес или код.
    pub field: String,
    pub note: String,
    /// Что играет; `None`: музыки нет.
    pub track: Option<String>,
    /// Названия кораблей и какой сейчас на примерке.
    pub ships: Vec<String>,
    pub ship: usize,
    /// Что выбрано в тренировочном ангаре и идёт ли уже тренировка.
    pub drill: Drill,
    pub drilling: bool,
    /// Названия орудий и врагов.
    pub arms: Vec<String>,
    pub foes: Vec<String>,
    /// Что известно о новой версии.
    pub news: News,
}

/// Напарник может прислать код вместе с сообщением, а не роман.
const FIELD_LIMIT: usize = 400;

const CONTROLS: [&str; 17] = [
    "WASD, стрелки     тяга",
    "Shift, Пробел     форсаж",
    "Мышь              прицел",
    "ЛКМ, E            огонь",
    "ПКМ, Q            ракета",
    "X                 варп-прыжок к прицелу",
    "F                 дух машины держит корабль ровно",
    "1-4               выключить двигатель",
    "Tab               другой корабль, в разговоре другой облик",
    "R                 начать волну заново",
    "T                 учения, в ангаре выбор мишеней",
    "P                 пауза",
    "C                 верфь: собрать и раскрасить корабль",
    "B                 мостик: пройтись и поговорить с экипажем",
    "Колесо, + и -     масштаб",
    "M  V  G  F3       звук, зелёный экран, пиксели, FPS",
    "Esc в бою, F1     меню",
];

impl Menu {
    pub fn new(page: Page, slots: Vec<Slot>, settings: Settings) -> Menu {
        let mut menu = Menu {
            pages: Vec::new(),
            slots,
            current: None,
            settings,
            code: Code::Wait,
            field: String::new(),
            note: String::new(),
            track: None,
            ships: Vec::new(),
            ship: 0,
            drill: Drill::default(),
            drilling: false,
            arms: Vec::new(),
            foes: Vec::new(),
            news: News::Unknown,
        };
        menu.open(page);
        menu
    }

    pub fn page(&self) -> Page {
        self.pages.last().map_or(Page::Main, |p| p.0)
    }

    fn row(&self) -> usize {
        self.pages.last().map_or(0, |p| p.1)
    }

    fn select(&mut self, row: usize) {
        if let Some(top) = self.pages.last_mut() {
            top.1 = row;
        }
    }

    /// Буквы идут в поле ввода.
    pub fn typing(&self) -> bool {
        matches!(self.page(), Page::Address | Page::Internet { .. })
    }

    pub fn open(&mut self, page: Page) {
        self.note.clear();
        self.pages.push((page, 0));
        // Код напарника сразу под курсором.
        let start = matches!(page, Page::Internet { .. }) as usize;
        let on = |r: &usize| self.lines().iter().any(|l| l.row == Some(*r) && l.on);
        let first = (start..20).find(on).unwrap_or(0);
        self.select(first);
    }

    /// Последняя кампания, которую можно продолжить.
    fn latest(&self) -> Option<usize> {
        let ready = |s: &Slot| match s {
            Slot::Ready { at, .. } => Some(*at),
            _ => None,
        };
        (0..self.slots.len())
            .filter(|&i| ready(&self.slots[i]).is_some())
            .max_by_key(|&i| ready(&self.slots[i]))
    }

    /// Сколько волн отбито в последней кампании.
    pub fn progress(&self) -> usize {
        match self.latest().map(|i| &self.slots[i]) {
            Some(Slot::Ready { save, .. }) => save.wave,
            _ => 0,
        }
    }

    fn back(&mut self) -> Option<Order> {
        self.note.clear();
        if self.pages.len() > 1 {
            self.pages.pop();
            return None;
        }
        match self.page() {
            Page::Pause => Some(Order::Resume),
            // Случайно из игры не выйти: Esc только подводит к строке «Выход».
            _ => {
                let last = self.lines().iter().filter_map(|l| l.row).max();
                self.select(last.unwrap_or(0));
                None
            }
        }
    }

    pub fn sheet(&self) -> Sheet {
        let (title, wide) = match self.page() {
            Page::Main => ("ГЛАВНОЕ МЕНЮ", 40),
            Page::Pause => ("ПАУЗА", 40),
            Page::Slots(Why::New) => ("НОВАЯ ИГРА", 72),
            Page::Slots(Why::Load) => ("ЗАГРУЗИТЬ", 72),
            Page::Slots(Why::Store) => ("СОХРАНИТЬ", 72),
            Page::Sure(..) => ("ЯЧЕЙКА ЗАНЯТА", 72),
            Page::Coop => ("ИГРАТЬ ВДВОЁМ", 46),
            Page::Address => ("ПОДКЛЮЧИТЬСЯ ДОМА", 56),
            Page::Internet { host: true } => ("СОЗДАТЬ ЧЕРЕЗ ИНТЕРНЕТ", 60),
            Page::Internet { host: false } => ("ПОДКЛЮЧИТЬСЯ ЧЕРЕЗ ИНТЕРНЕТ", 60),
            Page::Settings => ("НАСТРОЙКИ", 56),
            Page::Controls => ("УПРАВЛЕНИЕ", 64),
            Page::Hangar => ("РАСКРАСКА", 46),
            Page::Drill => ("ТРЕНИРОВОЧНЫЙ АНГАР", 56),
            Page::About => ("ОБ ИГРЕ", 62),
        };
        let mut lines = self.lines();
        if !self.note.is_empty() {
            lines.push(say(""));
            lines.extend(
                crate::story::wrap(&self.note, wide - 6)
                    .iter()
                    .map(|l| say(l)),
            );
        }
        Sheet { title, wide, lines }
    }

    /// Номер выбранной строки.
    pub fn chosen(&self) -> usize {
        self.row()
    }

    fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        let mut row = 0;
        let mut add = |out: &mut Vec<Line>, text: String, on: bool| {
            out.push(Line {
                text,
                row: Some(row),
                on,
            });
            row += 1;
        };
        match self.page() {
            Page::Main => {
                let any = self.latest();
                let go = match any.map(|i| &self.slots[i]) {
                    Some(Slot::Ready { save, .. }) => {
                        format!("Продолжить: волна {}", save.wave + 1)
                    }
                    _ => "Продолжить".into(),
                };
                add(&mut out, go, any.is_some());
                add(&mut out, "Новая игра".into(), true);
                add(&mut out, "Загрузить".into(), any.is_some());
                add(&mut out, "Играть вдвоём".into(), true);
                add(&mut out, "Мостик".into(), true);
                add(&mut out, "Верфь".into(), true);
                add(&mut out, "Тренировочный ангар".into(), true);
                add(&mut out, "Настройки".into(), true);
                add(&mut out, "Об игре".into(), true);
                add(&mut out, "Выход".into(), true);
            }
            Page::Pause => {
                add(&mut out, "Продолжить".into(), true);
                // В ангаре сохранять нечего, зато можно сменить мишени.
                if self.drilling {
                    add(&mut out, "Корабль и мишени".into(), true);
                } else {
                    add(&mut out, "Сохранить".into(), self.current.is_some());
                }
                add(&mut out, "Мостик".into(), true);
                add(&mut out, "Верфь".into(), true);
                add(&mut out, "Настройки".into(), true);
                add(&mut out, "Об игре".into(), true);
                add(&mut out, "В главное меню".into(), true);
                add(&mut out, "Выйти из игры".into(), true);
                out.push(say(""));
                if self.drilling {
                    out.push(say("Тренировка на кампанию не влияет."));
                } else {
                    out.push(say("Кампания пишется сама."));
                    out.push(say("Прерванная волна начнётся заново."));
                }
            }
            Page::Slots(why) => {
                for i in 0..SLOTS {
                    let slot = &self.slots[i];
                    let mut text = format!("{}  {slot}", i + 1);
                    if why == Why::Store && self.current == Some(i) {
                        text += " (эта игра)";
                    }
                    let on = why != Why::Load || matches!(slot, Slot::Ready { .. });
                    add(&mut out, text, on);
                }
                out.push(say(""));
                add(&mut out, "Назад".into(), true);
            }
            Page::Sure(why, slot) => {
                out.push(say(&format!("{}  {}", slot + 1, self.slots[slot])));
                out.push(say(""));
                out.push(say("Прежняя кампания не пропадёт: её файл останется"));
                out.push(say("рядом с игрой, со словом old в имени."));
                out.push(say(""));
                let yes = match why {
                    Why::New => "Начать новую игру здесь",
                    _ => "Сохранить сюда",
                };
                add(&mut out, yes.into(), true);
                add(&mut out, "Назад".into(), true);
            }
            Page::Coop => {
                out.push(say("Дома, в одной сети:"));
                add(&mut out, "Создать игру".into(), true);
                add(&mut out, "Подключиться".into(), true);
                out.push(say(""));
                out.push(say("Через интернет, по кодам:"));
                add(&mut out, "Создать игру".into(), true);
                add(&mut out, "Подключиться".into(), true);
                out.push(say(""));
                add(&mut out, "Назад".into(), true);
            }
            Page::Address => {
                out.push(say("Адрес видно на экране у того, кто создал игру."));
                out.push(say(""));
                add(&mut out, format!("Адрес: {}", self.shown(40)), true);
                add(&mut out, "Подключиться".into(), true);
                add(&mut out, "Назад".into(), true);
            }
            Page::Internet { .. } => {
                let ready = matches!(self.code, Code::Ready { .. });
                match &self.code {
                    Code::Wait => out.push(say("Узнаю ваш внешний адрес...")),
                    Code::Failed(why) => {
                        out.extend(crate::story::wrap(why, 54).iter().map(|l| say(l)))
                    }
                    Code::Ready { code, strict } => {
                        out.push(say(&format!("Ваш код: {code}")));
                        out.push(say("Отправьте его напарнику и получите от него такой же."));
                        out.push(say("В коде ваш адрес в сети: только для своих."));
                        if *strict {
                            out.push(say("Ваш роутер строгий, может не соединиться."));
                        }
                    }
                }
                out.push(say(""));
                add(&mut out, "Скопировать мой код".into(), ready);
                add(
                    &mut out,
                    format!("Код напарника: {}", self.shown(36)),
                    ready,
                );
                add(&mut out, "Вставить код напарника".into(), ready);
                add(&mut out, "Соединиться".into(), ready);
                add(&mut out, "Назад".into(), true);
            }
            Page::Settings => {
                let s = &self.settings;
                let volume = |v: u8| {
                    let (full, rest) = (v as usize, (LOUDEST - v) as usize);
                    format!("{}{} {:>3}%", "■".repeat(full), "·".repeat(rest), full * 10)
                };
                let yes = |v| if v { "да" } else { "нет" }.to_string();
                let pixels = match s.pixels {
                    Pixels::Auto => "сами",
                    Pixels::Octant => "мелкие",
                    Pixels::Quadrant => "средние",
                    Pixels::Half => "крупные",
                };
                let zoom = match s.zoom {
                    z if z < 0.75 => "крупно",
                    z if z < 1.5 => "обычно",
                    _ => "издалека",
                };
                let track = match &self.track {
                    Some(name) => name.chars().take(26).collect(),
                    None => "нет файлов в папке music".to_string(),
                };
                for (name, value, on) in [
                    ("Музыка", volume(s.music), true),
                    ("Дорожка", track, self.track.is_some()),
                    ("Эффекты", volume(s.effects), true),
                    ("Пиксели", pixels.into(), true),
                    ("Масштаб", zoom.into(), true),
                    ("Зелёный экран", yes(s.mono), true),
                    ("Показывать FPS", yes(s.fps), true),
                    ("Ролик при запуске", yes(s.intro), true),
                ] {
                    add(&mut out, format!("{name:<18}{value}"), on);
                }
                out.push(say(""));
                add(&mut out, "Управление".into(), true);
                add(&mut out, "Назад".into(), true);
            }
            Page::Hangar => {
                let ship = self.ships.get(self.ship).map_or("", |s| s);
                add(&mut out, format!("{:<13}‹ {ship} ›", "Примерка"), true);
                for part in PARTS {
                    let value = self.settings.livery.value(part);
                    add(&mut out, format!("{:<13}‹ {value} ›", part.name()), true);
                }
                out.push(say(""));
                add(&mut out, "Наугад".into(), true);
                add(&mut out, "Заводской вид".into(), true);
                add(&mut out, "Назад".into(), true);
                out.push(say(""));
                out.push(say("Раскраска одна на все корабли."));
                out.push(say("Вдвоём напарник её видит."));
            }
            Page::Drill => {
                let d = &self.drill;
                let name = |list: &[String], i: usize| list.get(i).cloned().unwrap_or_default();
                let arms = d.weapon.map(|w| name(&self.arms, w));
                let safe = if d.safe { "да" } else { "нет" };
                for (label, value) in [
                    ("Корабль", name(&self.ships, d.ship)),
                    ("Орудия", arms.unwrap_or("свои, с верфи".into())),
                    ("Враг", name(&self.foes, d.foe)),
                    ("Сколько", d.count.to_string()),
                    ("Враги", d.conduct.name().into()),
                    ("Неуязвимость", safe.into()),
                ] {
                    add(&mut out, format!("{label:<15}‹ {value} ›"), true);
                }
                out.push(say(""));
                let go = if self.drilling {
                    "Применить"
                } else {
                    "Начать"
                };
                add(&mut out, go.into(), true);
                add(&mut out, "Назад".into(), true);
                out.push(say(""));
                out.push(say("Снаряды не кончаются. Кампания не тронута."));
            }
            Page::About => {
                out.push(say(&format!("MOONFLEET, версия {}", update::VERSION)));
                out.push(say("Бои тяжёлых кораблей над безвоздушной луной."));
                out.push(say("Бесплатный фанатский проект, вдохновлённый HighFleet"));
                out.push(say("и Warhammer 40,000. С их авторами не связан."));
                out.push(say(update::HOME));
                out.push(say(""));
                let mb = |bytes: &u64| *bytes as f64 / 1e6;
                let (status, button) = match &self.news {
                    News::Unknown => ("Новую версию ещё не искали.".into(), None),
                    News::Checking => ("Ищу новую версию...".into(), None),
                    News::Latest => ("У вас последняя версия.".into(), None),
                    News::Found(v) => (
                        format!("Вышла версия {v}."),
                        Some(format!("Обновить до {v}")),
                    ),
                    News::Loading(v, n) => (
                        format!("Скачиваю {v}: {:.1} МБ. Можно пока играть.", mb(n)),
                        None,
                    ),
                    News::Installing(v) => (format!("Ставлю {v}..."), None),
                    News::Ready(v, note) => {
                        let wave = match self.pages[0].0 {
                            Page::Pause if !self.drilling => " Прерванная волна начнётся заново.",
                            _ => "",
                        };
                        let text =
                            format!("Версия {v} установлена, осталось перезапустить. {note}{wave}");
                        (text, Some("Перезапустить игру".into()))
                    }
                    News::Failed(why, v) => (
                        format!("{why}."),
                        v.map(|v| format!("Попробовать ещё раз: {v}")),
                    ),
                };
                out.extend(crate::story::wrap(&status, 56).iter().map(|l| say(l)));
                out.push(say(""));
                let button = button.unwrap_or("Проверить обновления".into());
                add(&mut out, button, !self.news.busy());
                let auto = if self.settings.updates {
                    "да"
                } else {
                    "нет"
                };
                add(
                    &mut out,
                    format!("{:<24}{auto}", "Проверять при запуске"),
                    true,
                );
                add(&mut out, "Назад".into(), true);
            }
            Page::Controls => {
                out.extend(CONTROLS.iter().map(|l| say(l)));
                add(&mut out, "Назад".into(), true);
            }
        }
        out
    }

    /// Конец набранного, чтобы был виден курсор.
    fn shown(&self, room: usize) -> String {
        let skip = self.field.chars().count().saturating_sub(room - 1);
        self.field.chars().skip(skip).chain(['_']).collect()
    }

    fn step(&mut self, down: bool) {
        let rows: Vec<usize> = (self.lines().iter().filter(|l| l.on))
            .filter_map(|l| l.row)
            .collect();
        let at = rows.iter().position(|&r| r == self.row()).unwrap_or(0);
        let n = rows.len().max(1);
        let next = if down { at + 1 } else { at + n - 1 } % n;
        if let Some(&row) = rows.get(next) {
            self.select(row);
        }
    }

    /// Мышь над строкой.
    pub fn hover(&mut self, row: Option<usize>) {
        let on = |r| self.lines().iter().any(|l| l.row == Some(r) && l.on);
        if let Some(row) = row.filter(|&r| on(r)) {
            self.select(row);
        }
    }

    /// `fresh`: клавиша нажата только что, а не держится. Держать можно стрелки и буквы.
    pub fn press(&mut self, code: KeyCode, ctrl: bool, fresh: Option<Key>) -> Option<Order> {
        if fresh == Some(Key::Abort) {
            let copy = matches!(self.page(), Page::Internet { .. });
            return Some(if copy { Order::CopyCode } else { Order::Exit });
        }
        match code {
            KeyCode::Up => self.step(false),
            KeyCode::Down => self.step(true),
            KeyCode::Left => return self.turn(false),
            KeyCode::Right => return self.turn(true),
            KeyCode::Char(c) if ctrl => {
                if self.typing() && matches!(c, 'v' | 'V' | 'м' | 'М') {
                    return Some(Order::Paste);
                }
            }
            KeyCode::Char(c) if self.typing() => self.paste(c.encode_utf8(&mut [0; 4])),
            KeyCode::Backspace if self.typing() => {
                self.field.pop();
            }
            _ => match fresh? {
                Key::Up => self.step(false),
                Key::Down => self.step(true),
                Key::Left => return self.turn(false),
                Key::Right => return self.turn(true),
                Key::Confirm | Key::Boost => return self.go(),
                Key::Quit => return self.back(),
                Key::Menu if self.pages[0].0 == Page::Pause => return Some(Order::Resume),
                key @ (Key::Mute | Key::Mono | Key::Pixels | Key::Fps) => {
                    return Some(Order::Press(key))
                }
                _ => {}
            },
        }
        None
    }

    /// Добавляет в поле ввода.
    pub fn paste(&mut self, text: &str) {
        let room = FIELD_LIMIT.saturating_sub(self.field.chars().count());
        let clean = text.chars().map(|c| if c.is_control() { ' ' } else { c });
        self.field.extend(clean.take(room));
    }

    /// Меняет настройку под курсором.
    pub fn turn(&mut self, up: bool) -> Option<Order> {
        if self.page() == Page::Hangar {
            let n = self.ships.len().max(1);
            match self.row() {
                0 => self.ship = (self.ship + if up { 1 } else { n - 1 }) % n,
                row => {
                    let part = *PARTS.get(row - 1)?;
                    self.settings.livery.turn(part, up);
                    return Some(Order::Tune);
                }
            }
            return None;
        }
        if self.page() == Page::Drill {
            self.choose(up);
            return None;
        }
        if self.page() == Page::About && self.row() == 1 {
            self.settings.updates = !self.settings.updates;
            return Some(Order::Tune);
        }
        if self.page() != Page::Settings {
            return None;
        }
        let (row, s) = (self.row(), &mut self.settings);
        let level = |v: u8| match up {
            true => (v + 1).min(LOUDEST),
            false => v.saturating_sub(1),
        };
        fn cycle<T: PartialEq + Copy>(all: &[T], now: T, up: bool) -> T {
            let at = all.iter().position(|&v| v == now).unwrap_or(0);
            let step = if up { 1 } else { all.len() - 1 };
            all[(at + step) % all.len()]
        }
        match row {
            0 => s.music = level(s.music),
            1 => return Some(Order::NextTrack),
            2 => s.effects = level(s.effects),
            3 => {
                let all = [Pixels::Auto, Pixels::Octant, Pixels::Quadrant, Pixels::Half];
                s.pixels = cycle(&all, s.pixels, up);
            }
            4 => s.zoom = cycle(&ZOOM_STEPS, s.zoom, up),
            5 => s.mono = !s.mono,
            6 => s.fps = !s.fps,
            7 => s.intro = !s.intro,
            _ => return None,
        }
        Some(Order::Tune)
    }

    /// Выбор в тренировочном ангаре.
    fn choose(&mut self, up: bool) {
        let turn = |v: usize, n: usize| (v + if up { 1 } else { n.max(1) - 1 }) % n.max(1);
        let (row, d) = (self.row(), &mut self.drill);
        match row {
            0 => d.ship = turn(d.ship, self.ships.len()),
            1 => {
                // Ноль: свои орудия.
                let next = turn(d.weapon.map_or(0, |w| w + 1), self.arms.len() + 1);
                d.weapon = next.checked_sub(1);
            }
            2 => d.foe = turn(d.foe, self.foes.len()),
            3 => d.count = turn(d.count - 1, MOST_FOES) + 1,
            4 => {
                let at = Conduct::ALL.iter().position(|c| *c == d.conduct);
                d.conduct = Conduct::ALL[turn(at.unwrap_or(0), Conduct::ALL.len())];
            }
            5 => d.safe = !d.safe,
            _ => {}
        }
    }

    /// Enter или щелчок по выбранной строке.
    pub fn go(&mut self) -> Option<Order> {
        let row = self.row();
        let on = |l: &Line| l.row == Some(row) && l.on;
        if !self.lines().iter().any(on) {
            return None;
        }
        self.note.clear();
        match (self.page(), row) {
            (Page::Main, 0) => {
                let slot = self.latest()?;
                return Some(Order::Play { slot, fresh: false });
            }
            (Page::Main, 1) => {
                self.open(Page::Slots(Why::New));
                // Сразу на свободную ячейку, если она есть.
                let free = self.slots.iter().position(|s| *s == Slot::Empty);
                self.select(free.unwrap_or(0));
            }
            (Page::Main, 2) => self.open(Page::Slots(Why::Load)),
            (Page::Main, 3) => self.open(Page::Coop),
            (Page::Main, 4) | (Page::Pause, 2) => return Some(Order::Bridge),
            (Page::Main, 5) | (Page::Pause, 3) => return Some(Order::Yard),
            (Page::Main, 6) => self.open(Page::Drill),
            (Page::Main, 7) | (Page::Pause, 4) => self.open(Page::Settings),
            (Page::Main, 8) | (Page::Pause, 5) => self.open(Page::About),
            (Page::Main, _) | (Page::Pause, 7) => return Some(Order::Exit),
            (Page::Pause, 0) => return Some(Order::Resume),
            (Page::Pause, 1) if self.drilling => self.open(Page::Drill),
            (Page::Drill, 0..=5) => return self.turn(true),
            (Page::Drill, 6) => return Some(Order::Drill(self.drill)),
            (Page::Pause, 1) => self.open(Page::Slots(Why::Store)),
            (Page::Pause, _) => return Some(Order::Title),
            (Page::Slots(why), slot) if slot < SLOTS => {
                let own = why == Why::Store && self.current == Some(slot);
                if why == Why::Load || own || self.slots[slot] == Slot::Empty {
                    return Some(order(why, slot));
                }
                self.open(Page::Sure(why, slot));
                // По двойному Enter чужую ячейку не занять.
                self.select(1);
            }
            (Page::Sure(why, slot), 0) => {
                self.pages.pop();
                return Some(order(why, slot));
            }
            (Page::Coop, 0) => return Some(Order::Host),
            (Page::Coop, 1) => self.open(Page::Address),
            (Page::Coop, 2 | 3) => {
                let host = row == 2;
                self.field.clear();
                self.code = Code::Wait;
                self.open(Page::Internet { host });
                return Some(Order::OpenDoor { host });
            }
            (Page::Address, 0 | 1) => return Some(Order::Join(self.field.clone())),
            (Page::Internet { .. }, 0) => return Some(Order::CopyCode),
            (Page::Internet { .. }, 1 | 3) => return Some(Order::Meet(self.field.clone())),
            (Page::Internet { .. }, 2) => return Some(Order::Paste),
            (Page::Hangar, 0..=5) => return self.turn(true),
            (Page::Hangar, 6) => {
                self.settings.livery = Livery::random(crate::net::random());
                return Some(Order::Tune);
            }
            (Page::Hangar, 7) => {
                self.settings.livery = Livery::default();
                return Some(Order::Tune);
            }
            (Page::About, 0) => {
                return Some(match self.news {
                    News::Found(_) | News::Failed(_, Some(_)) => Order::Update,
                    News::Ready(..) => Order::Restart,
                    _ => Order::CheckUpdate,
                })
            }
            (Page::About, 1) => return self.turn(true),
            (Page::Settings, 8) => self.open(Page::Controls),
            (Page::Settings, 0..=7) => {
                // Щелчком громкость идёт по кругу, иначе мышью её не убавить.
                let s = &mut self.settings;
                match row {
                    0 if s.music == LOUDEST => s.music = 0,
                    2 if s.effects == LOUDEST => s.effects = 0,
                    _ => return self.turn(true),
                }
                return Some(Order::Tune);
            }
            _ => return self.back(),
        }
        None
    }
}

/// Две строки уведомления в углу. `None`: говорить не о чем.
pub fn notice(news: &News) -> Option<[String; 2]> {
    Some(match news {
        News::Found(v) => [format!("Вышла версия {v}"), "Обновить: «Об игре»".into()],
        News::Loading(v, n) => [
            format!("Скачиваю версию {v}"),
            format!("{:.1} МБ, можно играть", *n as f64 / 1e6),
        ],
        News::Installing(v) => [format!("Ставлю версию {v}"), "Ещё пара секунд".into()],
        News::Ready(v, _) => [
            format!("Версия {v} установлена"),
            "Перезапуск: «Об игре»".into(),
        ],
        News::Failed(_, Some(v)) => [
            format!("Версия {v} не установилась"),
            "Подробнее: «Об игре»".into(),
        ],
        _ => return None,
    })
}

fn order(why: Why, slot: usize) -> Order {
    match why {
        Why::New => Order::Play { slot, fresh: true },
        Why::Load => Order::Play { slot, fresh: false },
        Why::Store => Order::Store(slot),
    }
}

fn say(text: &str) -> Line {
    Line {
        text: text.into(),
        row: None,
        on: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::save::Save;
    use std::time::{Duration, SystemTime};

    fn ready(wave: usize, age: u64) -> Slot {
        Slot::Ready {
            save: Save::new("Стриж", (wave, 1, 2), Default::default(), true),
            at: SystemTime::now() - Duration::from_secs(age),
        }
    }

    fn menu(page: Page, slots: [Slot; SLOTS]) -> Menu {
        let settings = Settings::new(&Config::parse(DEFAULT).unwrap());
        Menu::new(page, slots.into(), settings)
    }

    fn enter(m: &mut Menu) -> Option<Order> {
        m.press(KeyCode::Enter, false, Some(Key::Confirm))
    }
    fn down(m: &mut Menu) {
        assert_eq!(m.press(KeyCode::Down, false, None), None);
    }
    fn esc(m: &mut Menu) -> Option<Order> {
        m.press(KeyCode::Esc, false, Some(Key::Quit))
    }

    #[test]
    fn first_start_offers_a_new_game() {
        let mut m = menu(Page::Main, [Slot::Empty, Slot::Empty, Slot::Empty]);
        assert_eq!(m.chosen(), 1);
        enter(&mut m);
        let slot = 0;
        assert_eq!(enter(&mut m), Some(Order::Play { slot, fresh: true }));
    }

    #[test]
    fn continue_takes_the_latest_and_full_slot_asks_first() {
        let slots = [ready(3, 500), ready(7, 5), Slot::Broken];
        let mut m = menu(Page::Main, slots);
        assert_eq!(m.chosen(), 0);
        let play = |slot, fresh| Some(Order::Play { slot, fresh });
        assert_eq!(enter(&mut m), play(1, false));
        down(&mut m);
        enter(&mut m);
        // Держать Enter мало: сначала надо выбрать «Начать».
        assert_eq!(enter(&mut m), None);
        assert_eq!(m.page(), Page::Sure(Why::New, 0));
        assert_eq!(enter(&mut m), None);
        assert_eq!(m.page(), Page::Slots(Why::New));
        enter(&mut m);
        m.press(KeyCode::Up, false, None);
        assert_eq!(enter(&mut m), play(0, true));
        // Испорченную не загрузить.
        esc(&mut m);
        down(&mut m);
        enter(&mut m);
        assert_eq!(m.page(), Page::Slots(Why::Load));
        m.hover(Some(2));
        assert_eq!(m.chosen(), 0);
    }

    #[test]
    fn escape_never_quits_and_pause_resumes() {
        let mut m = menu(Page::Main, [Slot::Empty, Slot::Empty, Slot::Empty]);
        assert_eq!((esc(&mut m), esc(&mut m)), (None, None));
        assert_eq!(enter(&mut m), Some(Order::Exit));
        let mut m = menu(Page::Pause, [ready(1, 1), ready(2, 2), Slot::Empty]);
        m.current = Some(0);
        down(&mut m);
        enter(&mut m);
        assert_eq!(enter(&mut m), Some(Order::Store(0)));
        down(&mut m);
        enter(&mut m);
        assert_eq!(m.page(), Page::Sure(Why::Store, 1));
        esc(&mut m);
        esc(&mut m);
        assert_eq!(esc(&mut m), Some(Order::Resume));
    }

    #[test]
    fn code_is_typed_with_any_letters() {
        let mut m = menu(Page::Coop, [Slot::Empty, Slot::Empty, Slot::Empty]);
        down(&mut m);
        down(&mut m);
        assert_eq!(enter(&mut m), Some(Order::OpenDoor { host: true }));
        m.code = Code::Ready {
            code: "ABC".into(),
            strict: false,
        };
        m.hover(Some(1));
        for c in "wsvm".chars() {
            m.press(KeyCode::Char(c), false, Some(Key::Up));
        }
        m.press(KeyCode::Backspace, false, None);
        assert_eq!(m.press(KeyCode::Char('v'), true, None), Some(Order::Paste));
        m.paste("\n1");
        assert_eq!(enter(&mut m), Some(Order::Meet("wsv 1".into())));
        let copy = m.press(KeyCode::Char('c'), true, Some(Key::Abort));
        assert_eq!(copy, Some(Order::CopyCode));
        m.paste(&"я".repeat(900));
        assert_eq!(m.field.chars().count(), FIELD_LIMIT);
    }

    #[test]
    fn settings_turn_both_ways_and_stay_in_range() {
        let mut m = menu(Page::Settings, [Slot::Empty, Slot::Empty, Slot::Empty]);
        for _ in 0..20 {
            m.turn(true);
        }
        assert_eq!(m.settings.music, LOUDEST);
        assert_eq!(enter(&mut m), Some(Order::Tune));
        assert_eq!((m.settings.music, m.turn(false)), (0, Some(Order::Tune)));
        assert_eq!(m.settings.music, 0);
        m.hover(Some(3));
        let start = m.settings.pixels;
        for _ in 0..4 {
            m.turn(true);
        }
        assert_eq!(m.settings.pixels, start);
        m.hover(Some(7));
        assert_eq!(
            (enter(&mut m), m.settings.intro),
            (Some(Order::Tune), false)
        );
        m.hover(Some(8));
        assert_eq!((enter(&mut m), m.page()), (None, Page::Controls));
        esc(&mut m);
        // Без музыки строку с дорожкой не выбрать.
        m.hover(Some(0));
        down(&mut m);
        assert_eq!(m.chosen(), 2);
    }

    #[test]
    fn paint_changes_and_returns_to_the_yard() {
        let mut m = menu(Page::Hangar, [Slot::Empty, Slot::Empty, Slot::Empty]);
        m.ships = vec!["а".into(), "б".into()];
        assert_eq!((m.turn(false), m.ship), (None, 1));
        assert_eq!((m.turn(true), m.ship), (None, 0));
        for (row, part) in (1..).zip(PARTS) {
            m.hover(Some(row));
            let before = m.settings.livery;
            assert_eq!(m.turn(true), Some(Order::Tune));
            assert_ne!(m.settings.livery.value(part), before.value(part));
        }
        m.hover(Some(7));
        assert_eq!(enter(&mut m), Some(Order::Tune));
        assert_eq!(m.settings.livery, Livery::default());
        let mut m = menu(Page::Pause, [Slot::Empty, Slot::Empty, Slot::Empty]);
        m.hover(Some(2));
        assert_eq!(enter(&mut m), Some(Order::Bridge));
        m.hover(Some(3));
        assert_eq!(enter(&mut m), Some(Order::Yard));
        m.open(Page::Hangar);
        assert_eq!((esc(&mut m), m.page()), (None, Page::Pause));
    }

    #[test]
    fn training_hall_is_set_up_and_changed_on_the_go() {
        let mut m = menu(Page::Main, std::array::from_fn(|_| Slot::Empty));
        (m.arms, m.foes) = (vec!["А".into(), "Б".into()], vec!["В".into(), "Г".into()]);
        m.ships = vec!["Д".into(), "Е".into()];
        m.select(6);
        assert_eq!((enter(&mut m), m.page()), (None, Page::Drill));
        let before = m.drill;
        for row in 0..6 {
            m.select(row);
            assert_eq!(m.turn(true), None);
            assert_ne!(m.drill, before, "{row}");
            assert_eq!(m.turn(false), None);
            assert_eq!(m.drill, before, "{row}");
        }
        m.select(6);
        assert_eq!(enter(&mut m), Some(Order::Drill(before)));
        let mut m = menu(Page::Pause, std::array::from_fn(|_| Slot::Empty));
        m.drilling = true;
        m.select(1);
        assert_eq!((enter(&mut m), m.page()), (None, Page::Drill));
    }

    #[test]
    fn about_page_leads_through_the_update() {
        let v = update::Version::parse("9.8.7").unwrap();
        let mut m = menu(Page::Main, std::array::from_fn(|_| Slot::Empty));
        m.select(8);
        assert_eq!((enter(&mut m), m.page()), (None, Page::About));
        assert_eq!((m.chosen(), enter(&mut m)), (0, Some(Order::CheckUpdate)));
        for (news, order) in [
            (News::Checking, None),
            (News::Found(v), Some(Order::Update)),
            (News::Loading(v, 5), None),
            (News::Installing(v), None),
            (
                News::Failed("нет сети".into(), Some(v)),
                Some(Order::Update),
            ),
            (
                News::Failed("нет сети".into(), None),
                Some(Order::CheckUpdate),
            ),
            (News::Ready(v, String::new()), Some(Order::Restart)),
        ] {
            m.news = news.clone();
            assert_eq!(enter(&mut m), order, "{news:?}");
        }
        m.select(1);
        assert_eq!(
            (enter(&mut m), m.settings.updates),
            (Some(Order::Tune), false)
        );
        assert_eq!(notice(&News::Latest), None);
        assert_eq!(notice(&News::Failed("нет сети".into(), None)), None);
    }

    #[test]
    fn every_page_fits_its_frame() {
        let long = Slot::Ready {
            save: Save::new(
                "Ракетоносец «Зарница»",
                (98, 1, 9999),
                Default::default(),
                true,
            ),
            at: SystemTime::now() - Duration::from_secs(55 * 60),
        };
        for page in [
            Page::Main,
            Page::Pause,
            Page::Slots(Why::New),
            Page::Slots(Why::Store),
            Page::Sure(Why::New, 0),
            Page::Coop,
            Page::Address,
            Page::Internet { host: true },
            Page::Settings,
            Page::Controls,
            Page::Hangar,
            Page::About,
        ] {
            let mut m = menu(page, [long.clone(), long.clone(), long.clone()]);
            m.current = Some(0);
            m.code = Code::Ready {
                code: "0".repeat(24),
                strict: true,
            };
            m.note = "Порт занят, игра уже создана в другом окне".into();
            m.field = "x".repeat(200);
            m.news = News::Ready(
                update::Version::parse("100.100.100").unwrap(),
                "Ваш config.toml новой версии не подошёл и отложен рядом, со словом old в имени."
                    .into(),
            );
            m.ships = vec!["Ракетоносец «Зарница»".into()];
            m.settings.livery.stripe = 2;
            m.track = Some("Очень длинное название дорожки из файла".into());
            let sheet = m.sheet();
            for line in &sheet.lines {
                let n = line.text.chars().count();
                assert!(n + 6 <= sheet.wide, "{page:?}: {n} {}", line.text);
            }
            assert!(sheet.lines.len() <= 20, "{page:?}: {}", sheet.lines.len());
        }
    }
}
