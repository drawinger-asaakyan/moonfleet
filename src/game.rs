use crate::audio::{Cue, Sound};
use crate::collision::collide;
use crate::combat::{beam_end, Shell};
use crate::config::{Config, Pixels, ShipConfig, ZOOM_STEPS};
use crate::coop::{Act, Hold, Mate, Vote};
use crate::drill::{Conduct, Session};
use crate::effects::{Effects, Rng};
use crate::enemy::{Enemy, Origin};
use crate::forge::{self, Levels, ALL};
use crate::fx::{Fx, To};
use crate::input::Key;
use crate::livery::Livery;
use crate::missile::{passes, Missile, BLAST};
use crate::physics::{Command, Event, Ship, DT};
use crate::save::Save;
use crate::settings::Designs;
use crate::ship::Design;
use crate::slash::Slash;
use crate::story::{self, Looks, Talk, LOOKS};
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};
use crate::yard::{self, Art};

/// Сколько висит надпись «выход из боя» до рестарта.
const LEFT_BATTLE_SECONDS: f64 = 2.5;
/// Сколько лежат обломки.
const WRECK_SECONDS: f64 = 8.0;
/// Радиус взрыва боеголовки, м.
const WARHEAD_RADIUS: f64 = 16.0;
/// На каком расстоянии от середины арены появляются враги.
const ENEMY_DISTANCE: f64 = 330.0;
/// Сколько можно полюбоваться победой, прежде чем начнётся разговор.
const INTERLUDE: f64 = 3.5;
/// Трофеи за отбитую волну сверх трофеев за врагов.
const WAVE_BOUNTY: u32 = 20;
/// Нажатия в первые мгновения новой сцены относятся ещё к бою.
pub(crate) const DEAF_SECONDS: f64 = 0.35;

/// Что сейчас на экране.
pub enum Stage {
    Fight,
    Talk(Talk),
    /// Кузня: выбранная строка; последняя строка ведёт в бой.
    Forge(usize),
}

pub struct Game {
    pub cfg: Config,
    pub terrain: Terrain,
    pub ship: Ship,
    pub effects: Effects,
    /// Мировая точка в центре экрана.
    pub camera: Vec2,
    /// Прицел в клетках экрана.
    pub aim: (u16, u16),
    pub paused: bool,
    pub quit: bool,
    pub time: f64,
    /// Осталось секунд до выхода из боя, если корабль за краем арены.
    pub leaving: Option<f64>,
    /// Бой покинут: сколько ещё показывать надпись.
    pub left: Option<f64>,
    /// Последний удар: скорость и время показа.
    pub hit: Option<(f64, f64)>,
    pub view: (usize, usize),
    /// Метров в клетке терминала по ширине; по высоте вдвое больше.
    pub zoom: f64,
    pub pixels: Pixels,
    pub enemies: Vec<Enemy>,
    pub shells: Vec<Shell>,
    /// Номер волны с единицы; 0: ещё не началась.
    pub wave: usize,
    pub kills: u32,
    /// Секунд до следующей волны.
    pub next_wave: Option<f64>,
    /// Сколько показывать надпись о начале волны.
    pub wave_banner: f64,
    /// Полёт без врагов.
    pub training: bool,
    /// Идёт тренировка в ангаре.
    pub drill: Option<Session>,
    /// Нажат спуск.
    pub trigger: bool,
    /// Дрожь экрана от взрывов, м.
    pub shake: f64,
    pub missiles: Vec<Missile>,
    /// Звуки, накопленные с прошлого кадра.
    pub cues: Vec<Cue>,
    pub muted: bool,
    /// Звуковая карта открылась.
    pub voice: bool,
    /// Вся картинка зелёная, как на старом мониторе.
    pub mono: bool,
    /// Доклады когитатора: время и текст.
    pub log: Vec<(f64, String)>,
    /// Сколько ещё идёт заставка.
    pub boot: f64,
    /// Игра с разговорами и кузней; иначе волны идут подряд.
    pub campaign: bool,
    pub stage: Stage,
    /// Сколько секунд длится сцена.
    pub stage_age: f64,
    pub trophies: u32,
    pub levels: Levels,
    /// Облики собеседников: выбор игрока, новая кампания его не сбрасывает.
    pub looks: Looks,
    /// Раскраска своего корабля, хранится в настройках.
    pub livery: Livery,
    /// Чертёж, по которому построен корабль; пустой: заводской.
    pub fit: Art,
    /// Трофеи, вложенные в чертёж: при разборке вернутся.
    pub invested: u32,
    /// Пора сверить корабль с чертежом игрока.
    pub(crate) refit_due: bool,
    /// Чертежи этого игрока, хранятся в настройках.
    pub designs: Designs,
    /// Волна отбита: сколько осталось до разговора.
    pub(crate) interlude: Option<f64>,
    /// Волна, счёт и трофеи к началу волны: сюда возвращает повтор.
    pub(crate) checkpoint: (usize, u32, u32),
    /// Кадров в секунду, если игрок попросил показать.
    pub fps: Option<f64>,
    alarm: f64,
    /// Что уже доложено о состоянии корабля: двигатели, орудия.
    pub(crate) reported: (usize, usize),
    /// Номера врагов, о которых журнал уже рассказал.
    seen: Vec<usize>,
    /// Номер для следующего врага.
    next_id: u64,
    rng: Rng,
    pub(crate) index: usize,
    /// Напарник в кооперативе; у второго игрока здесь корабль создателя.
    pub mate: Option<Box<Mate>>,
    /// Бой считает другой компьютер, здесь его только показывают.
    pub guest: bool,
    /// Места временно поменяны: `ship` и остальное принадлежит напарнику.
    pub(crate) swapped: bool,
    /// Прицел в мировых координатах, если он пришёл по сети.
    pub aim_at: Option<Vec2>,
    pub vote: Vote,
    /// Что показать напарнику; `None`: некому.
    pub(crate) outbox: Option<Vec<Fx>>,
    /// Что второй игрок просит сделать создателя.
    pub(crate) acts: Vec<Act>,
    /// Игра стоит и объясняет почему.
    pub hold: Option<Hold>,
    /// Игрок решил не ждать напарника.
    pub(crate) go_alone: bool,
    /// Задержка связи, мс.
    pub ping: Option<f64>,
    /// Номер совместной кампании.
    pub(crate) coop_id: u32,
    /// Растёт, когда меняются настройки боя: пора забыть старые рисунки.
    pub epoch: u32,
}

impl Game {
    pub fn new(cfg: Config, view: (usize, usize)) -> Game {
        let terrain = Terrain::moon();
        let ship = Self::spawn(&cfg.ships[0], &cfg, &terrain, 0.0);
        let (zoom, pixels) = (cfg.view.zoom, cfg.view.pixels);
        let mut game = Game {
            camera: Vec2::ZERO,
            aim: (view.0 as u16 * 2 / 3, view.1 as u16 * 2 / 5),
            cfg,
            terrain,
            ship,
            effects: Effects::default(),
            paused: false,
            quit: false,
            time: 0.0,
            leaving: None,
            left: None,
            hit: None,
            view,
            zoom,
            pixels,
            enemies: Vec::new(),
            shells: Vec::new(),
            wave: 0,
            kills: 0,
            next_wave: None,
            wave_banner: 0.0,
            training: false,
            drill: None,
            trigger: false,
            shake: 0.0,
            missiles: Vec::new(),
            cues: Vec::new(),
            muted: false,
            voice: false,
            mono: false,
            log: Vec::new(),
            boot: 0.0,
            campaign: false,
            stage: Stage::Fight,
            stage_age: 0.0,
            trophies: 0,
            levels: Levels::default(),
            looks: Looks::default(),
            livery: Livery::default(),
            fit: Art::new(),
            invested: 0,
            refit_due: false,
            designs: Designs::new(),
            interlude: None,
            checkpoint: (0, 0, 0),
            fps: None,
            alarm: 0.0,
            reported: (0, 0),
            seen: Vec::new(),
            next_id: 1,
            rng: Rng::new(1),
            index: 0,
            mate: None,
            guest: false,
            swapped: false,
            aim_at: None,
            vote: Vote::None,
            outbox: None,
            acts: Vec::new(),
            hold: None,
            go_alone: false,
            ping: None,
            coop_id: 0,
            epoch: 0,
        };
        game.schedule_wave();
        game.camera = game.camera_goal();
        game
    }

    /// Начинает кампанию с нуля: первый разговор, пустая кузня.
    pub fn begin_campaign(&mut self) {
        self.campaign = true;
        self.training = false;
        self.levels = Levels::default();
        (self.trophies, self.wave, self.kills) = (0, 0, 0);
        (self.fit, self.invested, self.refit_due) = (Art::new(), 0, true);
        (self.interlude, self.next_wave) = (None, Some(0.0));
        if let Some(m) = &mut self.mate {
            (m.levels, m.trophies, m.banked) = (Levels::default(), 0, 0);
            (m.fit, m.invested, m.refit_due) = (Art::new(), 0, true);
            self.coop_id = crate::net::random() as u32;
        }
        self.restart();
        self.talk();
        self.visit_yard();
    }

    /// Что записать, чтобы продолжить в другой раз. Вне кампании нечего.
    pub fn save(&self) -> Option<Save> {
        let (progress, talked) = self.progress();
        let ship = &self.base().name;
        let looks = self.looks;
        (self.campaign && self.mate.is_none() && !self.guest).then(|| Save {
            looks,
            fit: self.fit.clone(),
            invested: self.invested,
            ..Save::new(ship, progress, self.levels, talked)
        })
    }

    /// Волна, счёт и трофеи для сохранения и был ли уже разговор.
    pub(crate) fn progress(&self) -> ((usize, u32, u32), bool) {
        // Посреди боя верен счёт на начало волны.
        let fighting = self.next_wave.is_none() && self.interlude.is_none();
        let progress = if fighting {
            self.checkpoint
        } else {
            (self.wave, self.kills, self.trophies)
        };
        let talked = self.interlude.is_none() && !matches!(self.stage, Stage::Talk(_));
        (progress, talked)
    }

    /// Продолжает кампанию: с разговора, если его ещё не было, иначе с кузни.
    pub fn resume(&mut self, save: &Save) {
        (self.campaign, self.training) = (true, false);
        let known = self.cfg.ships.iter().position(|s| s.name == save.ship);
        self.index = known.unwrap_or(0);
        (self.fit, self.invested) = (save.fit.clone(), save.invested);
        (self.levels, self.looks) = (save.levels, save.looks);
        (self.wave, self.kills, self.trophies) = (save.wave, save.kills, save.trophies);
        (self.interlude, self.next_wave) = (None, Some(0.0));
        // Корабли или орудия в config.toml могли поменяться.
        if known.is_none() || !yard::faults(self.base(), &self.fit, &self.cfg).is_empty() {
            self.strip();
        }
        self.restart();
        if save.talked {
            self.end_talk();
        } else {
            self.talk();
        }
    }

    /// Второй игрок берёт настройки боя у создателя, а масштаб, пиксели и громкость свои.
    pub(crate) fn adopt(&mut self, mut cfg: Config) {
        (cfg.view, cfg.sound) = (self.cfg.view.clone(), self.cfg.sound.clone());
        self.cfg = cfg;
        self.epoch += 1;
        (self.index, self.levels) = (0, Levels::default());
        (self.fit, self.invested) = (Art::new(), 0);
        self.mate = None;
        self.acts.clear();
        self.restart();
        self.enter(Stage::Fight);
    }

    pub(crate) fn enter(&mut self, stage: Stage) {
        self.clear_votes();
        self.stage = stage;
        self.stage_age = 0.0;
        self.trigger = false;
    }

    pub(crate) fn talk(&mut self) {
        let waves = self.cfg.battle.waves.len();
        self.enter(Stage::Talk(Talk::new(story::scene(self.wave, waves))));
    }

    /// После разговора: в кузню, а перед самой первой волной сразу в бой.
    pub(crate) fn end_talk(&mut self) {
        if self.wave > 0 {
            self.enter(Stage::Forge(0));
            self.toll(Sound::Chime, 1.0);
        } else {
            self.enter(Stage::Fight);
        }
    }

    /// Номер выбранного корабля в `cfg.ships`.
    pub fn ship_index(&self) -> usize {
        self.index
    }

    /// Описание выбранного корабля до улучшений.
    pub fn base(&self) -> &ShipConfig {
        &self.cfg.ships[self.index]
    }

    /// Корабль по чертежу, без улучшений кузни.
    pub fn hull(&self) -> ShipConfig {
        yard::build(self.base(), &self.fit, &self.cfg)
    }

    /// Корабль, каким он выйдет в бой.
    fn plan(&self) -> ShipConfig {
        forge::apply(&self.hull(), &self.levels)
    }

    /// Трофеи уходят в чертёж или возвращаются из него, в том числе в счёт на начало волны.
    fn invest(&mut self, sum: u32) {
        let back = self.invested as i64 - sum as i64;
        for purse in [&mut self.trophies, &mut self.checkpoint.2] {
            *purse = (*purse as i64 + back).max(0) as u32;
        }
        self.invested = sum;
    }

    /// Разбирает переделки: снова заводской корабль, трофеи возвращаются.
    pub(crate) fn strip(&mut self) {
        self.invest(0);
        self.fit.clear();
    }

    /// Какой чертёж игрок приготовил для нынешнего корабля.
    /// `None`: напарник его ещё не прислал.
    fn wanted_fit(&self) -> Option<Art> {
        let theirs = self.mate.as_ref().filter(|_| self.swapped);
        let art = match theirs {
            Some(m) => {
                let ours = |w: &&(u8, Art)| w.0 as usize == self.index;
                m.wish.as_ref().filter(ours)?.1.clone()
            }
            None => (self.designs.get(&self.base().name).cloned()).unwrap_or_default(),
        };
        // В ангаре орудие берут на пробу.
        let trial = self.drill.as_ref().and_then(|s| s.drill.weapon);
        let art = match trial {
            Some(w) => yard::rearm(self.base(), &art, &self.cfg.weapons[w], &self.cfg),
            None => art,
        };
        Some(if yard::stock(self.base(), &art) {
            Art::new()
        } else {
            art
        })
    }

    /// Посреди волны корабль не перестраивают.
    pub(crate) fn docked(&self) -> bool {
        let fighting = matches!(self.stage, Stage::Fight) && self.next_wave.is_none();
        !fighting || self.training || self.cfg.battle.waves.is_empty()
    }

    /// Перестраивает корабль по чертежу игрока, если пора и если хватает трофеев.
    pub(crate) fn visit_yard(&mut self) {
        if self.guest || !self.refit_due || !self.docked() {
            return;
        }
        self.refit_due = false;
        let Some(art) = self.wanted_fit().filter(|a| *a != self.fit) else {
            return;
        };
        if !yard::faults(self.base(), &art, &self.cfg).is_empty() {
            return self.tell("ЧЕРТЁЖ НЕ ГОДИТСЯ. КОРАБЛЬ ПРЕЖНИЙ");
        }
        let price = match self.campaign {
            true => yard::surcharge(self.base(), &art, &self.cfg),
            false => 0,
        };
        let purse = self.trophies + self.invested;
        if price > purse {
            let lack = price - purse;
            return self.tell(format!("НА ЧЕРТЁЖ НЕ ХВАТАЕТ ТРОФЕЕВ: {lack}"));
        }
        self.invest(price);
        self.fit = art;
        self.refit();
        self.emit(self.own_cue(Sound::Anvil, 1.0), To::Me);
        self.tell("ВЕРФЬ: КОРАБЛЬ СОБРАН ПО ЧЕРТЕЖУ");
    }

    /// Игрок закончил чертёж. Одиночную волну перестройка начинает заново.
    pub fn order_refit(&mut self) {
        self.refit_due = true;
        if self.guest || self.wanted_fit().is_none_or(|a| a == self.fit) {
            return;
        }
        if !self.docked() {
            if self.mate.is_some() {
                return self.tell("КОРАБЛЬ ПЕРЕСОБЕРУТ ПОСЛЕ ВОЛНЫ");
            }
            self.restart();
        }
        self.visit_yard();
    }

    /// Ставит улучшения на корабль, не сдвигая его с места.
    pub(crate) fn refit(&mut self) {
        let old = &self.ship;
        let design = Design::new(&self.plan(), &self.cfg);
        let mut ship = Ship::new(design, old.pos, &self.cfg);
        (ship.vel, ship.angle, ship.spin) = (old.vel, old.angle, old.spin);
        ship.computer = old.computer;
        self.ship = ship;
        self.reported = (0, 0);
    }

    /// Покупает улучшение или уходит в бой, если выбрана последняя строка.
    pub(crate) fn buy(&mut self, row: usize) {
        if row >= ALL.len() {
            self.enter(Stage::Fight);
            self.schedule_wave();
            return;
        }
        match forge::price(self.levels[row]) {
            Some(price) if price <= self.trophies => {
                self.trophies -= price;
                self.levels[row] += 1;
                self.refit();
                self.emit(self.own_cue(Sound::Anvil, 1.0), To::Me);
            }
            _ => self.emit(self.own_cue(Sound::Alarm, 0.6), To::Me),
        }
    }

    /// Клавиши разговора и кузни. false: идёт бой, клавишу разбирает он.
    fn press_scene(&mut self, key: Key) -> bool {
        let deaf = self.stage_age < DEAF_SECONDS;
        let go = matches!(key, Key::Confirm | Key::Boost | Key::Fire);
        match &mut self.stage {
            Stage::Fight => return false,
            _ if deaf => {}
            Stage::Talk(talk) if matches!(key, Key::NextShip | Key::PrevShip) => {
                let step = if key == Key::NextShip { 1 } else { LOOKS - 1 };
                let look = &mut self.looks[talk.line().who as usize];
                *look = (*look + step) % LOOKS;
            }
            Stage::Talk(talk) => {
                if key == Key::Quit || (go && !talk.advance()) {
                    self.end_talk();
                }
            }
            Stage::Forge(row) => {
                let rows = ALL.len() + 1;
                match key {
                    Key::Up => *row = (*row + rows - 1) % rows,
                    Key::Down => *row = (*row + 1) % rows,
                    Key::Quit => self.buy(ALL.len()),
                    _ if go => {
                        let row = *row;
                        self.buy(row);
                    }
                    _ => {}
                }
            }
        }
        true
    }

    /// Мышь двинулась: в кузне выбирает строку под собой.
    pub fn hover(&mut self) {
        if let (Stage::Forge(row), Some(at)) =
            (&mut self.stage, crate::scenes::row_at(self.view, self.aim))
        {
            *row = at;
        }
    }

    /// Щелчок левой кнопкой. false: это выстрел.
    pub fn click(&mut self) -> bool {
        match self.stage {
            _ if self.hold.is_some() => {}
            _ if self.boot > 0.0 => self.press(Key::Confirm),
            Stage::Fight => return false,
            Stage::Talk(_) => self.press(Key::Confirm),
            Stage::Forge(_) => {
                if crate::scenes::row_at(self.view, self.aim).is_some() {
                    self.hover();
                    self.press(Key::Confirm);
                }
            }
        }
        true
    }

    /// Корабль в стольких метрах от середины арены.
    fn spawn(ship: &ShipConfig, cfg: &Config, terrain: &Terrain, offset: f64) -> Ship {
        let width = cfg.world.arena_width;
        let x = (width / 2.0 + offset).clamp(width * 0.05, width * 0.95);
        let pos = v2(x, terrain.height(x) + 90.0);
        Ship::new(Design::new(ship, cfg), pos, cfg)
    }

    pub fn restart(&mut self) {
        self.respawn();
        self.terrain.heal();
        self.as_mate(|g| g.respawn());
        self.effects.particles.clear();
        self.effects.beams.clear();
        self.effects.rifts.clear();
        self.enemies.clear();
        self.shells.clear();
        self.missiles.clear();
        self.log.clear();
        self.seen.clear();
        if !self.campaign {
            (self.wave, self.kills) = (0, 0);
        } else if self.next_wave.is_none() && self.interlude.is_none() {
            // Проигранная волна повторяется с теми же улучшениями.
            (self.wave, self.kills, self.trophies) = self.checkpoint;
            if let Some(m) = &mut self.mate {
                m.trophies = m.banked;
            }
        }
        (self.wave_banner, self.shake) = (0.0, 0.0);
        if self.interlude.is_none() {
            self.schedule_wave();
        }
        self.left = None;
        self.camera = self.camera_goal();
    }

    /// Новый целый корабль на старте.
    pub(crate) fn respawn(&mut self) {
        let computer = self.ship.computer;
        let design = self.plan();
        // Вдвоём встают по сторонам от середины.
        let offset = match (&self.mate, self.swapped) {
            (None, _) => self.drill_offset().unwrap_or(0.0),
            (_, false) => -40.0,
            (_, true) => 40.0,
        };
        self.ship = Self::spawn(&design, &self.cfg, &self.terrain, offset);
        self.ship.computer = computer;
        self.reported = (0, 0);
        (self.leaving, self.hit) = (None, None);
    }

    /// Доклад в журнал когитатора, в кооперативе обоим.
    pub fn report(&mut self, text: impl Into<String>) {
        self.emit(Fx::Say(text.into()), To::All);
    }

    /// Доклад только тому, кого он касается.
    pub fn tell(&mut self, text: impl Into<String>) {
        self.emit(Fx::Say(text.into()), To::Me);
    }

    fn cue(&mut self, sound: Sound, at: Vec2, gain: f64) {
        self.emit(Fx::Cue { sound, at, gain }, To::All);
    }

    /// Сигнал на мостике: каждый слышит его у себя.
    pub(crate) fn toll(&mut self, sound: Sound, gain: f64) {
        self.emit(self.own_cue(sound, gain), To::Me);
        self.as_mate(|g| g.emit(g.own_cue(sound, gain), To::Me));
    }

    fn own_cue(&self, sound: Sound, gain: f64) -> Fx {
        Fx::Cue {
            sound,
            at: self.ship.pos,
            gain,
        }
    }

    /// Взрыв: огонь, звук и дрожь экрана.
    fn explode(&mut self, at: Vec2, drift: Vec2, size: f64) {
        // Взрыв у самого грунта роет воронку: чем выше он был, тем она меньше.
        let (r, high) = (size * 0.9, at.y - self.terrain.height(at.x));
        if high < r {
            let r = (r * r - high.max(0.0).powi(2)).sqrt();
            self.terrain.crater(at.x, r, 1.0);
        }
        self.emit(Fx::Explode { at, drift, size }, To::All);
    }

    /// Показывает здесь и откладывает для напарника.
    pub(crate) fn emit(&mut self, fx: Fx, to: To) {
        let theirs = to == To::All || (to == To::Me && self.swapped);
        let ours = to != To::Me || !self.swapped;
        if let Some(outbox) = self.outbox.as_mut().filter(|_| theirs) {
            outbox.push(fx.clone());
        }
        if ours {
            self.play(fx);
        }
    }

    pub(crate) fn play(&mut self, fx: Fx) {
        match fx {
            Fx::Cue { sound, at, gain } => self.hear(sound, at, gain),
            Fx::Explode { at, drift, size } => {
                self.effects.explosion(at, drift, size);
                self.hear(Sound::Explosion(size as f32), at, 0.35 + size * 0.07);
                self.shake_from(at, size * 0.2);
            }
            Fx::Puff { at, drift, size } => self.effects.explosion(at, drift, size),
            Fx::Burst { at, amount, speed } => self.effects.burst(at, amount as usize, speed),
            Fx::Sparks { at, back, amount } => self.effects.sparks(at, back, amount as usize),
            Fx::Flash { at, vel } => self.effects.flash(at, vel),
            Fx::Shake { at, power } => self.shake_from(at, power),
            Fx::Beam { from, to } => {
                self.effects.beam(from, to);
                self.hear(Sound::Beam, from, 1.0);
                self.shake_from(from, 0.9);
            }
            Fx::Warp { from, to, size } => {
                self.effects.warp(from, to, size);
                self.hear(Sound::Warp, to, 1.0);
                self.shake_from(to, 1.7);
            }
            Fx::Say(text) => {
                self.log.push((self.time, text));
                if self.log.len() > 8 {
                    self.log.remove(0);
                }
                self.hear(Sound::Click, self.ear(), 1.0);
            }
        }
    }

    pub(crate) fn hear(&mut self, sound: Sound, at: Vec2, gain: f64) {
        let way = at - self.ear();
        self.cues.push(Cue {
            sound,
            pan: (way.x / 130.0).clamp(-0.8, 0.8) as f32,
            gain: (gain / (1.0 + way.len() / 110.0)) as f32,
        });
    }

    pub fn press(&mut self, key: Key) {
        if key == Key::Abort {
            self.quit = true;
            return;
        }
        if self.hold.is_some() {
            return self.press_hold(key);
        }
        if self.boot > 0.0 {
            // Любая клавиша пропускает заставку.
            self.boot = 0.0;
            if key != Key::Quit {
                return;
            }
        }
        let anywhere = matches!(key, Key::Mute | Key::Mono | Key::Pixels | Key::Fps);
        if !anywhere && (self.guest || self.mate.is_some()) {
            if !self.press_coop(key) {
                return;
            }
        } else if !anywhere && self.press_scene(key) {
            return;
        }
        match key {
            Key::Quit => self.quit = true,
            Key::Pause => self.paused = !self.paused,
            Key::Restart => self.restart(),
            Key::Computer => self.ship.computer = !self.ship.computer,
            Key::NextShip | Key::PrevShip => {
                let n = self.cfg.ships.len();
                let step = if key == Key::NextShip { 1 } else { n - 1 };
                self.strip();
                self.index = (self.index + step) % n;
                if let Some(s) = &mut self.drill {
                    s.drill.ship = self.index;
                }
                self.restart();
                self.refit_due = true;
                self.visit_yard();
                let about = self.cfg.ships[self.index].about.clone();
                if !about.is_empty() {
                    self.report(about);
                }
            }
            Key::Engine(i) => self.ship.toggle_engine(i),
            Key::ZoomIn => {
                let closer = ZOOM_STEPS.iter().rev().find(|&&z| z < self.zoom);
                self.zoom = *closer.unwrap_or(&self.zoom);
            }
            Key::ZoomOut => {
                let farther = ZOOM_STEPS.iter().find(|&&z| z > self.zoom);
                self.zoom = *farther.unwrap_or(&self.zoom);
            }
            Key::Missile => self.launch_missile(),
            Key::Warp => self.warp(),
            Key::Mute => self.muted = !self.muted,
            Key::Mono => self.mono = !self.mono,
            Key::Pixels => {
                self.pixels = match self.pixels {
                    Pixels::Octant => Pixels::Quadrant,
                    Pixels::Quadrant => Pixels::Half,
                    Pixels::Half | Pixels::Auto => Pixels::Octant,
                }
            }
            // В ангаре и так тренировка.
            Key::Training if self.drill.is_some() => {}
            Key::Training => {
                self.training = !self.training;
                self.restart();
            }
            // Случайно кампанию не бросить: только с разбитого корабля или с учений.
            Key::NewGame if self.campaign && (!self.ship.alive() || self.training) => {
                self.begin_campaign()
            }
            Key::Fps => self.fps = self.fps.xor(Some(0.0)),
            Key::Fire | Key::Confirm | Key::NewGame | Key::Abort | Key::Menu => {}
            Key::Yard | Key::Bridge => {}
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Boost => {}
        }
    }

    /// Один шаг физики.
    pub fn step(&mut self, cmd: Command) {
        if self.paused || self.hold.is_some() {
            return;
        }
        if self.boot > 0.0 {
            self.boot -= DT;
            return;
        }
        self.tick_scene();
        self.settle_votes();
        self.visit_yard();
        self.as_mate(|g| g.visit_yard());
        if !matches!(self.stage, Stage::Fight) {
            return;
        }
        if let Some(t) = self.left {
            self.left = Some(t - DT);
            if t <= DT {
                self.restart();
            }
            return;
        }
        self.fly(cmd);
        if let Some(cmd) = self.mate.as_ref().map(|m| m.cmd) {
            self.as_mate(|g| g.fly(cmd));
        }
        self.battle();
        self.tick_effects();
        self.check_arena();
        self.as_mate(|g| g.check_arena());
        self.follow();
    }

    /// Часы, искры и дрожь: от правил боя не зависят.
    pub(crate) fn tick_effects(&mut self) {
        let fade = |hit: Option<(f64, f64)>| hit.map(|(s, t)| (s, t - DT)).filter(|h| h.1 > 0.0);
        self.hit = fade(self.hit);
        if let Some(m) = &mut self.mate {
            m.hit = fade(m.hit);
        }
        self.effects.step(&self.terrain, self.cfg.world.gravity);
        self.shake *= 1.0 - DT * 6.0;
    }

    pub(crate) fn follow(&mut self) {
        self.camera += (self.camera_goal() - self.camera) * (DT * 4.0);
    }

    /// Ход корабля по приказу.
    fn fly(&mut self, cmd: Command) {
        let event = self.ship.step(cmd, &self.cfg, &self.terrain);
        if let Some(Event::Hit(_, speed)) = event {
            self.hit = Some((speed, 2.0));
        }
        let (at, radius) = (self.ship.pos, self.ship.design.radius);
        self.show(event, at, radius);
        plough(&mut self.terrain, &self.ship);
    }

    /// Время сцены и голос собеседника.
    pub(crate) fn tick_scene(&mut self) {
        self.time += DT;
        self.stage_age += DT;
        if let Stage::Talk(talk) = &mut self.stage {
            let before = talk.typed();
            talk.age += DT;
            // Слог на каждые три буквы.
            if !talk.finished() && talk.typed() / 3 > before / 3 {
                let lilt = 1.0 + (talk.typed() * 7 % 5) as f32 * 0.04;
                let voice = Sound::Voice(talk.line().who.pitch() * lilt);
                self.hear(voice, self.ear(), 1.0);
            }
        }
    }

    /// Искры, взрывы и воронка от удара корабля радиуса `radius` о грунт.
    fn show(&mut self, event: Option<Event>, ship: Vec2, radius: f64) {
        match event {
            Some(Event::Hit(at, speed)) => {
                self.terrain
                    .crater(at.x, 1.5 + speed * 0.15 + radius * 0.05, 0.5);
                self.burst(at, 30, speed);
                self.cue(Sound::Crunch((speed / 15.0) as f32), at, 0.8);
            }
            Some(Event::Crash(at)) => {
                // Корпус вминает грунт под собой, а не только там, где коснулся первым.
                let x = (at.x + ship.x) / 2.0;
                self.terrain.crater(x, 4.0 + radius * 0.45, 0.9);
                self.burst(at, 80, 18.0);
                self.explode(ship, Vec2::ZERO, 12.0);
                self.cue(Sound::Crunch(1.0), at, 1.0);
            }
            None => {}
        }
    }

    fn burst(&mut self, at: Vec2, amount: u16, speed: f64) {
        self.emit(Fx::Burst { at, amount, speed }, To::All);
    }

    fn shake_from(&mut self, at: Vec2, power: f64) {
        let near = 1.0 - (at - self.ear()).len() / 200.0;
        self.shake = self.shake.max(power * near).min(3.0);
    }

    /// Мировая точка под прицелом.
    pub fn aim_point(&self) -> Vec2 {
        if let Some(at) = self.aim_at {
            return at;
        }
        let (x, y) = (self.aim.0 as f64 + 0.5, self.aim.1 as f64 + 0.5);
        self.camera
            + v2(
                (x - self.view.0 as f64 / 2.0) * self.zoom,
                (self.view.1 as f64 / 2.0 - y) * self.zoom * 2.0,
            )
    }

    /// Ближайший к точке живой враг.
    pub fn nearest_enemy(&self, to: Vec2) -> Option<&Ship> {
        (self.enemies.iter().map(|e| &e.ship))
            .filter(|s| s.alive())
            .min_by(|a, b| (a.pos - to).len().total_cmp(&(b.pos - to).len()))
    }

    /// Пуск по врагу, ближайшему к прицелу.
    pub(crate) fn launch_missile(&mut self) {
        if self.paused {
            return;
        }
        let aim = self.aim_point();
        let target = (self.enemies.iter())
            .filter(|e| e.ship.alive())
            .min_by(|a, b| {
                let far = |e: &Enemy| (e.ship.pos - aim).len();
                far(a).total_cmp(&far(b))
            })
            .map(|e| e.id);
        if target.is_none() {
            self.tell("ЦЕЛЬ НЕ ЗАХВАЧЕНА");
        } else if let Some(m) = self.ship.launch(true, target) {
            self.cue(Sound::Launch, m.pos, 0.9);
            self.missiles.push(m);
            self.tell("РАКЕТА ОСВЯЩЕНА И ПУЩЕНА");
        } else if self.ship.missiles == 0 {
            self.tell("РАКЕТНЫЕ ШАХТЫ ПУСТЫ");
        }
    }

    fn fly_missiles(&mut self, gravity: f64) {
        let mut missiles = std::mem::take(&mut self.missiles);
        missiles.retain_mut(|m| {
            let target = if m.friendly {
                let mut alive = self.enemies.iter().filter(|e| e.ship.alive());
                let marked = alive.clone().find(|e| Some(e.id) == m.target);
                // Цель погибла: берёт следующую.
                marked.or_else(|| alive.next()).map(|e| &e.ship)
            } else {
                m.target = self.prey(m.target, m.pos);
                self.player(m.target).filter(|s| s.alive())
            };
            let from = m.advance(target.map(|s| (s.pos, s.vel)), gravity);
            let to = m.pos;
            if m.burning() && self.rng.unit() < 0.3 {
                self.effects.trail(to - m.dir * 2.0, m.dir * -12.0);
            }
            let mut ships: Vec<&mut Ship> = if m.friendly {
                self.enemies.iter_mut().map(|e| &mut e.ship).collect()
            } else {
                players(&mut self.ship, &mut self.mate).collect()
            };
            let hit = (ships.iter_mut())
                .filter(|s| !s.crashed)
                .find_map(|s| s.trace(from, to).map(|(_, at)| (s, at)));
            if let Some((ship, at)) = hit {
                let power = self.cfg.battle.missile_damage * m.power;
                let blasts = ship.blast(at, BLAST, power);
                let drift = ship.vel;
                self.explode(at, drift, 7.0);
                for blast in blasts {
                    self.explode(blast, drift, 5.0);
                }
                return false;
            }
            if self.terrain.blocks(to) || m.expired() {
                self.explode(to, Vec2::ZERO, 5.0);
                return false;
            }
            true
        });
        self.missiles = missiles;

        // Писк, пока в игрока летит ракета.
        self.alarm -= DT;
        if self.alarm <= 0.0 && self.anyone_alive() && self.missiles.iter().any(|m| !m.friendly) {
            self.alarm = 0.5;
            self.toll(Sound::Alarm, 0.8);
        }
    }

    /// Столкновения всех пар кораблей.
    fn ram(&mut self) {
        let mut rams = Vec::new();
        for i in 0..self.enemies.len() {
            let (head, tail) = self.enemies.split_at_mut(i);
            let Enemy {
                ship: own,
                impact,
                kin,
                ..
            } = &mut tail[0];
            for (ship, hit) in seats(&mut self.ship, &mut self.hit, &mut self.mate) {
                let Some(ram) = collide(ship, own) else {
                    continue;
                };
                if own.design.cfg.warhead > 0.0 && own.alive() {
                    own.dead = true;
                    *impact = Some(ram.at);
                }
                if ram.speed > 4.0 {
                    *hit = Some((ram.speed, 2.0));
                }
                rams.push(ram);
            }
            let others = head.iter_mut().filter(|e| e.kin != *kin);
            rams.extend(others.filter_map(|e| collide(&mut e.ship, own)));
        }
        for ram in rams.into_iter().filter(|r| r.speed > 1.5) {
            self.burst(ram.at, 6 + ram.speed as u16, ram.speed);
            self.cue(
                Sound::Crunch((ram.speed / 30.0).min(1.0) as f32),
                ram.at,
                0.9,
            );
            self.jolt(ram.at, ram.speed * 0.06);
            for blast in ram.blasts {
                self.explode(blast, Vec2::ZERO, 5.0);
            }
        }
    }

    /// Боеголовка ранит всех вокруг, и своих тоже.
    fn detonate(&mut self, at: Vec2, drift: Vec2, power: f64) {
        self.explode(at, drift, 12.0);
        let mut blasts = Vec::new();
        for ship in players(&mut self.ship, &mut self.mate)
            .chain(self.enemies.iter_mut().map(|e| &mut e.ship))
            .filter(|s| !s.crashed)
        {
            blasts.extend(ship.blast(at, WARHEAD_RADIUS, power));
        }
        for blast in blasts {
            self.explode(blast, Vec2::ZERO, 5.0);
        }
    }

    /// Новый враг `kind` (номер с единицы). О незнакомом рассказывает журнал.
    pub(crate) fn add_enemy(&mut self, kind: usize, at: Vec2) {
        let round = self.wave.saturating_sub(1) / self.cfg.battle.waves.len().max(1);
        let paired = self.mate.as_ref().is_some_and(|m| m.present);
        let origin = Origin {
            kind,
            round,
            paired,
        };
        let ship = Ship::new(origin.design(&self.cfg), at, &self.cfg);
        let cfg = &self.cfg.enemies[kind - 1];
        let hint = format!("{}: {}", cfg.name.to_uppercase(), cfg.about);
        let known = cfg.about.is_empty() || self.seen.contains(&kind);
        let mut enemy = Enemy::new(ship, self.next_id);
        enemy.origin = origin;
        self.enemies.push(enemy);
        self.next_id += 1;
        if !known {
            self.seen.push(kind);
            self.report(hint);
        }
    }

    /// Докладывает о новых потерях корабля.
    fn report_losses(&mut self) {
        let s = &self.ship;
        let engines = s.engines.iter().take(s.design.main_engines);
        let lost = (
            engines.filter(|e| e.broken).count(),
            (0..s.guns.len()).filter(|&i| !s.gun_works(i)).count(),
        );
        if s.alive() {
            if lost.0 > self.reported.0 {
                self.tell("ДВИГАТЕЛЬ УМОЛК. МОЛИТЕСЬ");
            }
            if lost.1 > self.reported.1 {
                self.tell("ОРУДИЕ ПОТЕРЯНО");
            }
        }
        self.reported = lost;
    }

    /// Орудия, враги, снаряды и волны.
    fn battle(&mut self) {
        let gravity = self.cfg.world.gravity;
        let aim = self.aim_point();
        let quiet = !self.ship.charging();
        let mut fired = (self.ship).operate_guns(aim, self.trigger, gravity, true, &mut self.rng);
        if let Some(fx) = self.hum(quiet) {
            self.emit(fx, To::All);
        }
        for ship in std::iter::once(&self.ship).chain(partner(&self.mate)) {
            self.effects.smoulder(ship);
            self.effects.dust(ship, &self.terrain);
        }
        let seed = self.mate.as_ref().map_or(0, |m| m.shot_seed);
        let helped = self.as_mate(|g| {
            let (aim, mut rng) = (g.aim_point(), Rng::new(seed));
            let quiet = !g.ship.charging();
            let fired = (g.ship).operate_guns(aim, g.trigger, gravity, true, &mut rng);
            if let Some(fx) = g.hum(quiet) {
                g.emit(fx, To::Here);
            }
            fired
        });
        fired.extend(
            helped
                .into_iter()
                .flatten()
                .map(|s| Shell { owner: 1, ..s }),
        );

        let places: Vec<Vec2> = self.enemies.iter().map(|e| e.ship.pos).collect();
        let mut enemies = std::mem::take(&mut self.enemies);
        let (mut drones, mut warheads) = (Vec::new(), Vec::new());
        for (i, enemy) in enemies.iter_mut().enumerate() {
            let friends: Vec<Vec2> = (places.iter().enumerate())
                .filter(|(j, _)| *j != i)
                .map(|(_, p)| *p)
                .collect();
            let locked = enemy.lock.is_some();
            enemy.prey = self.prey(enemy.prey, enemy.ship.pos);
            let target = self.player(enemy.prey).unwrap_or(&self.ship);
            let mut orders = enemy.decide(target, &friends, &self.cfg, &self.terrain);
            if let Some(s) = &self.drill {
                s.tame(&mut orders);
                if s.drill.conduct != Conduct::Fight {
                    enemy.lock = None;
                }
            }
            if enemy.lock.is_some() && !locked {
                self.cue(Sound::Alarm, enemy.ship.pos, 0.6);
            }
            if let Some(kind) = orders.release {
                let below = enemy.ship.design.rows as f64 * 2.0 + 8.0;
                drones.push((kind, enemy.ship.pos - v2(0.0, below)));
            }
            let ship = &mut enemy.ship;
            let event = ship.step(orders.command, &self.cfg, &self.terrain);
            ship.ammo = ship.ammo.max(1);
            let rng = &mut enemy.rng;
            fired.extend(ship.operate_guns(orders.aim, orders.fire, gravity, false, rng));
            let missile = orders.missile.then(|| ship.launch(false, None)).flatten();
            self.effects.smoulder(ship);
            self.effects.dust(ship, &self.terrain);
            if let Some(m) = missile {
                self.cue(Sound::Launch, m.pos, 0.9);
                self.missiles.push(m);
                self.report("ВНИМАНИЕ: ВРАЖЕСКАЯ РАКЕТА");
            }
            // Погибший корабль рвётся на лету.
            let ship = &enemy.ship;
            let often = if ship.design.cut.is_some() { 1.5 } else { 5.0 };
            if ship.dead && !ship.crashed && self.rng.unit() < DT * often {
                let r = ship.design.radius * 0.6;
                let at = ship.pos + v2(self.rng.range(-r, r), self.rng.range(-r, r) * 0.5);
                self.explode(at, ship.vel, 3.0);
            }
            if ship.crashed {
                enemy.wreck_time += DT;
            }
            if !ship.alive() && !enemy.counted {
                enemy.counted = true;
                self.kills += 1;
                self.trophies += ship.design.cfg.bounty;
                if let Some(m) = &mut self.mate {
                    m.trophies += ship.design.cfg.bounty;
                }
                // Разрубленный не тонет в огне: должно быть видно, как расходятся половины.
                let size = if ship.design.cut.is_some() { 2.5 } else { 9.0 };
                self.explode(ship.pos, ship.vel, size);
                self.report("ЕРЕТИК ПОВЕРЖЕН. СЛАВА ОМНИССИИ");
                let power = ship.design.cfg.warhead;
                if power > 0.0 {
                    warheads.push((enemy.impact.unwrap_or(ship.pos), ship.vel, power));
                    // От корабля с боеголовкой ничего не остаётся.
                    enemy.ship.crashed = true;
                    enemy.wreck_time = f64::INFINITY;
                }
            }
            self.show(event, enemy.ship.pos, enemy.ship.design.radius);
            plough(&mut self.terrain, &enemy.ship);
        }
        enemies.retain(|e| e.wreck_time < WRECK_SECONDS);
        self.enemies = enemies;
        for (at, drift, power) in warheads {
            self.detonate(at, drift, power);
        }
        for (kind, at) in drones {
            self.add_enemy(kind, at);
            self.report("ИЗ АНГАРА ВЫЛЕТЕЛ ДРОН");
        }

        for s in &fired {
            // Свои выстрелы второй игрок уже увидел.
            let to = if s.owner == 1 { To::Here } else { To::All };
            for fx in shot(s, &self.terrain) {
                self.emit(fx, to);
            }
        }
        let (beams, shells): (Vec<Shell>, Vec<Shell>) = fired.iter().partition(|s| s.beam > 0.0);
        beams.into_iter().for_each(|s| self.lance(s));
        self.shells.extend(shells);
        self.fly_shells(gravity);
        self.fly_missiles(gravity);
        self.ram();
        self.report_losses();
        self.as_mate(|g| g.report_losses());
        self.run_waves();
        self.run_drill();
    }

    /// Вой лазера, который только что начал копить заряд.
    pub(crate) fn hum(&self, quiet: bool) -> Option<Fx> {
        let gun = (0..self.ship.guns.len()).find(|&i| self.ship.guns[i].charge > 0.0);
        let time = self.ship.design.guns[gun.filter(|_| quiet)?].gun.charge;
        Some(self.own_cue(Sound::Charge(time as f32), 0.8))
    }

    /// Луч бьёт сразу на всю длину и режет всех на пути, ближних первыми.
    pub(crate) fn lance(&mut self, shot: Shell) {
        let dir = shot.vel * (1.0 / shot.vel.len());
        let from = shot.pos;
        let to = beam_end(from, dir, shot.beam, &self.terrain);
        // Чужие ракеты на пути сгорают.
        let (burnt, rest) = (std::mem::take(&mut self.missiles).into_iter())
            .partition(|m| m.friendly != shot.friendly && passes(from, to, m.pos, 3.0));
        self.missiles = rest;
        let burnt: Vec<Missile> = burnt;
        for m in burnt {
            self.explode(m.pos, Vec2::ZERO, 4.0);
        }

        let mut power = shot.damage;
        if shot.friendly {
            let mut enemies = std::mem::take(&mut self.enemies);
            let mut order: Vec<usize> = (0..enemies.len()).collect();
            let far = |e: &Enemy| (e.ship.pos - from).dot(dir);
            order.sort_by(|&a, &b| far(&enemies[a]).total_cmp(&far(&enemies[b])));
            for i in order {
                let enemy = &mut enemies[i];
                if power <= 0.0 || enemy.ship.crashed {
                    continue;
                }
                let Some(mut slash) = enemy.ship.slice(from, to, power) else {
                    continue;
                };
                power = slash.rest;
                let severed = enemy.ship.sever(&mut slash);
                let (drift, origin, kin) = (enemy.ship.vel, enemy.origin, enemy.kin);
                let cut = !severed.parts.is_empty();
                for part in severed.parts {
                    let mut piece = Enemy::new(part, self.next_id);
                    self.next_id += 1;
                    (piece.origin, piece.counted, piece.kin) = (origin, true, kin);
                    enemies.push(piece);
                }
                for at in severed.crumbs {
                    self.burst(at, 12, 14.0);
                }
                self.scorch(&slash, dir, drift, cut);
                if cut {
                    let middle = slash.melted[slash.melted.len() / 2];
                    self.cue(Sound::Crunch(1.0), middle, 1.0);
                    self.jolt(middle, 2.2);
                    self.report("КРИТИЧЕСКИЙ РЕЗ: КОРАБЛЬ РАЗРУБЛЕН");
                } else if slash.critical {
                    self.report("КРИТИЧЕСКОЕ ПОПАДАНИЕ");
                }
            }
            self.enemies = enemies;
        } else {
            let mut slashes = Vec::new();
            for ship in players(&mut self.ship, &mut self.mate).filter(|s| !s.crashed) {
                if let Some(slash) = ship.slice(from, to, power) {
                    power = slash.rest;
                    slashes.push((slash, ship.vel));
                }
            }
            for (slash, drift) in slashes {
                self.scorch(&slash, dir, drift, false);
            }
        }
        if self.terrain.blocks(to) {
            self.sparks(to, self.terrain.normal(to.x), 14);
            if to.y <= self.terrain.height(to.x) {
                self.terrain.crater(to.x, 2.6, 1.0);
            }
            let (at, drift, size) = (to, Vec2::ZERO, 1.5);
            self.emit(Fx::Puff { at, drift, size }, To::All);
        }
    }

    /// Огонь и искры вдоль прожжённого пути.
    fn scorch(&mut self, slash: &Slash, dir: Vec2, drift: Vec2, cut: bool) {
        let step = slash.melted.len().div_ceil(7).max(1);
        for &at in slash.melted.iter().step_by(step) {
            self.sparks(at, -dir, 6);
            let size = if cut { 0.7 } else { 1.4 };
            self.emit(Fx::Puff { at, drift, size }, To::All);
        }
        if let Some(&at) = slash.melted.first() {
            self.cue(Sound::Hit, at, 1.0);
        }
        // Баки рвутся, но обломки за огнём должны быть видны.
        let (most, size) = if cut { (3, 2.5) } else { (usize::MAX, 5.0) };
        for &blast in slash.blasts.iter().take(most) {
            self.explode(blast, drift, size);
        }
    }

    fn fly_shells(&mut self, gravity: f64) {
        let mut shells = std::mem::take(&mut self.shells);
        shells.retain_mut(|shell| {
            let from = shell.advance(gravity);
            let to = shell.pos;
            // Чужую ракету можно сбить.
            let downed = (self.missiles.iter())
                .position(|m| m.friendly != shell.friendly && passes(from, to, m.pos, 2.0));
            if let Some(i) = downed {
                let at = self.missiles.swap_remove(i).pos;
                self.explode(at, Vec2::ZERO, 4.0);
                return false;
            }
            let mut ships: Vec<&mut Ship> = if shell.friendly {
                self.enemies.iter_mut().map(|e| &mut e.ship).collect()
            } else {
                players(&mut self.ship, &mut self.mate).collect()
            };
            let hit = (ships.iter_mut())
                .filter(|s| !s.crashed)
                .find_map(|s| s.trace(from, to).map(|(m, at)| (s, m, at)));
            if let Some((ship, module, at)) = hit {
                let dir = shell.vel * (1.0 / shell.vel.len());
                let blasts = ship.strike(module, shell.damage, dir * shell.damage);
                let drift = ship.vel;
                self.sparks(at, -dir, 4 + (shell.damage / 8.0) as u16);
                self.cue(Sound::Hit, at, 0.25 + shell.damage * 0.006);
                if shell.damage > 30.0 {
                    let size = 2.0;
                    self.emit(Fx::Puff { at, drift, size }, To::All);
                }
                let power = if shell.friendly {
                    0.0
                } else {
                    0.012 * shell.damage
                };
                self.jolt(at, power);
                for blast in blasts {
                    self.explode(blast, drift, 5.0);
                }
                return false;
            }
            if self.terrain.walled(to) {
                self.sparks(from, -shell.vel * (1.0 / shell.vel.len()), 5);
                return false;
            }
            if to.y <= self.terrain.height(to.x) {
                self.sparks(to, self.terrain.normal(to.x), 5);
                // Калибр виден по воронке.
                self.terrain
                    .crater(to.x, 1.2 + shell.damage.sqrt() * 0.2, 0.8);
                return false;
            }
            !shell.expired()
        });
        self.shells = shells;
    }

    fn sparks(&mut self, at: Vec2, back: Vec2, amount: u16) {
        self.emit(Fx::Sparks { at, back, amount }, To::All);
    }

    fn jolt(&mut self, at: Vec2, power: f64) {
        self.emit(Fx::Shake { at, power }, To::All);
    }

    pub(crate) fn schedule_wave(&mut self) {
        let fight = !self.training && !self.cfg.battle.waves.is_empty();
        self.next_wave = fight.then_some(self.cfg.battle.pause);
        self.checkpoint = (self.wave, self.kills, self.trophies);
        if let Some(m) = &mut self.mate {
            m.banked = m.trophies;
        }
    }

    fn run_waves(&mut self) {
        self.wave_banner = (self.wave_banner - DT).max(0.0);
        if !self.anyone_alive() {
            return;
        }
        if let Some(t) = self.interlude {
            self.interlude = Some(t - DT);
            if t <= DT {
                self.interlude = None;
                self.next_wave = Some(self.cfg.battle.pause);
                self.effects.particles.clear();
                self.enemies.clear();
                self.talk();
            }
        } else if let Some(t) = self.next_wave {
            self.next_wave = Some(t - DT);
            if t <= DT {
                self.start_wave();
            }
        } else if self.wave > 0 && !self.training && self.enemies.iter().all(|e| e.counted) {
            self.recover();
            self.as_mate(|g| g.recover());
            // Недолетевшие вражеские снаряды победу не портят.
            self.shells.retain(|s| s.friendly);
            self.missiles.retain(|m| m.friendly);
            self.toll(Sound::Victory, 1.0);
            self.report("РЕМОНТ ЗАВЕРШЁН, ДУХ МАШИНЫ ДОВОЛЕН");
            self.trophies += WAVE_BOUNTY;
            if let Some(m) = &mut self.mate {
                m.trophies += WAVE_BOUNTY;
            }
            if self.campaign {
                self.interlude = Some(INTERLUDE);
            } else {
                self.schedule_wave();
            }
        }
    }

    /// После победы: целого чинят, погибший получает корабль заново.
    fn recover(&mut self) {
        if self.ship.alive() {
            self.ship.repair();
            self.reported = (0, 0);
        } else {
            self.respawn();
        }
    }

    fn start_wave(&mut self) {
        let waves = &self.cfg.battle.waves;
        // После последней волны всё сначала, и каждый круг добавляет врагов.
        let (round, number) = (self.wave / waves.len(), self.wave % waves.len());
        let mut list = waves[number].clone();
        list.extend((0..3 * round).map(|i| (number + i) % self.cfg.enemies.len() + 1));
        self.wave += 1;
        self.next_wave = None;
        self.wave_banner = 2.5;
        self.toll(Sound::Chime, 1.0);
        self.report(format!("АУСПЕК: ЕРЕТИКОВ {}", list.len()));
        for (i, &kind) in list.iter().enumerate() {
            let side = if (i + self.wave).is_multiple_of(2) {
                -1.0
            } else {
                1.0
            };
            let offset = side * (ENEMY_DISTANCE + 40.0 * (i / 2) as f64);
            let width = self.cfg.world.arena_width;
            let x = (width / 2.0 + offset).clamp(width * 0.05, width * 0.95);
            let y = self.terrain.height(x) + 90.0 + 20.0 * i as f64;
            self.add_enemy(kind, v2(x, y));
        }
    }

    /// Волна отбита, скоро разговор.
    pub fn victorious(&self) -> bool {
        self.interlude.is_some()
    }

    fn check_arena(&mut self) {
        let (p, w) = (self.ship.pos, &self.cfg.world);
        let inside = (0.0..=w.arena_width).contains(&p.x) && p.y <= w.arena_height;
        if inside || !self.ship.alive() {
            self.leaving = None;
            return;
        }
        let rest = self.leaving.unwrap_or(w.exit_seconds) - DT;
        self.leaving = Some(rest);
        if rest <= 0.0 {
            self.leaving = None;
            if self.mate.is_some() {
                // Напарник продолжает бой, поэтому повтора волны нет.
                self.ship.abandon();
                self.tell("КОРАБЛЬ БРОСИЛ БОЙ. ПОЗОР");
            } else {
                self.left = Some(LEFT_BATTLE_SECONDS);
            }
        }
    }

    /// Упреждение по скорости и сдвиг в сторону прицела.
    pub(crate) fn camera_goal(&self) -> Vec2 {
        let ship = self.focus();
        let cell = v2(self.zoom, self.zoom * 2.0);
        let size = v2(self.view.0 as f64 * cell.x, self.view.1 as f64 * cell.y);
        let aim = v2(
            self.aim.0 as f64 * cell.x - size.x / 2.0,
            size.y / 2.0 - self.aim.1 as f64 * cell.y,
        );
        let limit = |v: f64, max: f64| v.clamp(-max, max);
        let lead = v2(
            limit(ship.vel.x * 0.8, size.x * 0.25),
            limit(ship.vel.y * 0.8, size.y * 0.2),
        );
        // В бою камера сдвигается к ближайшему врагу.
        let foe = self
            .nearest_enemy(ship.pos)
            .map(|e| e.pos - ship.pos)
            .filter(|d| d.len() < 260.0)
            .unwrap_or(Vec2::ZERO);
        let shift = lead + aim * 0.3 + foe * 0.35;
        let mut goal = ship.pos + v2(limit(shift.x, size.x * 0.33), limit(shift.y, size.y * 0.3));
        // Не тратим экран на подземелье.
        goal.y = goal.y.max(size.y / 2.0 - 6.0);
        match self.terrain.hall {
            Some(hall) => crate::hall::frame(goal, hall, size),
            None => goal,
        }
    }
}

/// Скользящий по грунту корпус оставляет борозду.
fn plough(terrain: &mut Terrain, ship: &Ship) {
    if let Some((x, speed)) = ship.scrape {
        terrain.scrape(x, 1.6, (speed * 0.002).min(0.04));
    }
}

/// Корабль напарника, если он в бою.
fn partner(mate: &Option<Box<Mate>>) -> Option<&Ship> {
    mate.as_ref().filter(|m| m.present).map(|m| &m.ship)
}

/// Корабли обоих игроков; отдельной функцией, чтобы не занимать всю игру.
fn players<'a>(
    own: &'a mut Ship,
    mate: &'a mut Option<Box<Mate>>,
) -> impl Iterator<Item = &'a mut Ship> {
    let mate = mate.as_mut().filter(|m| m.present);
    std::iter::once(own).chain(mate.map(|m| &mut m.ship))
}

type Seat<'a> = (&'a mut Ship, &'a mut Option<(f64, f64)>);

/// То же вместе с отметкой о последнем ударе.
fn seats<'a>(
    own: &'a mut Ship,
    hit: &'a mut Option<(f64, f64)>,
    mate: &'a mut Option<Box<Mate>>,
) -> impl Iterator<Item = Seat<'a>> {
    let mate = mate.as_mut().filter(|m| m.present);
    std::iter::once((own, hit)).chain(mate.map(|m| (&mut m.ship, &mut m.hit)))
}

/// Вспышка и звук выстрела.
pub(crate) fn shot(s: &Shell, terrain: &Terrain) -> [Fx; 2] {
    let gain = 0.3 + s.damage * 0.006;
    if s.beam > 0.0 {
        let dir = s.vel * (1.0 / s.vel.len());
        let (at, from) = (s.pos, s.pos);
        let to = beam_end(from, dir, s.beam, terrain);
        let vel = Vec2::ZERO;
        return [Fx::Flash { at, vel }, Fx::Beam { from, to }];
    }
    [
        Fx::Flash {
            at: s.pos,
            vel: s.vel * 0.05,
        },
        Fx::Cue {
            sound: Sound::Shot(s.damage as f32),
            at: s.pos,
            gain,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT;

    fn battle() -> Game {
        Game::new(Config::parse(DEFAULT).unwrap(), (120, 40))
    }
    fn game() -> Game {
        let mut g = battle();
        g.press(Key::Training);
        g
    }
    /// Держит прицел на упреждённой точке ближайшего врага и стреляет.
    fn shoot_nearest(g: &mut Game) {
        g.trigger = false;
        let Some(at) = (g.nearest_enemy(g.ship.pos)).map(|e| crate::combat::lead(&g.ship, e))
        else {
            return;
        };
        let cell = (at - g.camera) * (1.0 / g.zoom);
        let (x, y) = (cell.x + 60.0, 20.0 - cell.y / 2.0);
        if (0.0..120.0).contains(&x) && (0.0..40.0).contains(&y) {
            g.aim = (x as u16, y as u16);
            g.trigger = true;
        }
    }

    #[test]
    fn missile_finds_enemy_and_can_be_shot_down() {
        let mut g = battle();
        run(&mut g, Command::default(), 8.0);
        let before: f64 = g.enemies[0].ship.integrity();
        let stock = g.ship.missiles;
        g.press(Key::Missile);
        assert_eq!((g.missiles.len(), g.ship.missiles), (1, stock - 1));
        for _ in 0..(7.5 / DT) as usize {
            g.step(Command::default());
            if g.missiles.iter().all(|m| !m.friendly) {
                break;
            }
        }
        assert!(g.kills > 0 || g.enemies[0].ship.integrity() < before);

        // Снаряд игрока сбивает вражескую ракету.
        let mut g = game();
        let at = g.ship.pos + v2(60.0, 0.0);
        g.missiles.push(Missile {
            pos: at,
            vel: Vec2::ZERO,
            dir: v2(-1.0, 0.0),
            friendly: false,
            target: None,
            power: 1.0,
            age: 0.0,
        });
        g.shells.push(Shell {
            pos: at - v2(3.0, 0.0),
            vel: v2(200.0, 0.0),
            damage: 10.0,
            friendly: true,
            owner: 0,
            age: 0.0,
            beam: 0.0,
        });
        run(&mut g, Command::default(), 0.05);
        assert!(g.missiles.is_empty() && g.shells.is_empty());
        assert!(g.ship.integrity() > 0.999);
    }

    #[test]
    fn enemy_missile_hurts_player_and_raises_alarm() {
        let mut g = game();
        g.missiles.push(Missile {
            pos: g.ship.pos + v2(120.0, 40.0),
            vel: Vec2::ZERO,
            dir: v2(-1.0, 0.0),
            friendly: false,
            target: None,
            power: 1.0,
            age: 0.5,
        });
        run(&mut g, Command::default(), 5.0);
        assert!(g.missiles.is_empty() && g.ship.integrity() < 0.95);
        assert!(g.cues.iter().any(|c| c.sound == Sound::Alarm));
    }

    /// Учебная арена с одним врагом по имени.
    fn duel(name: &str, offset: Vec2) -> Game {
        let mut g = game();
        let kind = g.cfg.enemies.iter().position(|e| e.name == name).unwrap() + 1;
        g.add_enemy(kind, g.ship.pos + offset);
        g
    }

    #[test]
    fn fanatic_rams_and_explodes() {
        let mut g = duel("Фанатик", v2(150.0, 0.0));
        run(&mut g, Command::default(), 12.0);
        assert!(g.kills == 1 && g.enemies.is_empty());
        assert!(g.ship.integrity() < 0.97, "{}", g.ship.integrity());
    }

    #[test]
    fn shot_down_fanatic_hurts_his_neighbours() {
        let mut g = duel("Фанатик", v2(250.0, 0.0));
        g.add_enemy(1, g.ship.pos + v2(250.0, 12.0));
        g.enemies[0].ship.dead = true;
        run(&mut g, Command::default(), 0.05);
        assert!(g.enemies.len() == 1 && g.enemies[0].ship.integrity() < 1.0);
        assert!(g.ship.integrity() > 0.999);
    }

    #[test]
    fn sniper_warns_with_a_beam_before_firing() {
        let mut g = duel("Гарпия", v2(130.0, 0.0));
        let mut beam = 0.0;
        while g.shells.is_empty() {
            assert!(g.time < 10.0, "не выстрелила");
            g.step(Command::default());
            beam += if g.enemies[0].lock.is_some() { DT } else { 0.0 };
        }
        assert!(beam > 1.3, "{beam}");
        run(&mut g, Command::default(), 1.0);
        assert!(g.ship.integrity() < 1.0);
    }

    #[test]
    fn bomber_attacks_from_above() {
        let mut g = duel("Коршун", v2(120.0, 40.0));
        for _ in 0..(20.0 / DT) as usize {
            g.step(Command::default());
            if let Some(bomb) = g.shells.first() {
                assert!(bomb.pos.y > g.ship.pos.y);
                run(&mut g, Command::default(), 8.0);
                assert!(g.ship.integrity() < 1.0);
                return;
            }
        }
        panic!("не сбросил ни одной бомбы");
    }

    #[test]
    fn hive_releases_a_limited_number_of_drones() {
        let mut g = duel("Улей", v2(300.0, 60.0));
        let mut most = 0;
        for _ in 0..(20.0 / DT) as usize {
            g.step(Command::default());
            g.ship.repair();
            most = most.max(g.enemies.len());
        }
        assert_eq!(most, 4);
        run(&mut g, Command::default(), 0.1);
        let ids: std::collections::HashSet<u64> = g.enemies.iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), g.enemies.len());
        // Дроны изредка бьются друг о друга, но не все сразу.
        assert!(g.kills <= 1, "погибло {}", g.kills);
    }

    #[test]
    fn every_enemy_flies_without_crashing() {
        for kind in 1..=battle().cfg.enemies.len() {
            let mut g = game();
            g.add_enemy(kind, g.ship.pos + v2(-260.0, 30.0));
            let warhead = g.enemies[0].ship.design.cfg.warhead > 0.0;
            for _ in 0..(20.0 / DT) as usize {
                g.step(Command::default());
                g.ship.repair();
            }
            let name = &g.cfg.enemies[kind - 1].name;
            assert!(warhead || g.enemies[0].ship.alive(), "{name} разбился");
        }
    }

    #[test]
    fn hints_fit_the_journal() {
        let cfg = battle().cfg;
        for s in &cfg.enemies {
            let hint = format!("{}: {}", s.name, s.about);
            assert!(hint.chars().count() <= 37, "{hint}");
        }
        assert!(cfg.ships.iter().all(|s| s.about.chars().count() <= 37));
    }

    #[test]
    fn waves_repeat_with_reinforcements() {
        let mut g = battle();
        let waves = g.cfg.battle.waves.clone();
        g.wave = waves.len();
        g.start_wave();
        assert_eq!(g.enemies.len(), waves[0].len() + 3);
        let first = g.enemies[0].ship.design.cfg.armor;
        assert!((first / g.cfg.enemies[0].armor - 1.25).abs() < 1e-9);
    }

    /// Кампания, в которой пропущен первый разговор.
    fn campaign() -> Game {
        let mut g = battle();
        g.begin_campaign();
        assert!(matches!(g.stage, Stage::Talk(_)));
        // Нажатие в первый миг относится ещё к бою.
        g.press(Key::Quit);
        assert!(matches!(g.stage, Stage::Talk(_)));
        run(&mut g, Command::default(), 0.5);
        g.press(Key::Quit);
        assert!(matches!(g.stage, Stage::Fight) && !g.quit);
        g
    }
    fn win(g: &mut Game) {
        while g.enemies.is_empty() {
            g.step(Command::default());
        }
        g.enemies.iter_mut().for_each(|e| e.ship.dead = true);
        run(g, Command::default(), 0.1);
    }

    #[test]
    fn victory_leads_through_talk_and_forge_to_the_next_wave() {
        let mut g = campaign();
        win(&mut g);
        assert_eq!((g.wave, g.trophies), (1, 60));
        run(&mut g, Command::default(), 4.0);
        assert!(matches!(g.stage, Stage::Talk(_)));
        let mut presses = 0;
        while matches!(g.stage, Stage::Talk(_)) {
            run(&mut g, Command::default(), 0.5);
            g.press(Key::Confirm);
            presses += 1;
            assert!(presses < 50);
        }
        run(&mut g, Command::default(), 0.5);
        // Плиты за 30, вторая ступень за 60 уже не по карману.
        let armor = g.ship.design.cfg.armor;
        g.press(Key::Confirm);
        g.press(Key::Confirm);
        assert_eq!((g.levels[0], g.trophies), (1, 30));
        assert!(g.ship.design.cfg.armor > armor && g.ship.integrity() > 0.999);
        g.press(Key::Up);
        g.press(Key::Confirm);
        assert!(matches!(g.stage, Stage::Fight) && g.next_wave.is_some());
        run(&mut g, Command::default(), 5.5);
        assert_eq!((g.wave, g.enemies.len()), (2, 3));

        // Повтор волны: улучшения на месте, трофеи за неё не копятся.
        g.enemies[1].ship.dead = true;
        run(&mut g, Command::default(), 0.1);
        assert!(g.trophies > 30);
        g.press(Key::Restart);
        assert_eq!((g.wave, g.kills, g.trophies, g.levels[0]), (1, 1, 30, 1));
        run(&mut g, Command::default(), 5.5);
        assert_eq!(g.wave, 2);

        // Новая кампания не начнётся от случайной клавиши.
        g.press(Key::NewGame);
        assert_eq!(g.wave, 2);
        g.ship.crashed = true;
        g.press(Key::NewGame);
        assert_eq!((g.wave, g.trophies, g.levels), (0, 0, Levels::default()));
    }

    #[test]
    fn every_speaker_keeps_a_chosen_look() {
        let mut g = battle();
        g.begin_campaign();
        run(&mut g, Command::default(), 0.5);
        g.press(Key::PrevShip);
        assert_eq!(g.looks, [3, 0, 0, 0]);
        g.press(Key::NextShip);
        g.press(Key::NextShip);
        assert_eq!(g.looks, [1, 0, 0, 0]);
        g.press(Key::Confirm);
        g.press(Key::Confirm);
        g.press(Key::NextShip);
        assert_eq!(g.looks, [1, 1, 0, 0]);
        g.begin_campaign();
        assert_eq!(g.save().unwrap().looks, [1, 1, 0, 0]);
    }

    #[test]
    fn saved_campaign_continues_from_the_same_place() {
        let again = |g: &Game| {
            let mut fresh = battle();
            fresh.resume(&g.save().unwrap());
            assert_eq!(fresh.save(), g.save());
            fresh
        };
        assert_eq!(battle().save(), None);
        let mut g = campaign();
        assert!(matches!(again(&g).stage, Stage::Fight));
        g.press(Key::NextShip);
        assert_eq!(again(&g).base().name, g.base().name);

        // Победа уже засчитана, даже если выйти до разговора.
        win(&mut g);
        let after = again(&g);
        assert_eq!((after.wave, after.trophies), (1, 60));
        assert!(matches!(after.stage, Stage::Talk(_)));
        run(&mut g, Command::default(), 4.5);
        g.press(Key::Quit);
        run(&mut g, Command::default(), 0.5);
        g.press(Key::Confirm);
        let mut after = again(&g);
        assert!(matches!(after.stage, Stage::Forge(_)));
        assert_eq!((after.levels[0], after.trophies), (1, 30));
        assert_eq!(after.ship.design.cfg.armor, g.ship.design.cfg.armor);

        // Выход посреди боя: волна сначала, сбитые в ней не в счёт.
        g.press(Key::Quit);
        let before = g.save();
        run(&mut g, Command::default(), 5.5);
        g.enemies[1].ship.dead = true;
        run(&mut g, Command::default(), 0.1);
        assert!(g.trophies > 30);
        assert_eq!(g.save(), before);
        run(&mut after, Command::default(), 0.5);
        after.press(Key::Quit);
        run(&mut after, Command::default(), 5.5);
        assert_eq!((after.wave, after.enemies.len()), (2, 3));
    }

    /// Корабль с лазером держит спуск, пока луч не разрубит цель.
    #[test]
    fn beam_cuts_a_ship_and_the_kill_counts_once() {
        let mut g = Game::new(Config::parse(DEFAULT).unwrap(), (150, 45));
        let weapon = g.cfg.weapons.iter().position(|w| w.gun.beam > 0.0);
        g.enter_hall(crate::drill::Drill {
            ship: 1,
            weapon,
            foe: 2,
            count: 1,
            ..Default::default()
        });
        (0..30).for_each(|_| g.step(Command::default()));
        let tank = |s: &Ship| {
            let m = s
                .design
                .modules
                .iter()
                .find(|m| m.kind == crate::ship::ModuleKind::Tank);
            s.to_world(m.unwrap().pos + v2(1.0, 0.0))
        };
        g.aim_at = Some(tank(&g.enemies[0].ship));
        g.trigger = true;
        let mut shots = 0;
        for _ in 0..12 * crate::physics::TICK_HZ {
            g.step(Command::default());
            shots = shots.max(g.effects.beams.len());
            if g.kills > 0 {
                break;
            }
        }
        g.trigger = false;
        assert!(shots > 0, "луч не выстрелил");
        assert!(g.enemies.len() > 1, "не разрубил");
        assert!(g.enemies.iter().all(|e| !e.ship.alive()));
        (0..30).for_each(|_| g.step(Command::default()));
        assert_eq!(g.kills, 1);
        // Половины расходятся.
        let gap = (g.enemies[0].ship.pos - g.enemies[1].ship.pos).len();
        (0..60).for_each(|_| g.step(Command::default()));
        let later = (g.enemies[0].ship.pos - g.enemies[1].ship.pos).len();
        assert!(later > gap + 1.0, "{gap} {later}");
    }

    #[test]
    fn training_does_not_win_or_lose_campaign_progress() {
        let mut g = campaign();
        win(&mut g);
        g.press(Key::Training);
        g.interlude = None;
        run(&mut g, Command::default(), 1.0);
        assert!(g.interlude.is_none() && g.trophies <= 60);
        g.press(Key::Training);
        assert!(g.next_wave.is_some());
    }

    #[test]
    fn mouse_talks_and_buys() {
        let mut g = campaign();
        assert!(!g.click());
        g.trophies = 100;
        g.wave = 1;
        g.enter(Stage::Forge(0));
        run(&mut g, Command::default(), 0.5);
        let at = |g: &Game, row| {
            (0..g.view.1 as u16)
                .flat_map(|y| (0..g.view.0 as u16).map(move |x| (x, y)))
                .find(|&p| crate::scenes::row_at(g.view, p) == Some(row))
        };
        g.aim = at(&g, 3).unwrap();
        assert!(g.click() && g.levels[3] == 1 && g.trophies == 70);
        g.aim = (0, 0);
        assert!(g.click() && g.trophies == 70);
        g.aim = at(&g, ALL.len()).unwrap();
        assert!(g.click() && matches!(g.stage, Stage::Fight));
    }

    #[test]
    fn training_has_no_enemies() {
        let mut g = game();
        run(&mut g, Command::default(), 12.0);
        assert!(g.enemies.is_empty() && g.wave == 0);
    }

    #[test]
    fn aimed_fire_clears_first_wave() {
        let mut g = battle();
        let mut spent = 0;
        for _ in 0..(60.0 / DT) as usize {
            shoot_nearest(&mut g);
            spent = spent.max(g.ship.design.cfg.gun.ammo - g.ship.ammo);
            g.step(Command::default());
            if g.kills > 0 {
                break;
            }
        }
        assert_eq!((g.wave, g.kills), (1, 1));
        // Победа сразу чинит и заряжает корабль.
        assert!(g.ship.alive() && g.ship.ammo == g.ship.design.cfg.gun.ammo);
        assert!(spent > 0);
        g.trigger = false;
        run(&mut g, Command::default(), 0.1);
        assert!(g.next_wave.is_some() && g.ship.integrity() > 0.999);
        run(&mut g, Command::default(), 5.0);
        assert_eq!(g.wave, 2);
    }

    #[test]
    fn enemies_hurt_a_passive_player_and_stay_airborne() {
        let mut g = battle();
        run(&mut g, Command::default(), 25.0);
        assert!(g.ship.integrity() < 1.0);
        assert!(g.enemies.iter().all(|e| e.ship.alive()));
    }

    #[test]
    fn dead_ship_falls_and_battle_can_restart() {
        let mut g = battle();
        let bridges: Vec<usize> = (0..g.ship.hp.len())
            .filter(|&i| g.ship.design.modules[i].glyph == '@')
            .collect();
        for i in bridges {
            g.ship.strike(i, 1e4, Vec2::ZERO);
        }
        assert!(g.ship.dead && !g.ship.crashed);
        run(&mut g, Command::default(), 12.0);
        assert!(g.ship.crashed);
        g.press(Key::Restart);
        assert!(g.ship.alive() && g.enemies.is_empty() && g.kills == 0);
    }
    fn run(g: &mut Game, cmd: Command, seconds: f64) {
        for _ in 0..(seconds / DT).round() as usize {
            g.step(cmd);
        }
    }

    #[test]
    fn leaving_arena_counts_down_and_restarts() {
        let mut g = game();
        g.ship.pos.x = -30.0;
        run(&mut g, Command::default(), 2.0);
        assert!(g.leaving.is_some_and(|t| (t - 3.0).abs() < 0.1));
        g.ship.pos.x = 50.0;
        run(&mut g, Command::default(), 0.1);
        assert!(g.leaving.is_none());
        g.ship.pos.x = -30.0;
        run(&mut g, Command::default(), 5.1);
        assert!(g.left.is_some());
        run(&mut g, Command::default(), 2.6);
        assert!(g.left.is_none() && g.ship.pos.x > 500.0);
    }

    #[test]
    fn pause_and_ship_switch() {
        let mut g = game();
        g.press(Key::Pause);
        let before = g.ship.pos;
        run(
            &mut g,
            Command {
                thrust: v2(1.0, 0.0),
                boost: false,
            },
            1.0,
        );
        assert_eq!(g.ship.pos, before);
        g.press(Key::Pause);
        let first = g.ship.mass();
        g.press(Key::NextShip);
        assert!(g.ship.mass() > first);
        (1..g.cfg.ships.len()).for_each(|_| g.press(Key::NextShip));
        assert!((g.ship.mass() - first).abs() < 1.0);
        g.press(Key::PrevShip);
        g.press(Key::NextShip);
        assert!((g.ship.mass() - first).abs() < 1.0);
    }

    #[test]
    fn battle_leaves_marks_on_the_ground_until_a_restart() {
        let mut g = game();
        let level = |g: &Game, x: f64| g.terrain.height(x) - g.terrain.virgin(x);
        let shell = |x: f64, y: f64, damage| Shell {
            pos: v2(x, y),
            vel: v2(0.0, -150.0),
            damage,
            friendly: true,
            owner: 0,
            age: 0.0,
            beam: 0.0,
        };
        // Мелкий и крупный снаряд.
        for (x, damage) in [(500.0, 12.0), (530.0, 260.0)] {
            let y = g.terrain.height(x) + 5.0;
            g.shells.push(shell(x, y, damage));
        }
        run(&mut g, Command::default(), 0.2);
        assert!(level(&g, 530.0) < level(&g, 500.0) && level(&g, 500.0) < -0.3);
        // Взрыв высоко над грунтом его не трогает.
        g.explode(v2(700.0, g.terrain.height(700.0) + 30.0), Vec2::ZERO, 7.0);
        assert_eq!(level(&g, 700.0), 0.0);

        // Разбившийся корабль роет воронку и ложится на её дно, а не висит.
        let x = g.ship.pos.x;
        g.ship.vel = v2(0.0, -40.0);
        g.ship.dead = true;
        run(&mut g, Command::default(), 6.0);
        assert!(g.ship.crashed);
        assert!((-20..=20).any(|d| level(&g, x + d as f64) < -2.0));
        let gap = |c: &Vec2| {
            let p = g.ship.to_world(*c);
            p.y - g.terrain.height(p.x)
        };
        let low = g
            .ship
            .design
            .contacts
            .iter()
            .map(gap)
            .fold(f64::MAX, f64::min);
        assert!(low < 0.1, "висит на {low} м");
        g.press(Key::Restart);
        assert!((0..1200).all(|x| level(&g, x as f64) == 0.0));
    }

    #[test]
    fn sliding_hull_ploughs_a_furrow() {
        let mut g = game();
        g.ship.computer = false;
        let half = g.ship.design.rows as f64 * 2.0;
        g.ship.pos = v2(560.0, g.terrain.height(560.0) + half + 0.2);
        g.ship.vel = v2(14.0, -1.0);
        run(&mut g, Command::default(), 1.0);
        let marks = (1100..1300).filter(|x| g.terrain.soot(*x as f64 * 0.5) > 0.2);
        assert!(marks.count() > 8);
    }

    #[test]
    fn low_flight_raises_dust() {
        let mut g = game();
        g.ship.pos.y = g.terrain.height(600.0) + 20.0;
        run(&mut g, Command::default(), 1.0);
        assert!(g.effects.particles.len() > 5);
    }

    /// Чертёж первого корабля с добавкой сверху: дороже заводского на `price` с чем-то.
    fn custom(g: &Game, glyphs: &str) -> Art {
        let base = &g.cfg.ships[0];
        let mut art: Art = base.art.iter().map(|l| l.replace('^', "#")).collect();
        let wide = art[0].chars().count();
        art.insert(0, format!("{glyphs:^wide$}"));
        assert_eq!(yard::faults(base, &art, &g.cfg), Vec::<String>::new());
        art
    }

    #[test]
    fn campaign_pays_for_the_plan_and_gets_it_back() {
        let mut g = battle();
        let name = g.cfg.ships[0].name.clone();
        let art = custom(&g, "SSS");
        let price = yard::surcharge(&g.cfg.ships[0], &art, &g.cfg);
        assert!(price > 0);
        g.designs.insert(name.clone(), art.clone());
        g.begin_campaign();
        // Денег ещё нет: корабль заводской, но чертёж не потерян.
        assert!(g.fit.is_empty() && g.invested == 0);
        (g.trophies, g.checkpoint.2) = (price + 7, price + 7);
        g.order_refit();
        assert_eq!((g.trophies, g.invested, &g.fit), (7, price, &art));
        assert_eq!(g.ship.shield, 3.0 * yard::GENERATOR);
        // Сохранение помнит чертёж.
        let save = g.save().unwrap();
        let mut h = battle();
        h.resume(&save);
        assert_eq!((h.trophies, h.invested, &h.fit), (7, price, &art));
        assert_eq!(h.ship.design.modules.len(), g.ship.design.modules.len());
        // Улучшения кузни ложатся поверх.
        h.levels[1] = 1;
        h.refit();
        assert!(h.ship.shield_limit() > g.ship.shield_limit());
        // Посреди боя перестройка возвращает к началу волны и не печатает трофеи.
        g.end_talk();
        run(&mut g, Command::default(), 7.0);
        assert!(g.wave == 1 && g.next_wave.is_none());
        g.trophies += 500;
        g.designs.clear();
        g.order_refit();
        assert_eq!((g.wave, g.trophies, g.invested), (0, price + 7, 0));
        assert!(g.fit.is_empty() && g.ship.shield == 0.0);
        // Другой корабль: вложенное возвращается.
        g.designs.insert(name, art);
        g.order_refit();
        assert_eq!(g.trophies, 7);
        g.press(Key::NextShip);
        assert_eq!((g.trophies, g.invested), (price + 7, 0));
        g.press(Key::PrevShip);
        assert_eq!((g.trophies, g.invested), (7, price));
    }

    #[test]
    fn mixed_guns_fire_from_their_own_stores() {
        let mut g = battle();
        let art = custom(&g, "cc##cc");
        g.designs.insert(g.cfg.ships[0].name.clone(), art);
        g.order_refit();
        assert_eq!(g.ship.guns.len(), 6);
        let full = g.ship.rounds();
        assert_eq!(full.0, full.1);
        g.trigger = true;
        g.aim_at = Some(g.ship.pos + v2(200.0, 30.0));
        run(&mut g, Command::default(), 4.0);
        let heavy = g.ship.design.guns.iter().zip(&g.ship.guns);
        let spent: u32 = heavy
            .filter(|(s, _)| !s.shared)
            .map(|(s, gun)| s.gun.ammo - gun.ammo)
            .sum();
        assert!((2..=5).contains(&spent), "{spent}");
        assert!(g.ship.ammo < g.ship.design.cfg.gun.ammo);
        g.ship.repair();
        assert_eq!(g.ship.rounds(), full);
    }
}
