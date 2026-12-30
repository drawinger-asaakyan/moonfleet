//! Орудия и снаряды.

use crate::effects::Rng;
use crate::physics::{Ship, DT};
use crate::vec2::{v2, Vec2};

/// Насколько ствол отклоняется от направления наружу: прямо вверх и вниз достают оба борта.
const ARC: f64 = 115.0;
const TURN_RATE: f64 = 260.0;
const SHELL_LIFE: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Shell {
    pub pos: Vec2,
    pub vel: Vec2,
    pub damage: f64,
    /// Чей: по своим не попадает.
    pub friendly: bool,
    /// 1: выстрелил второй игрок кооператива.
    pub owner: u8,
    pub age: f64,
}

impl Shell {
    /// Сдвигает снаряд, возвращает прежнее место.
    pub fn advance(&mut self, gravity: f64) -> Vec2 {
        let before = self.pos;
        self.vel.y -= gravity * DT;
        self.pos += self.vel * DT;
        self.age += DT;
        before
    }
    pub fn expired(&self) -> bool {
        self.age > SHELL_LIFE
    }
}

/// Куда повернуть ствол, чтобы снаряд с учётом падения и хода корабля прошёл через цель.
pub fn aim_direction(from: Vec2, vel: Vec2, target: Vec2, speed: f64, gravity: f64) -> Vec2 {
    let way = target - from;
    let mut time = (way.len() / speed).max(1e-3);
    let mut launch = way;
    for _ in 0..6 {
        launch = way * (1.0 / time) + v2(0.0, gravity * time / 2.0) - vel;
        time = (time * launch.len() / speed).clamp(1e-3, SHELL_LIFE);
    }
    launch * (1.0 / launch.len().max(1e-9))
}

/// Где будет цель, когда до неё долетит снаряд.
pub fn lead(shooter: &Ship, target: &Ship) -> Vec2 {
    let speed = shooter.design.cfg.gun.speed;
    let mut at = target.pos;
    for _ in 0..5 {
        let time = (at - shooter.pos).len() / speed;
        at = target.pos + target.vel * time;
    }
    at
}

impl Ship {
    pub fn gun_works(&self, i: usize) -> bool {
        self.alive() && !(self.design.guns[i].modules.iter()).any(|&m| self.destroyed[m])
    }

    /// Направление ствола в мировых координатах.
    pub fn barrel(&self, i: usize) -> Vec2 {
        v2(self.design.guns[i].side, 0.0).rotate(self.guns[i].angle + self.angle)
    }

    /// Доворачивает стволы на цель и стреляет, если нажат спуск. Возвращает новые снаряды.
    pub fn operate_guns(
        &mut self,
        target: Vec2,
        trigger: bool,
        gravity: f64,
        friendly: bool,
        rng: &mut Rng,
    ) -> Vec<Shell> {
        let cfg = self.design.cfg.gun.clone();
        let turn = TURN_RATE.to_radians() * DT;
        let mut shells = Vec::new();
        for i in 0..self.guns.len() {
            self.guns[i].cooldown = (self.guns[i].cooldown - DT).max(0.0);
            if !self.gun_works(i) {
                continue;
            }
            let (pivot, side) = (self.design.guns[i].pos, self.design.guns[i].side);
            let from = self.to_world(pivot);
            let dir = aim_direction(from, self.vel, target, cfg.speed, gravity);
            let local = dir.rotate(-self.angle);
            let out = v2(side, 0.0);
            let want = out.cross(local).atan2(out.dot(local));
            let reachable = want.abs() <= ARC.to_radians();
            // Чужой борт: ствол возвращается в походное положение.
            let goal = if reachable { want } else { 0.0 };
            let gun = &mut self.guns[i];
            gun.angle += (goal - gun.angle).clamp(-turn, turn);
            let ready = reachable && (goal - gun.angle).abs() < 0.05 && gun.cooldown <= 0.0;
            if !trigger || !ready || self.ammo == 0 {
                continue;
            }
            self.ammo -= 1;
            gun.cooldown = cfg.reload;
            // Остальные стволы стреляют по очереди, а не залпом.
            let gap = cfg.reload / (self.guns.len() + 1) as f64;
            for (j, other) in self.guns.iter_mut().enumerate() {
                if j != i {
                    other.cooldown = other.cooldown.max(gap);
                }
            }
            let spread = cfg.spread.to_radians();
            for _ in 0..cfg.pellets {
                let shot = self.barrel(i).rotate(rng.range(-spread, spread));
                shells.push(Shell {
                    pos: from + shot * (self.design.guns[i].barrel + 1.0),
                    vel: self.vel + shot * cfg.speed,
                    damage: cfg.damage,
                    friendly,
                    owner: 0,
                    age: 0.0,
                });
                self.vel += shot * (-cfg.damage / self.mass());
            }
        }
        shells
    }
}
