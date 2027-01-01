//! Вражеский корабль: летает теми же двигателями и по тем же правилам, что игрок.

use crate::combat::lead;
use crate::config::{Config, Tactic};
use crate::effects::Rng;
use crate::physics::{Command, Ship, DT};
use crate::ship::{Cut, Design};
use crate::terrain::Terrain;
use crate::vec2::{v2, Vec2};
use serde::{Deserialize, Serialize};

/// Дальше этого враг не стреляет, м.
const FIRE_RANGE: f64 = 150.0;
/// Столько снайпер держит луч на цели, с. В последний миг луч замирает: можно увернуться.
const SNIPER_LOCK: f64 = 1.5;
const SNIPER_FREEZE: f64 = 0.35;
const SNIPER_PAUSE: f64 = 2.2;

/// По этим числам корабль врага можно построить заново на другом компьютере.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// Номер в `[[enemies]]` с единицы.
    pub kind: usize,
    /// Какой по счёту круг волн.
    pub round: usize,
    /// Вышел против двоих.
    pub paired: bool,
}

impl Origin {
    /// Каждый круг враги крепче и бьют больнее: улучшения игрока тоже растут.
    pub fn design(self, cfg: &Config) -> Design {
        let mut tougher = cfg.enemies[self.kind - 1].clone();
        tougher.armor *= 1.0 + 0.25 * self.round as f64;
        tougher.gun.damage *= 1.0 + 0.2 * self.round as f64;
        if self.paired {
            tougher.armor *= cfg.battle.coop_armor;
        }
        Design::new(&tougher, cfg)
    }
}

/// Корабль врага или его кусок по описанию. `None`: описание не подходит.
pub fn rebuild(origin: Origin, cut: Option<&Cut>, cfg: &Config) -> Option<Ship> {
    let mut design = origin.design(cfg);
    if let Some(cut) = cut {
        design = Design::part(&design.shared(), cut.clone())?;
    }
    Some(Ship::new(design, Vec2::ZERO, cfg))
}

pub struct Enemy {
    /// По номеру врага находят ракеты.
    pub id: u64,
    pub ship: Ship,
    pub rng: Rng,
    pub origin: Origin,
    /// Какого корабля это кусок. Куски одного корабля друг друга не бьют.
    pub kin: u64,
    /// За кем охотится: 0 создатель игры, 1 его напарник.
    pub prey: Option<u64>,
    /// Уже посчитан сбитым.
    pub counted: bool,
    /// Сколько секунд лежит разбитым.
    pub wreck_time: f64,
    jink: Vec2,
    jink_left: f64,
    error: Vec2,
    error_left: f64,
    /// Больше нуля: очередь, меньше: пауза.
    pub(crate) burst: f64,
    next_missile: f64,
    /// Куда смотрит луч снайпера, пока он целится.
    pub lock: Option<Vec2>,
    /// Бомбардировщик идёт вправо (1) или влево (-1).
    pass: f64,
    /// Дронов в ангаре и секунд до следующего вылета.
    hangar: (u32, f64),
    /// Место удара, от которого сработала боеголовка.
    pub impact: Option<Vec2>,
}

/// Решение врага на один шаг.
pub struct Orders {
    pub command: Command,
    pub aim: Vec2,
    pub fire: bool,
    pub missile: bool,
    /// Номер врага, который вылетает из ангара.
    pub release: Option<usize>,
}

impl Enemy {
    pub fn new(ship: Ship, seed: u64) -> Enemy {
        let hangar = ship.design.cfg.hangar.as_ref();
        let hangar = hangar.map_or((0, 0.0), |h| (h.count, 3.0));
        Enemy {
            id: seed,
            ship,
            rng: Rng::new(seed),
            origin: Origin::default(),
            kin: seed,
            prey: None,
            counted: false,
            wreck_time: 0.0,
            jink: Vec2::ZERO,
            jink_left: 0.0,
            error: Vec2::ZERO,
            error_left: 0.0,
            burst: -1.0,
            next_missile: 4.0,
            lock: None,
            pass: 1.0,
            hangar,
            impact: None,
        }
    }

    /// Луч уже замер, сейчас будет выстрел.
    pub fn firing_soon(&self) -> bool {
        self.burst <= SNIPER_FREEZE
    }

    pub fn decide(
        &mut self,
        target: &Ship,
        friends: &[Vec2],
        cfg: &Config,
        terrain: &Terrain,
    ) -> Orders {
        let me = self.ship.pos;
        let distance = (target.pos - me).len();
        self.jink_left -= DT;
        if self.jink_left <= 0.0 {
            // Меняет место, чтобы не висеть мишенью.
            self.jink = v2(self.rng.range(-18.0, 25.0), self.rng.range(-18.0, 28.0));
            self.jink_left = self.rng.range(1.2, 3.0);
        }
        self.error_left -= DT;
        if self.error_left <= 0.0 {
            let miss = cfg.battle.enemy_error;
            self.error = v2(self.rng.range(-miss, miss), self.rng.range(-miss, miss));
            self.error_left = self.rng.range(0.4, 0.9);
        }
        self.next_missile -= DT;
        let missile = self.next_missile <= 0.0 && target.alive() && distance < 220.0;
        if missile {
            self.next_missile = self.ship.design.cfg.missile_pause * self.rng.range(0.75, 1.25);
        }
        let tactic = self.ship.design.cfg.tactic;
        self.burst -= DT;
        let reach = FIRE_RANGE.max(self.ship.design.cfg.range + 60.0);
        let near = target.alive() && distance < reach;
        let mut aim = lead(&self.ship, target) + self.error * distance;
        let fire = match tactic {
            Tactic::Sniper => {
                if self.burst < -SNIPER_PAUSE && near && self.ship.alive() {
                    self.burst = SNIPER_LOCK;
                }
                if self.burst > SNIPER_FREEZE {
                    self.lock = Some(lead(&self.ship, target) + self.error * (distance * 0.2));
                }
                aim = self.lock.unwrap_or(aim);
                if self.burst <= -0.1 || !self.ship.alive() {
                    self.lock = None;
                }
                near && (-0.1..=0.0).contains(&self.burst)
            }
            // Сбрасывает, когда бомба упадёт примерно на цель.
            Tactic::Bomber => near && me.y > target.pos.y + 20.0 && (aim.x - me.x).abs() < 18.0,
            Tactic::Ram => false,
            Tactic::Duel => {
                if self.burst < -1.4 {
                    self.burst = self.rng.range(1.0, 2.6);
                }
                near && self.burst > 0.0
            }
        };
        let mut release = None;
        if let Some(h) = &self.ship.design.cfg.hangar {
            self.hangar.1 -= DT;
            if self.hangar.0 > 0 && self.hangar.1 <= 0.0 && target.alive() && self.ship.alive() {
                self.hangar = (self.hangar.0 - 1, h.pause);
                release = Some(h.enemy);
            }
        }

        let side = if me.x < target.pos.x { -1.0 } else { 1.0 };
        let close = 45.0 + self.ship.design.radius + target.design.radius * 0.5;
        let range = match self.ship.design.cfg.range {
            r if r > 0.0 => r,
            _ => close,
        };
        let mut goal = target.pos + v2(side * (range + self.jink.x), self.jink.y);
        match tactic {
            Tactic::Ram => goal = target.pos + target.vel * (distance / 90.0).min(1.5),
            Tactic::Bomber => {
                // Проходит над целью туда и обратно.
                if (me.x - target.pos.x) * self.pass > 55.0 {
                    self.pass = -self.pass;
                }
                goal = target.pos + v2(self.pass * 75.0, 55.0 + self.jink.y * 0.4);
            }
            _ => {}
        }
        for &f in friends {
            let away = me - f;
            if tactic != Tactic::Ram && away.len() > 0.01 && away.len() < 55.0 {
                goal += away * (35.0 / away.len());
            }
        }
        let w = &cfg.world;
        goal.x = goal.x.clamp(50.0, (w.arena_width - 50.0).max(50.0));
        // Смотрит на рельеф и под собой, и по ходу.
        let ground = [0.0, 1.0, 2.0]
            .map(|t| terrain.height(me.x + self.ship.vel.x * t))
            .into_iter()
            .fold(terrain.height(goal.x), f64::max);
        let gap = if tactic == Tactic::Ram { 2.0 } else { 18.0 };
        let floor = ground + self.ship.design.radius + gap;
        goal.y = goal.y.min(w.arena_height - 40.0).max(floor);

        let way = goal - me;
        let share = if tactic == Tactic::Ram {
            // Камикадзе не тормозит у цели.
            1.0
        } else {
            // Не быстрее, чем успеет затормозить у места.
            let cfg = &self.ship.design.cfg;
            let safe = (0.8 * cfg.side_accel * way.len()).sqrt() / cfg.max_speed;
            safe.min(way.len() / 30.0).min(1.0)
        };
        let thrust = way * (share / way.len().max(1e-6));
        let rush = tactic == Tactic::Ram && distance < 90.0;
        Orders {
            command: Command {
                thrust,
                boost: (distance > 200.0 || rush) && self.ship.heat < 0.7,
            },
            aim,
            missile,
            fire,
            release,
        }
    }
}
