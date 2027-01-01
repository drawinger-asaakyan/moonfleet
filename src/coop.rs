//! Правила для двоих: место напарника, общие решения, гибель одного из двоих.
//! О сети здесь ничего нет, она в `net`.

use crate::forge::{Levels, ALL};
use crate::game::{Game, Stage, DEAF_SECONDS};
use crate::input::Key;
use crate::livery::Livery;
use crate::physics::{Command, Ship};
use crate::save::{CoopSave, SeatSave};
use crate::story::LOOKS;
use crate::vec2::Vec2;
use crate::yard::{self, Art};
use serde::{Deserialize, Serialize};

/// Место второго игрока: всё, что у каждого своё.
pub struct Mate {
    pub ship: Ship,
    pub(crate) index: usize,
    pub levels: Levels,
    pub fit: Art,
    pub invested: u32,
    pub(crate) refit_due: bool,
    /// Чертёж, который он прислал: номер корабля и рисунок.
    pub(crate) wish: Option<(u8, Art)>,
    pub livery: Livery,
    pub trophies: u32,
    /// Трофеи к началу волны.
    pub(crate) banked: u32,
    pub(crate) reported: (usize, usize),
    pub(crate) leaving: Option<f64>,
    pub(crate) hit: Option<(f64, f64)>,
    pub(crate) aim_at: Option<Vec2>,
    pub(crate) trigger: bool,
    pub(crate) cmd: Command,
    /// Из этого числа получается разброс его снарядов, одинаковый на обоих компьютерах.
    pub(crate) shot_seed: u64,
    pub vote: Vote,
    /// В игре. Ушедший напарник сохраняет улучшения, но в бою его нет.
    pub present: bool,
}

/// Согласие идти дальше в разговоре или из кузни.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Serialize, Deserialize)]
pub enum Vote {
    #[default]
    None,
    Next,
    /// Пропустить весь разговор.
    Skip,
}

/// Просьба игрока, которую выполняет создатель игры.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    Computer,
    Engine(u8),
    Missile,
    Pause,
    Restart,
    NextShip,
    PrevShip,
    /// Прочитана реплика с этим номером.
    Next(u8),
    Skip,
    Buy(u8),
    /// Готов к бою или передумал.
    Ready(bool),
    Warp,
}

/// Почему игра стоит.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hold {
    pub lines: Vec<String>,
    /// Enter: продолжить одному.
    pub can_go: bool,
}

impl Game {
    /// Готовит место напарника. До подключения оно пустует.
    pub fn open_seat(&mut self) {
        let mut ship = self.ship.clone();
        ship.computer = true;
        self.mate = Some(Box::new(Mate {
            ship,
            index: 0,
            levels: Levels::default(),
            fit: Art::new(),
            invested: 0,
            refit_due: false,
            wish: None,
            livery: Livery::default(),
            trophies: 0,
            banked: 0,
            reported: (0, 0),
            leaving: None,
            hit: None,
            aim_at: Some(self.ship.pos),
            trigger: false,
            cmd: Command::default(),
            shot_seed: 0,
            vote: Vote::None,
            present: false,
        }));
    }

    /// Выполняет `act` от лица напарника: те же правила, другой корабль и кошелёк.
    pub(crate) fn as_mate<T>(&mut self, act: impl FnOnce(&mut Game) -> T) -> Option<T> {
        if !self.mate_here() {
            return None;
        }
        self.swap_seats();
        let result = act(self);
        self.swap_seats();
        Some(result)
    }

    fn swap_seats(&mut self) {
        use std::mem::swap;
        let Some(m) = &mut self.mate else { return };
        swap(&mut self.ship, &mut m.ship);
        swap(&mut self.index, &mut m.index);
        swap(&mut self.levels, &mut m.levels);
        swap(&mut self.fit, &mut m.fit);
        swap(&mut self.invested, &mut m.invested);
        swap(&mut self.refit_due, &mut m.refit_due);
        swap(&mut self.trophies, &mut m.trophies);
        swap(&mut self.checkpoint.2, &mut m.banked);
        swap(&mut self.reported, &mut m.reported);
        swap(&mut self.leaving, &mut m.leaving);
        swap(&mut self.hit, &mut m.hit);
        swap(&mut self.aim_at, &mut m.aim_at);
        swap(&mut self.trigger, &mut m.trigger);
        swap(&mut self.vote, &mut m.vote);
        self.swapped = !self.swapped;
    }

    pub fn mate_here(&self) -> bool {
        self.mate.as_ref().is_some_and(|m| m.present)
    }

    /// Корабль напарника, пока тот в игре.
    pub fn mate_ship(&self) -> Option<&Ship> {
        self.mate.as_ref().filter(|m| m.present).map(|m| &m.ship)
    }

    pub fn anyone_alive(&self) -> bool {
        self.ship.alive() || self.mate_ship().is_some_and(|s| s.alive())
    }

    /// Напарник входит в игру или выходит из неё.
    pub(crate) fn seat_mate(&mut self, present: bool) {
        let Some(m) = &mut self.mate else { return };
        if m.present == present {
            return;
        }
        m.present = present;
        m.vote = Vote::None;
        if present {
            self.as_mate(|g| g.respawn());
            self.report("НАПАРНИК В СТРОЮ");
        } else {
            self.report("НАПАРНИК ВНЕ СВЯЗИ");
        }
    }

    /// За кем следит камера и чьими ушами слышно: погибший смотрит бой напарника.
    pub(crate) fn focus(&self) -> &Ship {
        let (mine, other) = match self.mate_ship() {
            None => return &self.ship,
            Some(other) if self.swapped => (other, &self.ship),
            Some(other) => (&self.ship, other),
        };
        // Своё падение досматривают до конца.
        if mine.crashed && other.alive() {
            other
        } else {
            mine
        }
    }

    pub(crate) fn ear(&self) -> Vec2 {
        self.focus().pos
    }

    /// Корабль игрока по номеру: 0 создатель, 1 напарник. У второго игрока наоборот.
    pub(crate) fn player(&self, number: Option<u64>) -> Option<&Ship> {
        if (number == Some(1)) == self.guest {
            Some(&self.ship)
        } else {
            self.mate_ship()
        }
    }

    /// На кого охотиться: на ближайшего живого, но без метаний между почти равными.
    pub(crate) fn prey(&self, now: Option<u64>, from: Vec2) -> Option<u64> {
        let Some(mate) = self.mate_ship() else {
            return Some(0);
        };
        let far = |s: &Ship, bias: f64| match s.alive() {
            true => (s.pos - from).len() * bias,
            false => f64::MAX,
        };
        let bias = |n| if now == Some(n) { 0.7 } else { 1.0 };
        let second = far(mate, bias(1)) < far(&self.ship, bias(0));
        Some(second as u64)
    }

    pub(crate) fn clear_votes(&mut self) {
        self.vote = Vote::None;
        if let Some(m) = &mut self.mate {
            m.vote = Vote::None;
        }
    }

    /// Идёт дальше, когда согласны оба. Ушедший напарник не мешает.
    pub(crate) fn settle_votes(&mut self) {
        let Some(m) = &self.mate else { return };
        let other = if m.present { m.vote } else { Vote::Skip };
        let both = if self.vote < other { self.vote } else { other };
        if both == Vote::None {
            return;
        }
        match &mut self.stage {
            Stage::Fight => self.clear_votes(),
            Stage::Forge(_) => {
                self.enter(Stage::Fight);
                self.schedule_wave();
            }
            Stage::Talk(talk) => {
                talk.age = 1e3;
                if both == Vote::Skip || !talk.advance() {
                    self.end_talk();
                    return;
                }
                // Кто решил пропустить, тот больше ничего не нажимает.
                let keep = |v: Vote| if v == Vote::Skip { v } else { Vote::None };
                self.vote = keep(self.vote);
                if let Some(m) = &mut self.mate {
                    m.vote = keep(m.vote);
                }
            }
        }
    }

    /// Выполняет просьбу того, чьё место сейчас обслуживается.
    pub(crate) fn act(&mut self, act: Act) {
        let fight = matches!(self.stage, Stage::Fight);
        match act {
            Act::Pause => self.paused = !self.paused,
            Act::Computer if fight => self.ship.computer = !self.ship.computer,
            Act::Engine(i) if fight => self.ship.toggle_engine(i as usize),
            Act::Missile if fight => self.launch_missile(),
            Act::Warp if fight => self.warp(),
            Act::Restart if fight => {
                if self.anyone_alive() {
                    self.tell("РАНО: БОЙ ЕЩЁ ИДЁТ");
                } else {
                    self.restart();
                }
            }
            Act::NextShip | Act::PrevShip => {
                let resting = fight && self.next_wave.is_some() && self.ship.alive();
                if !resting && !matches!(self.stage, Stage::Forge(_)) {
                    self.tell("КОРАБЛЬ МЕНЯЮТ ДО ПРИХОДА ВОЛНЫ");
                    return;
                }
                let n = self.cfg.ships.len();
                let step = if act == Act::NextShip { 1 } else { n - 1 };
                self.strip();
                self.index = (self.index + step) % n;
                self.refit();
                self.refit_due = true;
                self.visit_yard();
                let about = self.base().about.clone();
                if !about.is_empty() {
                    self.tell(about);
                }
            }
            Act::Next(at) => {
                let Stage::Talk(talk) = &mut self.stage else {
                    return;
                };
                if talk.at != at as usize {
                    return;
                }
                if talk.finished() {
                    self.vote = Vote::Next;
                } else {
                    talk.age = 1e3;
                }
            }
            Act::Skip if matches!(self.stage, Stage::Talk(_)) => self.vote = Vote::Skip,
            Act::Buy(row) if (row as usize) < ALL.len() => {
                if matches!(self.stage, Stage::Forge(_)) {
                    self.buy(row as usize);
                }
            }
            Act::Ready(yes) if matches!(self.stage, Stage::Forge(_)) => {
                self.vote = if yes { Vote::Next } else { Vote::None };
            }
            _ => {}
        }
    }

    /// Клавиша игрока в кооперативе. true: пусть разберёт обычный обработчик.
    pub(crate) fn press_coop(&mut self, key: Key) -> bool {
        let deaf = self.stage_age < DEAF_SECONDS;
        let go = matches!(key, Key::Confirm | Key::Boost | Key::Fire);
        let act = match &mut self.stage {
            _ if key == Key::Pause => Act::Pause,
            Stage::Fight => match key {
                Key::Computer => Act::Computer,
                Key::Engine(i) => Act::Engine(i as u8),
                Key::Missile | Key::Warp if self.paused => return false,
                Key::Warp => Act::Warp,
                Key::Missile => Act::Missile,
                Key::Restart => Act::Restart,
                Key::NextShip => Act::NextShip,
                Key::PrevShip => Act::PrevShip,
                Key::Training => {
                    self.log
                        .push((self.time, "УЧЕНИЯ ТОЛЬКО В ОДИНОЧНОЙ ИГРЕ".into()));
                    return false;
                }
                Key::NewGame => {
                    if !self.guest && !self.anyone_alive() {
                        self.begin_campaign();
                    }
                    return false;
                }
                _ => return true,
            },
            _ if deaf => return false,
            Stage::Talk(talk) => match key {
                Key::NextShip | Key::PrevShip => {
                    let step = if key == Key::NextShip { 1 } else { LOOKS - 1 };
                    let look = &mut self.looks[talk.line().who as usize];
                    *look = (*look + step) % LOOKS;
                    return false;
                }
                Key::Quit => Act::Skip,
                _ if go => Act::Next(talk.at as u8),
                _ => return false,
            },
            Stage::Forge(row) => {
                let rows = ALL.len() + 1;
                match key {
                    Key::Up => *row = (*row + rows - 1) % rows,
                    Key::Down => *row = (*row + 1) % rows,
                    _ => {}
                }
                match key {
                    Key::NextShip => Act::NextShip,
                    Key::PrevShip => Act::PrevShip,
                    Key::Quit => Act::Ready(true),
                    _ if go && *row < ALL.len() => Act::Buy(*row as u8),
                    _ if go => Act::Ready(self.vote == Vote::None),
                    _ => return false,
                }
            }
        };
        if self.guest {
            self.acts.push(act);
        } else {
            self.act(act);
        }
        false
    }

    /// Пока игра стоит, работают только выход и «продолжить одному».
    pub(crate) fn press_hold(&mut self, key: Key) {
        let can_go = self.hold.as_ref().is_some_and(|h| h.can_go);
        match key {
            Key::Quit => self.quit = true,
            Key::Confirm if can_go => self.go_alone = true,
            Key::Mute => self.muted = !self.muted,
            _ => {}
        }
    }

    /// Совместная кампания с точки зрения этого игрока.
    pub fn coop_save(&self) -> Option<CoopSave> {
        let m = self.mate.as_ref()?;
        let ((wave, kills, trophies), talked) = self.progress();
        // Посреди боя верен счёт на начало волны.
        let fighting = self.next_wave.is_none() && self.interlude.is_none();
        let seat = |index: usize, levels, trophies, fit: &Art, invested| SeatSave {
            ship: self.cfg.ships[index].name.clone(),
            levels,
            trophies,
            fit: fit.clone(),
            invested,
        };
        let theirs = if fighting { m.banked } else { m.trophies };
        Some(CoopSave::new(
            self.coop_id,
            (wave, kills),
            talked,
            self.looks,
            seat(self.index, self.levels, trophies, &self.fit, self.invested),
            seat(m.index, m.levels, theirs, &m.fit, m.invested),
        ))
    }

    /// Продолжает совместную кампанию.
    pub fn coop_resume(&mut self, save: &CoopSave) {
        self.coop_id = save.id;
        let find = |g: &Game, name: &str| g.cfg.ships.iter().position(|s| s.name == name);
        let index = find(self, &save.mate.ship).unwrap_or(0);
        if let Some(m) = &mut self.mate {
            (m.index, m.levels) = (index, save.mate.levels);
            (m.trophies, m.banked) = (save.mate.trophies, save.mate.trophies);
            (m.fit, m.invested) = (save.mate.fit.clone(), save.mate.invested);
            let base = &self.cfg.ships[index];
            if base.name != save.mate.ship || !yard::faults(base, &m.fit, &self.cfg).is_empty() {
                m.trophies += m.invested;
                (m.banked, m.invested) = (m.trophies, 0);
                m.fit.clear();
            }
        }
        self.resume(&save.solo());
    }
}
