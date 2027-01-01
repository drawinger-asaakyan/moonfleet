//! Мостик: прогулка в теле маленького сервитора и разговоры с экипажем.
//! Здесь движение, камера и беседы. Рисует `draw`, слова лежат в `lines`.

mod draw;
pub mod lines;

use crate::audio::{Cue, Sound};
use crate::effects::hash;
use crate::screen::Buffer;
use crate::story::{wrap, Looks, Who, TYPING};
use crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use draw::Brush;
use lines::{Say, Topic, Voice};

/// Размер мостика в точках картинки.
pub const ROOM: (usize, usize) = (724, 241);
/// Где можно ходить: края по ширине и глубина от стены до зрителя.
const WALK: [f64; 4] = [16.0, 708.0, 181.0, 236.0];
/// Точек в секунду шагом и бегом. В глубину медленнее: так виднее перспектива.
const SPEED: (f64, f64) = (64.0, 118.0);
const DEPTH: f64 = 0.6;
/// Точек пути на кадр ходьбы: ноги не скользят по полу.
const STRIDE: f64 = 6.4;
/// Личное пространство: в эту даль по ширине к людям не подойти.
const ROOMY: f64 = 32.0;
/// С такого расстояния разговаривают.
const TALK: f64 = 40.0;
/// Сколько секунд над головой держится сердечко.
const LOVE: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Crew(Who),
    Reactor,
    Bench,
    Samovar,
    Window,
    Helm,
    Auspex,
    Projector,
    Books,
    Door,
}

/// Вещи у стены и куда к ним подходить.
const THINGS: [(Spot, f64); 9] = [
    (Spot::Reactor, 62.0),
    (Spot::Bench, 102.0),
    (Spot::Samovar, 186.0),
    (Spot::Window, 268.0),
    (Spot::Helm, 353.0),
    (Spot::Auspex, 446.0),
    (Spot::Projector, 505.0),
    (Spot::Books, 590.0),
    (Spot::Door, 681.0),
];

impl Spot {
    fn name(self) -> &'static str {
        match self {
            Spot::Crew(who) => who.name(),
            Spot::Reactor => "РЕАКТОР",
            Spot::Bench => "ВЕРСТАК",
            Spot::Samovar => "РЕКАФ",
            Spot::Window => "ОКНО",
            Spot::Helm => "ШТУРВАЛ",
            Spot::Auspex => "АУСПЕК",
            Spot::Projector => "ПРОЕКТОР",
            Spot::Books => "АРХИВ",
            Spot::Door => "ДВЕРЬ",
        }
    }
    fn verb(self) -> &'static str {
        match self {
            Spot::Crew(_) => "поговорить",
            Spot::Bench => "открыть верфь",
            Spot::Samovar => "налить",
            Spot::Helm => "покрутить",
            Spot::Projector => "поймать сигнал",
            Spot::Door => "уйти",
            _ => "посмотреть",
        }
    }
}

/// Чем закончилось нажатие.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    Leave,
    Yard,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Face {
    Side,
    Front,
    Back,
}

/// Кто-то из экипажа.
struct Mate {
    who: Who,
    home: (f64, f64),
    at: (f64, f64),
    /// Смотрит вправо.
    right: bool,
    /// Когда его угостили.
    loved: f64,
}

struct Chat {
    with: Spot,
    lines: &'static [Say],
    at: usize,
    /// Сколько секунд звучит реплика.
    age: f64,
    /// Открыт список вопросов.
    picking: bool,
    row: usize,
}

/// Строка в списке вопросов.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Topic(usize),
    Treat,
    Bye,
}

impl Chat {
    fn say(&self) -> &'static Say {
        &self.lines[self.at]
    }
    fn typed(&self) -> usize {
        ((self.age - 0.2).max(0.0) * TYPING) as usize
    }
    fn finished(&self) -> bool {
        self.typed() >= self.say().text.chars().count()
    }
    fn mate(&self) -> Option<Who> {
        match self.with {
            Spot::Crew(who) => Some(who),
            _ => None,
        }
    }
}

/// Куда идти по щелчку мыши.
struct Goal {
    at: (f64, f64),
    spot: Option<Spot>,
    patience: f64,
}

pub struct Deck {
    time: f64,
    pos: (f64, f64),
    vel: (f64, f64),
    face: Face,
    right: bool,
    way: f64,
    goal: Option<Goal>,
    crew: [Mate; 3],
    near: Option<Spot>,
    chat: Option<Chat>,
    /// Насколько выехала панель разговора, от 0 до 1.
    slide: f64,
    /// Насколько проявилась голограмма Мальвекса.
    call: f64,
    mug: bool,
    /// Поворот штурвала после щелчка по нему, с.
    spun: f64,
    /// Какие вопросы уже заданы.
    heard: u32,
    /// Сколько раз смотрели на вещи: заметки идут по очереди.
    looked: usize,
    camera: Option<(f64, f64)>,
    wave: usize,
    /// Звуки этого кадра.
    pub cues: Vec<Cue>,
    brush: Brush,
}

impl Default for Deck {
    fn default() -> Deck {
        Deck::new()
    }
}

/// Плавный подход к цели, не зависит от частоты кадров.
fn ease(from: f64, to: f64, rate: f64, dt: f64) -> f64 {
    to + (from - to) * (-rate * dt).exp()
}

impl Deck {
    pub fn new() -> Deck {
        let mate = |who, x, y| Mate {
            who,
            home: (x, y),
            at: (x, y),
            right: who != Who::Iris,
            loved: -1e3,
        };
        Deck {
            time: 0.0,
            pos: (330.0, 216.0),
            vel: (0.0, 0.0),
            face: Face::Front,
            right: true,
            way: 0.0,
            goal: None,
            crew: [
                mate(Who::Magos, 400.0, 193.0),
                mate(Who::Iris, 144.0, 192.0),
                mate(Who::Skull, 556.0, 200.0),
            ],
            near: None,
            chat: None,
            slide: 0.0,
            call: 0.0,
            mug: false,
            spun: 0.0,
            heard: 0,
            looked: 0,
            camera: None,
            wave: 0,
            cues: Vec::new(),
            brush: Brush::default(),
        }
    }

    /// Вход на мостик: вещи и заданные вопросы остаются как были.
    pub fn enter(&mut self, wave: usize) {
        self.wave = wave;
        self.camera = None;
        self.goal = None;
        self.chat = None;
        (self.slide, self.call) = (0.0, 0.0);
    }

    fn sound(&mut self, sound: Sound, gain: f32) {
        let pan = match self.camera {
            Some((x, _)) => ((self.pos.0 - x) / 200.0 - 0.75).clamp(-0.6, 0.6) as f32,
            None => 0.0,
        };
        self.cues.push(Cue { sound, pan, gain });
    }

    /// Прошло `dt` секунд; `stick`: куда жмёт игрок, вверх это вглубь.
    pub fn step(&mut self, dt: f64, stick: (f64, f64), run: bool) {
        let dt = dt.min(0.1);
        self.time += dt;
        self.spun = (self.spun - dt).max(0.0);
        let talking = self.chat.is_some();
        self.slide = (self.slide + if talking { dt } else { -dt } * 5.0).clamp(0.0, 1.0);
        let calling = (self.chat.as_ref()).is_some_and(|c| c.with == Spot::Crew(Who::Heretek));
        self.call = (self.call + if calling { dt } else { -dt } * 1.8).clamp(0.0, 1.0);
        self.speak(dt);
        if talking {
            self.settle(dt);
        } else {
            self.walk(dt, stick, run);
        }
        self.live(dt);
        self.near = if talking { None } else { self.nearest() };
    }

    fn speak(&mut self, dt: f64) {
        let Some(chat) = self.chat.as_mut().filter(|c| !c.picking) else {
            return;
        };
        let before = chat.typed();
        chat.age += dt;
        // Слог на каждые три буквы.
        if !chat.finished() && chat.typed() / 3 > before / 3 {
            let lilt = 1.0 + (chat.typed() * 7 % 5) as f32 * 0.04;
            let voice = Sound::Voice(chat.say().who.pitch() * lilt);
            self.cues.push(Cue {
                sound: voice,
                pan: 0.0,
                gain: 1.0,
            });
        }
    }

    /// В разговоре герой делает пару шагов, чтобы никого не заслонять.
    fn settle(&mut self, dt: f64) {
        let Some(with) = self.chat.as_ref().map(|c| c.with) else {
            return;
        };
        let at = self.place(with);
        let to = match with {
            Spot::Crew(Who::Heretek) => (at.0 - 4.0, WALK[2]),
            Spot::Crew(_) if (self.pos.0 - at.0).abs() < TALK => {
                let side = if self.pos.0 < at.0 { -TALK } else { TALK };
                (at.0 + side, self.pos.1)
            }
            _ => self.pos,
        };
        let gap = (to.0 - self.pos.0, to.1 - self.pos.1);
        let far = gap.0.hypot(gap.1);
        if far < 0.6 {
            self.vel = (0.0, 0.0);
            return;
        }
        let k = (SPEED.0 * 0.7).min(far / dt) / far;
        self.vel = (gap.0 * k, gap.1 * k);
        self.pos.0 = (self.pos.0 + self.vel.0 * dt).clamp(WALK[0], WALK[1]);
        self.pos.1 += self.vel.1 * dt;
        self.way += SPEED.0 * 0.7 * dt;
    }

    fn walk(&mut self, dt: f64, stick: (f64, f64), run: bool) {
        let mut want = stick;
        if stick != (0.0, 0.0) {
            self.goal = None;
        } else if let Some(goal) = &mut self.goal {
            let gap = (goal.at.0 - self.pos.0, goal.at.1 - self.pos.1);
            goal.patience -= dt;
            if gap.0.hypot(gap.1 / DEPTH) < 2.5 || goal.patience < 0.0 {
                let spot = goal.spot;
                self.goal = None;
                if let Some(spot) = spot.filter(|&s| self.reach(s)) {
                    self.touch(spot);
                }
            } else {
                // Вверх по экрану это вглубь, а у картинки вниз.
                want = (gap.0, -gap.1 / DEPTH);
            }
        }
        let size = want.0.hypot(want.1).max(1e-9);
        let top = if run { SPEED.1 } else { SPEED.0 };
        let k = if size < 1e-6 { 0.0 } else { top / size };
        self.vel.0 = ease(self.vel.0, want.0 * k, 14.0, dt);
        self.vel.1 = ease(self.vel.1, -want.1 * k * DEPTH, 14.0, dt);
        if k == 0.0 && self.vel.0.hypot(self.vel.1) < 3.0 {
            self.vel = (0.0, 0.0);
            // Остановились: ноги вместе.
            self.way = (self.way / STRIDE / 3.0).round() * STRIDE * 3.0;
            return;
        }
        if k > 0.0 {
            self.face = match () {
                _ if want.0.abs() > want.1.abs() * 0.5 => Face::Side,
                _ if want.1 > 0.0 => Face::Back,
                _ => Face::Front,
            };
            if want.0.abs() > 0.1 {
                self.right = want.0 > 0.0;
            }
        }
        let old = self.pos;
        self.pos.0 = (self.pos.0 + self.vel.0 * dt).clamp(WALK[0], WALK[1]);
        self.pos.1 = (self.pos.1 + self.vel.1 * dt).clamp(WALK[2], WALK[3]);
        // Сквозь людей не пройти: мягко обтекаем их по кругу.
        for mate in self.crew.iter().filter(|m| m.who != Who::Skull) {
            let gap = (self.pos.0 - mate.at.0, (self.pos.1 - mate.at.1) / 0.35);
            let r = gap.0.hypot(gap.1);
            if r < ROOMY {
                let k = ROOMY / r.max(0.1);
                self.pos.0 = mate.at.0 + gap.0 * k;
                self.pos.1 = (mate.at.1 + gap.1 * k * 0.35).clamp(WALK[2], WALK[3]);
            }
        }
        let went = (self.pos.0 - old.0).hypot((self.pos.1 - old.1) / DEPTH);
        let before = (self.way / STRIDE / 3.0) as i64;
        self.way += went;
        // Шаг слышно, когда нога встаёт на пол.
        if (self.way / STRIDE / 3.0) as i64 != before {
            self.sound(Sound::Click, 0.22);
        }
    }

    /// Экипаж живёт: КИР плавает вдоль полок, все поворачиваются к гостю.
    fn live(&mut self, dt: f64) {
        let (time, pos) = (self.time, self.pos);
        let busy = self.chat.as_ref().and_then(Chat::mate);
        for mate in &mut self.crew {
            let gap = pos.0 - mate.at.0;
            let close = gap.abs() < 62.0;
            if mate.who == Who::Skull && !close && busy.is_none() {
                let to = mate.home.0 + (time * 0.23).sin() * 30.0;
                mate.right = to > mate.at.0;
                mate.at.0 = ease(mate.at.0, to, 0.9, dt);
            } else if busy == Some(mate.who) || (close && gap.abs() > 8.0) {
                mate.right = gap > 0.0;
            } else if !close {
                mate.right = match mate.who {
                    Who::Iris => (time / 7.0) as i64 % 3 == 0,
                    _ => (time / 9.0) as i64 % 4 != 0,
                };
            }
        }
    }

    fn mate(&self, who: Who) -> Option<&Mate> {
        self.crew.iter().find(|m| m.who == who)
    }

    /// Где стоит собеседник или вещь.
    fn place(&self, spot: Spot) -> (f64, f64) {
        match spot {
            Spot::Crew(Who::Heretek) => (505.0, WALK[2]),
            Spot::Crew(who) => self.mate(who).map_or(self.pos, |m| m.at),
            _ => {
                let x = THINGS.iter().find(|t| t.0 == spot).map_or(0.0, |t| t.1);
                (x, WALK[2])
            }
        }
    }

    fn reach(&self, spot: Spot) -> bool {
        let at = self.place(spot);
        let (dx, dy) = ((self.pos.0 - at.0).abs(), (self.pos.1 - at.1).abs());
        match spot {
            Spot::Crew(_) => dx < 46.0 && dy < 24.0,
            _ => dx < 20.0 && dy < 20.0,
        }
    }

    /// Что ближе всего; людям небольшое преимущество.
    fn nearest(&self) -> Option<Spot> {
        let gap = |s: &Spot| {
            let at = self.place(*s);
            let far = (self.pos.0 - at.0).abs() + (self.pos.1 - at.1).abs();
            (far - if matches!(s, Spot::Crew(_)) {
                14.0
            } else {
                0.0
            }) as i64
        };
        let crew = self.crew.iter().map(|m| Spot::Crew(m.who));
        let all = crew.chain(THINGS.iter().map(|t| t.0));
        all.filter(|s| self.reach(*s)).min_by_key(gap)
    }

    fn open(&mut self, with: Spot, lines: &'static [Say]) {
        self.chat = Some(Chat {
            with,
            lines,
            at: 0,
            age: 0.0,
            picking: false,
            row: 0,
        });
        // Собеседники смотрят друг на друга, к вещи герой встаёт лицом.
        let to = self.place(with).0;
        self.goal = None;
        if matches!(with, Spot::Crew(who) if who != Who::Heretek) {
            self.face = Face::Side;
            self.right = to > self.pos.0;
        } else {
            self.face = Face::Back;
        }
    }

    /// Действие у места. `None`: открылся разговор.
    fn touch(&mut self, spot: Spot) -> Option<Done> {
        let turn = |all: &'static [&'static [Say]]| all[self.looked % all.len()];
        let lines = match spot {
            Spot::Door => return Some(Done::Leave),
            Spot::Bench => return Some(Done::Yard),
            Spot::Crew(who) => lines::hello(who, self.wave),
            Spot::Projector if self.wave >= lines::SIGNAL => {
                self.open(
                    Spot::Crew(Who::Heretek),
                    lines::hello(Who::Heretek, self.wave.max(3)),
                );
                self.sound(Sound::Chime, 0.6);
                return None;
            }
            Spot::Projector => lines::NOISE,
            Spot::Samovar if self.mug => lines::AGAIN,
            Spot::Samovar => {
                self.mug = true;
                self.sound(Sound::Chime, 0.4);
                lines::POUR
            }
            Spot::Reactor => turn(lines::REACTOR),
            Spot::Window => turn(lines::WINDOW),
            Spot::Books => turn(lines::BOOKS),
            Spot::Auspex => lines::AUSPEX[lines::chapter(self.wave)],
            Spot::Helm => {
                self.spun = 1.6;
                turn(lines::HELM)
            }
        };
        if !matches!(spot, Spot::Crew(_) | Spot::Samovar) {
            self.looked += 1;
        }
        self.open(spot, lines);
        None
    }

    /// О чём сейчас можно спросить.
    fn picks(&self, who: Who) -> Vec<Pick> {
        let quiet = who == Who::Heretek && self.wave >= lines::PEACE;
        let topics = lines::topics(who).iter().enumerate();
        let mut all: Vec<Pick> = topics
            .filter(|(_, t)| t.from <= self.wave && !quiet)
            .map(|(i, _)| Pick::Topic(i))
            .collect();
        if self.mug && !quiet {
            all.push(Pick::Treat);
        }
        all.push(Pick::Bye);
        all
    }

    fn topic(who: Who, i: usize) -> &'static Topic {
        &lines::topics(who)[i]
    }

    fn known(&self, who: Who, i: usize) -> bool {
        self.heard >> (who as usize * 4 + i) & 1 == 1
    }

    /// Дальше: допечатать реплику, следующая реплика, список вопросов или конец.
    fn advance(&mut self) {
        let Some(chat) = &mut self.chat else { return };
        if !chat.finished() {
            chat.age = 1e3;
        } else if chat.at + 1 < chat.lines.len() {
            chat.at += 1;
            chat.age = 0.0;
        } else if let Some(who) = chat.mate() {
            chat.picking = true;
            // Курсор сразу на том, о чём ещё не говорили.
            let all = self.picks(who);
            let fresh = |p: &Pick| matches!(p, Pick::Topic(i) if !self.known(who, *i));
            let treat = all.iter().position(|p| *p == Pick::Treat);
            let row = treat.or_else(|| all.iter().position(fresh));
            if let Some(chat) = &mut self.chat {
                chat.row = row.unwrap_or(all.len() - 1);
            }
            if all.len() == 1 {
                self.chat = None;
            }
        } else {
            self.chat = None;
        }
    }

    fn choose(&mut self, row: usize) {
        let Some(who) = self.chat.as_ref().and_then(Chat::mate) else {
            return;
        };
        let Some(&pick) = self.picks(who).get(row) else {
            return;
        };
        let lines = match pick {
            Pick::Topic(i) => {
                self.heard |= 1 << (who as usize * 4 + i);
                Self::topic(who, i).lines
            }
            Pick::Treat => {
                self.mug = false;
                let now = self.time;
                if let Some(mate) = self.crew.iter_mut().find(|m| m.who == who) {
                    mate.loved = now;
                }
                self.sound(Sound::Chime, 0.6);
                lines::treat(who)
            }
            Pick::Bye => {
                self.chat = None;
                return;
            }
        };
        if let Some(chat) = &mut self.chat {
            (chat.lines, chat.at, chat.age, chat.picking) = (lines, 0, 0.0, false);
        }
    }

    /// `fresh`: клавиша нажата только что, а не держится.
    pub fn press(&mut self, code: KeyCode, fresh: bool) -> Option<Done> {
        let letter = match code {
            KeyCode::Char(c) => c.to_lowercase().next().unwrap_or(c),
            _ => '\0',
        };
        let go = matches!(code, KeyCode::Enter) || matches!(letter, 'e' | 'у' | ' ');
        let picks = self.chat.as_ref().filter(|c| c.picking);
        let picks = picks.and_then(Chat::mate).map(|who| self.picks(who).len());
        if let (Some(n), Some(chat)) = (picks, &mut self.chat) {
            match code {
                KeyCode::Up => chat.row = (chat.row + n - 1) % n,
                KeyCode::Down => chat.row = (chat.row + 1) % n,
                _ if matches!(letter, 'w' | 'ц') => chat.row = (chat.row + n - 1) % n,
                _ if matches!(letter, 's' | 'ы') => chat.row = (chat.row + 1) % n,
                _ if !fresh => {}
                KeyCode::Esc => self.chat = None,
                _ if go => {
                    let row = chat.row;
                    self.choose(row);
                }
                _ => {
                    let row = letter.to_digit(10).map(|d| d as usize);
                    if let Some(row) = row.filter(|r| (1..=n).contains(r)) {
                        self.choose(row - 1);
                    }
                }
            }
            return None;
        }
        if !fresh {
            return None;
        }
        if self.chat.is_some() {
            match code {
                KeyCode::Esc => self.chat = None,
                _ if go => self.advance(),
                _ => {}
            }
            return None;
        }
        match code {
            KeyCode::Esc | KeyCode::F(1) => Some(Done::Leave),
            _ if matches!(letter, 'b' | 'и') => Some(Done::Leave),
            _ if matches!(letter, 'c' | 'с') => Some(Done::Yard),
            _ if go => self.near.and_then(|spot| self.touch(spot)),
            _ => None,
        }
    }

    pub fn mouse(
        &mut self,
        kind: MouseEventKind,
        view: (usize, usize),
        aim: (u16, u16),
    ) -> Option<Done> {
        let down = kind == MouseEventKind::Down(MouseButton::Left);
        if let Some(chat) = &self.chat {
            if !chat.picking {
                if down {
                    self.advance();
                }
                return None;
            }
            let n = chat.mate().map_or(0, |who| self.picks(who).len());
            let row = draw::row_at(chat, view, aim).filter(|&r| r < n)?;
            if let Some(chat) = &mut self.chat {
                chat.row = row;
            }
            if down {
                self.choose(row);
            }
            return None;
        }
        if !down {
            return None;
        }
        let to = self.brush.world(view, aim)?;
        // Щелчок по фигуре или вещи: подойти и заговорить.
        let crew = self.crew.iter().filter(|m| {
            let dy = m.at.1 - to.1;
            (m.at.0 - to.0).abs() < 22.0 && (-4.0..64.0).contains(&dy)
        });
        let hit = crew.map(|m| Spot::Crew(m.who)).next().or_else(|| {
            let wall = to.1 < WALK[2] - 4.0;
            let near = |t: &&(Spot, f64)| wall && (t.1 - to.0).abs() < 26.0;
            THINGS.iter().find(near).map(|t| t.0)
        });
        if let Some(spot) = hit.filter(|&s| self.reach(s)) {
            return self.touch(spot);
        }
        let at = match hit {
            Some(spot @ Spot::Crew(_)) => {
                let at = self.place(spot);
                let side = if self.pos.0 < at.0 { -TALK } else { TALK };
                (at.0 + side, at.1 + 4.0)
            }
            Some(spot) => self.place(spot),
            None => to,
        };
        let at = (at.0.clamp(WALK[0], WALK[1]), at.1.clamp(WALK[2], WALK[3]));
        let patience = (at.0 - self.pos.0).hypot(at.1 - self.pos.1) / SPEED.0 * 2.0 + 1.0;
        self.goal = Some(Goal {
            at,
            spot: hit,
            patience,
        });
        None
    }

    /// Веки закрываются раз в несколько секунд, у каждого в своё время.
    fn blink(&self, id: u64) -> bool {
        let t = self.time + id as f64 * 1.37;
        let (beat, part) = ((t / 3.4) as u64, t % 3.4);
        let at = 0.4 + (hash(beat * 31 + id) % 100) as f64 / 50.0;
        (at..at + 0.14).contains(&part)
    }

    pub fn draw(&mut self, look: Look, b: &mut Buffer) {
        let mut brush = std::mem::take(&mut self.brush);
        brush.draw(self, look, b);
        self.brush = brush;
    }

    /// Для снимков: поставить героя и завести разговор.
    pub fn stage(&mut self, at: (f64, f64), spot: Option<Spot>) {
        self.pos = at;
        self.camera = None;
        if let Some(spot) = spot {
            self.touch(spot);
        }
    }
}

/// Как показывать: облики экипажа, пиксели, зелёный экран.
#[derive(Clone, Copy)]
pub struct Look {
    pub looks: Looks,
    pub pixels: crate::config::Pixels,
    pub mono: bool,
}

/// Реплика, разбитая на строки; строка печатается до `typed`-й буквы.
fn typed_lines(text: &str, width: usize, mut typed: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in wrap(text, width) {
        let n = line.chars().count();
        let mut shown: String = line.chars().take(typed).collect();
        if typed < n {
            shown.push('█');
        }
        out.push(shown);
        // Пробел на месте переноса.
        typed = typed.saturating_sub(n + 1);
        if typed == 0 {
            break;
        }
    }
    out
}

/// Голос реплики или собеседника, пока открыт список.
fn speaker(chat: &Chat) -> Voice {
    match chat.mate() {
        Some(who) if chat.picking => Voice::Crew(who),
        _ => chat.say().who,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(d: &mut Deck, secs: f64, stick: (f64, f64)) {
        for _ in 0..(secs * 60.0) as usize {
            d.step(1.0 / 60.0, stick, false);
        }
    }

    fn tap(d: &mut Deck, code: KeyCode) -> Option<Done> {
        d.press(code, true)
    }

    #[test]
    fn walks_within_the_room_and_around_people() {
        let mut d = Deck::new();
        for stick in [(-1.0, 1.0), (1.0, 0.0), (1.0, -1.0), (-1.0, 0.0)] {
            walk(&mut d, 14.0, stick);
            let (x, y) = d.pos;
            assert!((WALK[0]..=WALK[1]).contains(&x) && (WALK[2]..=WALK[3]).contains(&y));
            let magos = d.crew[0].at;
            let gap = (x - magos.0).hypot((y - magos.1) / 0.35);
            assert!(gap > 25.0, "{gap}");
        }
        // Упёрлись в людей у стены, но прошли мимо них.
        assert!(d.pos.0 < 40.0, "{:?}", d.pos);
    }

    #[test]
    fn feet_do_not_slide() {
        let mut d = Deck::new();
        walk(&mut d, 1.0, (-1.0, 0.0));
        let (x, way) = (d.pos.0, d.way);
        walk(&mut d, 1.0, (-1.0, 0.0));
        assert!((x - d.pos.0 - (d.way - way)).abs() < 0.01);
        walk(&mut d, 1.0, (0.0, 0.0));
        let still = d.pos;
        walk(&mut d, 1.0, (0.0, 0.0));
        assert_eq!(d.pos, still);
    }

    #[test]
    fn talk_has_questions_and_ends() {
        let mut d = Deck::new();
        d.stage((370.0, 196.0), None);
        walk(&mut d, 0.1, (0.0, 0.0));
        assert_eq!(d.near, Some(Spot::Crew(Who::Magos)));
        tap(&mut d, KeyCode::Char('e'));
        while d.chat.as_ref().is_some_and(|c| !c.picking) {
            tap(&mut d, KeyCode::Enter);
        }
        assert_eq!(d.picks(Who::Magos).len(), 4);
        tap(&mut d, KeyCode::Char('2'));
        assert!(d.known(Who::Magos, 1) && !d.known(Who::Magos, 0));
        assert_eq!(d.chat.as_ref().map(|c| c.picking), Some(false));
        // Пока говорят, не ходят.
        walk(&mut d, 1.0, (0.0, 0.0));
        let at = d.pos;
        walk(&mut d, 0.5, (1.0, 0.0));
        assert_eq!(d.pos, at);
        tap(&mut d, KeyCode::Esc);
        assert!(d.chat.is_none());
        assert_eq!(tap(&mut d, KeyCode::Esc), Some(Done::Leave));
    }

    #[test]
    fn every_thing_can_be_reached() {
        for (spot, x) in THINGS {
            for secs in [0.1, 7.0, 21.0] {
                let mut d = Deck::new();
                walk(&mut d, secs, (0.0, 0.0));
                d.stage((x, WALK[2] + 2.0), None);
                // Шаг на месте: люди рядом могли подвинуть.
                walk(&mut d, 0.05, (0.0, 1.0));
                assert_eq!(d.near, Some(spot), "{x} {secs}");
            }
        }
    }

    #[test]
    fn a_mug_goes_to_a_friend() {
        let mut d = Deck::new();
        d.stage((182.0, 190.0), Some(Spot::Samovar));
        assert!(d.mug && !d.picks(Who::Skull).is_empty());
        d.chat = None;
        d.touch(Spot::Crew(Who::Iris));
        let row = d.picks(Who::Iris).iter().position(|p| *p == Pick::Treat);
        d.choose(row.unwrap());
        assert!(!d.mug && d.crew[1].loved == d.time);
        assert!(!d.picks(Who::Iris).contains(&Pick::Treat));
    }

    #[test]
    fn doors_and_bench_lead_away() {
        let mut d = Deck::new();
        assert_eq!(d.touch(Spot::Door), Some(Done::Leave));
        assert_eq!(d.touch(Spot::Bench), Some(Done::Yard));
    }

    #[test]
    fn villain_answers_only_after_he_is_met_and_then_sleeps() {
        let mut d = Deck::new();
        d.touch(Spot::Projector);
        assert_eq!(d.chat.as_ref().unwrap().with, Spot::Projector);
        d.enter(lines::SIGNAL);
        d.touch(Spot::Projector);
        assert_eq!(d.chat.as_ref().unwrap().with, Spot::Crew(Who::Heretek));
        assert_eq!(d.picks(Who::Heretek).len(), 4);
        d.enter(lines::PEACE);
        assert!(d.picks(Who::Heretek) == [Pick::Bye]);
    }

    #[test]
    fn mouse_sends_the_hero_to_talk() {
        let (mut d, view) = (Deck::new(), (150, 45));
        let look = Look {
            looks: [0; 4],
            pixels: crate::config::Pixels::Octant,
            mono: false,
        };
        let mut b = Buffer::new(view.0, view.1);
        walk(&mut d, 0.1, (0.0, 0.0));
        d.draw(look, &mut b);
        let magos = d.crew[0].at;
        let aim = d.brush.screen(view, (magos.0, magos.1 - 20.0));
        d.mouse(MouseEventKind::Down(MouseButton::Left), view, aim);
        walk(&mut d, 3.0, (0.0, 0.0));
        assert_eq!(d.chat.map(|c| c.with), Some(Spot::Crew(Who::Magos)));
    }
}
