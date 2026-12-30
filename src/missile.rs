//! Самонаводящиеся ракеты.

use crate::physics::{Ship, DT};
use crate::vec2::{v2, Vec2};

const ACCEL: f64 = 75.0;
const MAX_SPEED: f64 = 115.0;
/// Поворот корпуса, рад/с. Быстрый корабль может увернуться.
const TURN: f64 = 2.6;
/// Сперва ракета выпрыгивает из шахты, потом включает двигатель.
const COLD_START: f64 = 0.3;
const BURN: f64 = 5.0;
const LIFE: f64 = 7.0;
/// Радиус взрыва, м.
pub const BLAST: f64 = 8.0;
const RELOAD: f64 = 0.9;

#[derive(Clone, Copy, Debug)]
pub struct Missile {
    pub pos: Vec2,
    pub vel: Vec2,
    /// Куда смотрит нос.
    pub dir: Vec2,
    pub friendly: bool,
    /// Номер врага-цели; у вражеских ракет: 0 создатель игры, 1 его напарник.
    pub target: Option<u64>,
    /// Множитель урона.
    pub power: f64,
    pub age: f64,
}

impl Missile {
    pub fn burning(&self) -> bool {
        (COLD_START..BURN).contains(&self.age)
    }
    pub fn expired(&self) -> bool {
        self.age > LIFE
    }

    /// Один шаг к цели (место и скорость). Возвращает прежнее место.
    pub fn advance(&mut self, target: Option<(Vec2, Vec2)>, gravity: f64) -> Vec2 {
        let before = self.pos;
        self.age += DT;
        self.vel.y -= gravity * DT;
        if self.burning() {
            if let Some((at, vel)) = target {
                let way = at - self.pos;
                let time = way.len() / MAX_SPEED;
                let ahead = way + vel * time;
                // Гасим боковую скорость, а не просто смотрим на цель.
                let want = ahead * (MAX_SPEED / ahead.len().max(1e-6));
                let push = want - self.vel + v2(0.0, gravity * 0.4);
                let turn = self.dir.cross(push).atan2(self.dir.dot(push));
                self.dir = self.dir.rotate(turn.clamp(-TURN * DT, TURN * DT));
            }
            self.vel = (self.vel + self.dir * (ACCEL * DT)).clamp_len(MAX_SPEED);
        }
        self.pos += self.vel * DT;
        before
    }
}

/// Проходит ли отрезок ближе `r` от точки.
pub fn passes(from: Vec2, to: Vec2, point: Vec2, r: f64) -> bool {
    let way = to - from;
    let t = ((point - from).dot(way) / way.dot(way).max(1e-9)).clamp(0.0, 1.0);
    (from + way * t - point).len() < r
}

impl Ship {
    /// Пуск вверх из шахты. None: пусто, перезарядка или корабль погиб.
    pub fn launch(&mut self, friendly: bool, target: Option<u64>) -> Option<Missile> {
        if self.missiles == 0 || self.missile_cooldown > 0.0 || !self.alive() {
            return None;
        }
        self.missiles -= 1;
        self.missile_cooldown = RELOAD;
        let dir = v2(0.0, 1.0).rotate(self.angle);
        let top = self.design.rows as f64 * 2.0 + 1.0;
        Some(Missile {
            pos: self.to_world(v2(0.0, top)),
            vel: self.vel + dir * 16.0,
            dir,
            friendly,
            target,
            power: if friendly {
                self.design.cfg.missile_power
            } else {
                1.0
            },
            age: 0.0,
        })
    }
}
