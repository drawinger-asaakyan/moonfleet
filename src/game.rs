use crate::audio::{Cue, Sound};
use crate::collision::collide;
use crate::combat::Shell;
use crate::config::{Config, Pixels, ShipConfig, ZOOM_STEPS};
use crate::effects::{Effects, Rng};
use crate::enemy::Enemy;
use crate::forge::{self, Levels, ALL};
use crate::input::Key;
use crate::missile::{passes, Missile, BLAST};
use crate::physics::{Command, Event, Ship, DT};
use crate::save::Save;
use crate::ship::Design;
use crate::story::{self, Looks, Talk, LOOKS};
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};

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
const DEAF_SECONDS: f64 = 0.35;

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
    /// Волна отбита: сколько осталось до разговора.
    interlude: Option<f64>,
    /// Волна, счёт и трофеи к началу волны: сюда возвращает повтор.
    checkpoint: (usize, u32, u32),
    /// Кадров в секунду, если игрок попросил показать.
    pub fps: Option<f64>,
    alarm: f64,
    /// Что уже доложено о состоянии корабля: двигатели, орудия.
    reported: (usize, usize),
    /// Номера врагов, о которых журнал уже рассказал.
    seen: Vec<usize>,
    /// Номер для следующего врага.
    next_id: u64,
    rng: Rng,
    index: usize,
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
            interlude: None,
            checkpoint: (0, 0, 0),
            fps: None,
            alarm: 0.0,
            reported: (0, 0),
            seen: Vec::new(),
            next_id: 1,
            rng: Rng::new(1),
            index: 0,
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
        (self.interlude, self.next_wave) = (None, Some(0.0));
        self.restart();
        self.talk();
    }

    /// Что записать, чтобы продолжить в другой раз. Вне кампании нечего.
    pub fn save(&self) -> Option<Save> {
        // Посреди боя верен счёт на начало волны.
        let fighting = self.next_wave.is_none() && self.interlude.is_none();
        let progress = if fighting {
            self.checkpoint
        } else {
            (self.wave, self.kills, self.trophies)
        };
        let talked = self.interlude.is_none() && !matches!(self.stage, Stage::Talk(_));
        let ship = &self.base().name;
        let looks = self.looks;
        (self.campaign).then(|| Save {
            looks,
            ..Save::new(ship, progress, self.levels, talked)
        })
    }

    /// Продолжает кампанию: с разговора, если его ещё не было, иначе с кузни.
    pub fn resume(&mut self, save: &Save) {
        (self.campaign, self.training) = (true, false);
        let known = self.cfg.ships.iter().position(|s| s.name == save.ship);
        self.index = known.unwrap_or(0);
        (self.levels, self.looks) = (save.levels, save.looks);
        (self.wave, self.kills, self.trophies) = (save.wave, save.kills, save.trophies);
        (self.interlude, self.next_wave) = (None, Some(0.0));
        self.restart();
        if save.talked {
            self.end_talk();
        } else {
            self.talk();
        }
    }

    fn enter(&mut self, stage: Stage) {
        self.stage = stage;
        self.stage_age = 0.0;
        self.trigger = false;
    }

    fn talk(&mut self) {
        let waves = self.cfg.battle.waves.len();
        self.enter(Stage::Talk(Talk::new(story::scene(self.wave, waves))));
    }

    /// После разговора: в кузню, а перед самой первой волной сразу в бой.
    fn end_talk(&mut self) {
        if self.wave > 0 {
            self.enter(Stage::Forge(0));
            self.cue(Sound::Chime, self.ship.pos, 1.0);
        } else {
            self.enter(Stage::Fight);
        }
    }

    /// Описание выбранного корабля до улучшений.
    pub fn base(&self) -> &ShipConfig {
        &self.cfg.ships[self.index]
    }

    /// Ставит улучшения на корабль, не сдвигая его с места.
    fn refit(&mut self) {
        let old = &self.ship;
        let design = Design::new(&forge::apply(self.base(), &self.levels), &self.cfg);
        let mut ship = Ship::new(design, old.pos, &self.cfg);
        (ship.vel, ship.angle, ship.spin) = (old.vel, old.angle, old.spin);
        ship.computer = old.computer;
        self.ship = ship;
        self.reported = (0, 0);
    }

    /// Покупает улучшение или уходит в бой, если выбрана последняя строка.
    fn buy(&mut self, row: usize) {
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
                self.cue(Sound::Anvil, self.ship.pos, 1.0);
            }
            _ => self.cue(Sound::Alarm, self.ship.pos, 0.6),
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
        let computer = self.ship.computer;
        let design = forge::apply(self.base(), &self.levels);
        self.ship = Self::spawn(&design, &self.cfg, &self.terrain, 0.0);
        self.ship.computer = computer;
        self.effects.particles.clear();
        self.enemies.clear();
        self.shells.clear();
        self.missiles.clear();
        self.log.clear();
        self.seen.clear();
        self.reported = (0, 0);
        if !self.campaign {
            (self.wave, self.kills) = (0, 0);
        } else if self.next_wave.is_none() && self.interlude.is_none() {
            // Проигранная волна повторяется с теми же улучшениями.
            (self.wave, self.kills, self.trophies) = self.checkpoint;
        }
        (self.wave_banner, self.shake) = (0.0, 0.0);
        if self.interlude.is_none() {
            self.schedule_wave();
        }
        (self.leaving, self.left, self.hit) = (None, None, None);
        self.camera = self.camera_goal();
    }

    /// Доклад в журнал когитатора.
    pub fn report(&mut self, text: impl Into<String>) {
        self.log.push((self.time, text.into()));
        if self.log.len() > 8 {
            self.log.remove(0);
        }
        self.cue(Sound::Click, self.ship.pos, 1.0);
    }

    fn cue(&mut self, sound: Sound, at: Vec2, gain: f64) {
        let way = at - self.ship.pos;
        self.cues.push(Cue {
            sound,
            pan: (way.x / 130.0).clamp(-0.8, 0.8) as f32,
            gain: (gain / (1.0 + way.len() / 110.0)) as f32,
        });
    }

    /// Взрыв: огонь, звук и дрожь экрана.
    fn explode(&mut self, at: Vec2, drift: Vec2, size: f64) {
        self.effects.explosion(at, drift, size);
        self.cue(Sound::Explosion(size as f32), at, 0.35 + size * 0.07);
        self.shake_from(at, size * 0.2);
    }

    pub fn press(&mut self, key: Key) {
        if key == Key::Abort {
            self.quit = true;
            return;
        }
        if self.boot > 0.0 {
            // Любая клавиша пропускает заставку.
            self.boot = 0.0;
            if key != Key::Quit {
                return;
            }
        }
        let anywhere = matches!(key, Key::Mute | Key::Mono | Key::Pixels | Key::Fps);
        if !anywhere && self.press_scene(key) {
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
                self.index = (self.index + step) % n;
                self.restart();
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
            Key::Mute => self.muted = !self.muted,
            Key::Mono => self.mono = !self.mono,
            Key::Pixels => {
                self.pixels = match self.pixels {
                    Pixels::Octant => Pixels::Quadrant,
                    Pixels::Quadrant => Pixels::Half,
                    Pixels::Half | Pixels::Auto => Pixels::Octant,
                }
            }
            Key::Training => {
                self.training = !self.training;
                self.restart();
            }
            // Случайно кампанию не бросить: только с разбитого корабля или с учений.
            Key::NewGame if self.campaign && (!self.ship.alive() || self.training) => {
                self.begin_campaign()
            }
            Key::Fps => self.fps = self.fps.xor(Some(0.0)),
            Key::Fire | Key::Confirm | Key::NewGame | Key::Abort => {}
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Boost => {}
        }
    }

    /// Один шаг физики.
    pub fn step(&mut self, cmd: Command) {
        if self.paused {
            return;
        }
        if self.boot > 0.0 {
            self.boot -= DT;
            return;
        }
        self.time += DT;
        self.stage_age += DT;
        if let Stage::Talk(talk) = &mut self.stage {
            let before = talk.typed();
            talk.age += DT;
            // Слог на каждые три буквы.
            if !talk.finished() && talk.typed() / 3 > before / 3 {
                let lilt = 1.0 + (talk.typed() * 7 % 5) as f32 * 0.04;
                let voice = Sound::Voice(talk.line().who.pitch() * lilt);
                self.cue(voice, self.ship.pos, 1.0);
            }
        }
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
        let event = self.ship.step(cmd, &self.cfg, &self.terrain);
        if let Some(Event::Hit(_, speed)) = event {
            self.hit = Some((speed, 2.0));
        }
        self.show(event, self.ship.pos);
        self.battle();
        self.hit = self.hit.map(|(s, t)| (s, t - DT)).filter(|h| h.1 > 0.0);
        self.effects.step(&self.terrain, self.cfg.world.gravity);
        self.shake *= 1.0 - DT * 6.0;
        self.check_arena();
        self.camera += (self.camera_goal() - self.camera) * (DT * 4.0);
    }

    /// Искры и взрывы от удара о грунт.
    fn show(&mut self, event: Option<Event>, ship: Vec2) {
        match event {
            Some(Event::Hit(at, speed)) => {
                self.effects.burst(at, 30, speed);
                self.cue(Sound::Crunch((speed / 15.0) as f32), at, 0.8);
            }
            Some(Event::Crash(at)) => {
                self.effects.burst(at, 80, 18.0);
                self.explode(ship, Vec2::ZERO, 12.0);
                self.cue(Sound::Crunch(1.0), at, 1.0);
            }
            None => {}
        }
    }

    fn shake_from(&mut self, at: Vec2, power: f64) {
        let near = 1.0 - (at - self.ship.pos).len() / 200.0;
        self.shake = self.shake.max(power * near).min(3.0);
    }

    /// Мировая точка под прицелом.
    pub fn aim_point(&self) -> Vec2 {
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
    fn launch_missile(&mut self) {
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
            self.report("ЦЕЛЬ НЕ ЗАХВАЧЕНА");
        } else if let Some(m) = self.ship.launch(true, target) {
            self.cue(Sound::Launch, m.pos, 0.9);
            self.missiles.push(m);
            self.report("РАКЕТА ОСВЯЩЕНА И ПУЩЕНА");
        } else if self.ship.missiles == 0 {
            self.report("РАКЕТНЫЕ ШАХТЫ ПУСТЫ");
        }
    }

    fn fly_missiles(&mut self, gravity: f64) {
        let mut missiles = std::mem::take(&mut self.missiles);
        let own = self.ship.design.cfg.missile_power;
        missiles.retain_mut(|m| {
            let power = if m.friendly { own } else { 1.0 };
            let target = if m.friendly {
                let mut alive = self.enemies.iter().filter(|e| e.ship.alive());
                let marked = alive.clone().find(|e| Some(e.id) == m.target);
                // Цель погибла: берёт следующую.
                marked.or_else(|| alive.next()).map(|e| &e.ship)
            } else {
                Some(&self.ship).filter(|s| s.alive())
            };
            let from = m.advance(target.map(|s| (s.pos, s.vel)), gravity);
            let to = m.pos;
            if m.burning() && self.rng.unit() < 0.3 {
                self.effects.trail(to - m.dir * 2.0, m.dir * -12.0);
            }
            let mut ships: Vec<&mut Ship> = if m.friendly {
                self.enemies.iter_mut().map(|e| &mut e.ship).collect()
            } else {
                vec![&mut self.ship]
            };
            let hit = (ships.iter_mut())
                .filter(|s| !s.crashed)
                .find_map(|s| s.trace(from, to).map(|(_, at)| (s, at)));
            if let Some((ship, at)) = hit {
                let power = self.cfg.battle.missile_damage * power;
                let blasts = ship.blast(at, BLAST, power);
                let drift = ship.vel;
                self.explode(at, drift, 7.0);
                for blast in blasts {
                    self.explode(blast, drift, 5.0);
                }
                return false;
            }
            if to.y <= self.terrain.height(to.x) || m.expired() {
                self.explode(to, Vec2::ZERO, 5.0);
                return false;
            }
            true
        });
        self.missiles = missiles;

        // Писк, пока в игрока летит ракета.
        self.alarm -= DT;
        if self.alarm <= 0.0 && self.ship.alive() && self.missiles.iter().any(|m| !m.friendly) {
            self.alarm = 0.5;
            self.cue(Sound::Alarm, self.ship.pos, 0.8);
        }
    }

    /// Столкновения всех пар кораблей.
    fn ram(&mut self) {
        let mut rams = Vec::new();
        for i in 0..self.enemies.len() {
            let (head, tail) = self.enemies.split_at_mut(i);
            let Enemy {
                ship: own, impact, ..
            } = &mut tail[0];
            if let Some(ram) = collide(&mut self.ship, own) {
                if own.design.cfg.warhead > 0.0 && own.alive() {
                    own.dead = true;
                    *impact = Some(ram.at);
                }
                if ram.speed > 4.0 {
                    self.hit = Some((ram.speed, 2.0));
                }
                rams.push(ram);
            }
            rams.extend(head.iter_mut().filter_map(|e| collide(&mut e.ship, own)));
        }
        for ram in rams.into_iter().filter(|r| r.speed > 1.5) {
            self.effects
                .burst(ram.at, 6 + ram.speed as usize, ram.speed);
            self.cue(
                Sound::Crunch((ram.speed / 30.0).min(1.0) as f32),
                ram.at,
                0.9,
            );
            self.shake_from(ram.at, ram.speed * 0.06);
            for blast in ram.blasts {
                self.explode(blast, Vec2::ZERO, 5.0);
            }
        }
    }

    /// Боеголовка ранит всех вокруг, и своих тоже.
    fn detonate(&mut self, at: Vec2, drift: Vec2, power: f64) {
        self.explode(at, drift, 12.0);
        let mut blasts = Vec::new();
        for ship in std::iter::once(&mut self.ship)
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
    fn add_enemy(&mut self, kind: usize, at: Vec2) {
        let cfg = &self.cfg.enemies[kind - 1];
        // Каждый круг враги крепче и бьют больнее: улучшения игрока тоже растут.
        let round = self.wave.saturating_sub(1) / self.cfg.battle.waves.len().max(1);
        let mut tougher = cfg.clone();
        tougher.armor *= 1.0 + 0.25 * round as f64;
        tougher.gun.damage *= 1.0 + 0.2 * round as f64;
        let ship = Ship::new(Design::new(&tougher, &self.cfg), at, &self.cfg);
        let hint = format!("{}: {}", cfg.name.to_uppercase(), cfg.about);
        let known = cfg.about.is_empty() || self.seen.contains(&kind);
        self.enemies.push(Enemy::new(ship, self.next_id));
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
                self.report("ДВИГАТЕЛЬ УМОЛК. МОЛИТЕСЬ");
            }
            if lost.1 > self.reported.1 {
                self.report("ОРУДИЕ ПОТЕРЯНО");
            }
        }
        self.reported = lost;
    }

    /// Орудия, враги, снаряды и волны.
    fn battle(&mut self) {
        let gravity = self.cfg.world.gravity;
        let aim = self.aim_point();
        let mut fired = (self.ship).operate_guns(aim, self.trigger, gravity, true, &mut self.rng);
        self.effects.smoulder(&self.ship);
        self.effects.dust(&self.ship, &self.terrain);

        let places: Vec<Vec2> = self.enemies.iter().map(|e| e.ship.pos).collect();
        let mut enemies = std::mem::take(&mut self.enemies);
        let (mut drones, mut warheads) = (Vec::new(), Vec::new());
        for (i, enemy) in enemies.iter_mut().enumerate() {
            let friends: Vec<Vec2> = (places.iter().enumerate())
                .filter(|(j, _)| *j != i)
                .map(|(_, p)| *p)
                .collect();
            let locked = enemy.lock.is_some();
            let orders = enemy.decide(&self.ship, &friends, &self.cfg, &self.terrain);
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
            if ship.dead && !ship.crashed && self.rng.unit() < DT * 5.0 {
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
                self.explode(ship.pos, ship.vel, 9.0);
                self.report("ЕРЕТИК ПОВЕРЖЕН. СЛАВА ОМНИССИИ");
                let power = ship.design.cfg.warhead;
                if power > 0.0 {
                    warheads.push((enemy.impact.unwrap_or(ship.pos), ship.vel, power));
                    // От корабля с боеголовкой ничего не остаётся.
                    enemy.ship.crashed = true;
                    enemy.wreck_time = f64::INFINITY;
                }
            }
            self.show(event, enemy.ship.pos);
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
            self.effects.flash(s.pos, s.vel * 0.05);
            self.cue(Sound::Shot(s.damage as f32), s.pos, 0.3 + s.damage * 0.006);
        }
        self.shells.extend(fired);
        self.fly_shells(gravity);
        self.fly_missiles(gravity);
        self.ram();
        self.report_losses();
        self.run_waves();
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
                vec![&mut self.ship]
            };
            let hit = (ships.iter_mut())
                .filter(|s| !s.crashed)
                .find_map(|s| s.trace(from, to).map(|(m, at)| (s, m, at)));
            if let Some((ship, module, at)) = hit {
                let dir = shell.vel * (1.0 / shell.vel.len());
                let blasts = ship.strike(module, shell.damage, dir * shell.damage);
                let drift = ship.vel;
                self.effects
                    .sparks(at, -dir, 4 + (shell.damage / 8.0) as usize);
                self.cue(Sound::Hit, at, 0.25 + shell.damage * 0.006);
                if shell.damage > 30.0 {
                    self.effects.explosion(at, drift, 2.0);
                }
                let power = if shell.friendly {
                    0.0
                } else {
                    0.012 * shell.damage
                };
                self.shake_from(at, power);
                for blast in blasts {
                    self.explode(blast, drift, 5.0);
                }
                return false;
            }
            if to.y <= self.terrain.height(to.x) {
                self.effects.sparks(to, self.terrain.normal(to.x), 5);
                return false;
            }
            !shell.expired()
        });
        self.shells = shells;
    }

    fn schedule_wave(&mut self) {
        let fight = !self.training && !self.cfg.battle.waves.is_empty();
        self.next_wave = fight.then_some(self.cfg.battle.pause);
        self.checkpoint = (self.wave, self.kills, self.trophies);
    }

    fn run_waves(&mut self) {
        self.wave_banner = (self.wave_banner - DT).max(0.0);
        if !self.ship.alive() {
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
            self.ship.repair();
            // Недолетевшие вражеские снаряды победу не портят.
            self.shells.retain(|s| s.friendly);
            self.missiles.retain(|m| m.friendly);
            self.reported = (0, 0);
            self.cue(Sound::Victory, self.ship.pos, 1.0);
            self.report("РЕМОНТ ЗАВЕРШЁН, ДУХ МАШИНЫ ДОВОЛЕН");
            self.trophies += WAVE_BOUNTY;
            if self.campaign {
                self.interlude = Some(INTERLUDE);
            } else {
                self.schedule_wave();
            }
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
        self.cue(Sound::Chime, self.ship.pos, 1.0);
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
            self.left = Some(LEFT_BATTLE_SECONDS);
        }
    }

    /// Упреждение по скорости и сдвиг в сторону прицела.
    fn camera_goal(&self) -> Vec2 {
        let cell = v2(self.zoom, self.zoom * 2.0);
        let size = v2(self.view.0 as f64 * cell.x, self.view.1 as f64 * cell.y);
        let aim = v2(
            self.aim.0 as f64 * cell.x - size.x / 2.0,
            size.y / 2.0 - self.aim.1 as f64 * cell.y,
        );
        let limit = |v: f64, max: f64| v.clamp(-max, max);
        let lead = v2(
            limit(self.ship.vel.x * 0.8, size.x * 0.25),
            limit(self.ship.vel.y * 0.8, size.y * 0.2),
        );
        // В бою камера сдвигается к ближайшему врагу.
        let foe = self
            .nearest_enemy(self.ship.pos)
            .map(|e| e.pos - self.ship.pos)
            .filter(|d| d.len() < 260.0)
            .unwrap_or(Vec2::ZERO);
        let shift = lead + aim * 0.3 + foe * 0.35;
        let mut goal =
            self.ship.pos + v2(limit(shift.x, size.x * 0.33), limit(shift.y, size.y * 0.3));
        // Не тратим экран на подземелье.
        goal.y = goal.y.max(size.y / 2.0 - 6.0);
        goal
    }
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
            age: 0.0,
        });
        g.shells.push(Shell {
            pos: at - v2(3.0, 0.0),
            vel: v2(200.0, 0.0),
            damage: 10.0,
            friendly: true,
            age: 0.0,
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
    fn low_flight_raises_dust() {
        let mut g = game();
        g.ship.pos.y = g.terrain.height(600.0) + 20.0;
        run(&mut g, Command::default(), 1.0);
        assert!(g.effects.particles.len() > 5);
    }
}
