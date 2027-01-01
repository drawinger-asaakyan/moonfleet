//! Орудия и снаряды.

use crate::effects::Rng;
use crate::physics::{Ship, DT};
use crate::ship::GunSpec;
use crate::terrain::Terrain;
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
    /// Дальность луча; ноль: обычный снаряд. Луч не летит, а бьёт сразу.
    pub beam: f64,
}

/// Где кончается луч: о грунт, о стену или на пределе дальности.
pub fn beam_end(from: Vec2, dir: Vec2, range: f64, terrain: &Terrain) -> Vec2 {
    let steps = range.clamp(1.0, 3000.0) as usize;
    let at = |k: usize| from + dir * k as f64;
    let end = (1..=steps).find(|&k| terrain.blocks(at(k)));
    at(end.unwrap_or(steps))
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
    let gun = shooter.design.guns.first();
    let speed = gun.map_or(shooter.design.cfg.gun.speed, |g| g.gun.speed);
    let mut at = target.pos;
    for _ in 0..5 {
        let time = (at - shooter.pos).len() / speed;
        at = target.pos + target.vel * time;
    }
    at
}

impl Ship {
    /// Снарядов осталось и сколько помещается, вместе по всем погребам.
    pub fn rounds(&self) -> (u32, u32) {
        let specs = &self.design.guns;
        let own = || specs.iter().zip(&self.guns).filter(|(s, _)| !s.shared);
        let shared = specs.iter().any(|s| s.shared) as u32;
        (
            own().map(|(_, g)| g.ammo).sum::<u32>() + self.ammo * shared,
            own().map(|(s, _)| s.gun.ammo).sum::<u32>() + self.design.cfg.gun.ammo * shared,
        )
    }

    /// Насколько накоплен луч: 1 перед самым выстрелом.
    pub fn charge(&self, i: usize) -> f64 {
        self.guns[i].charge / self.design.guns[i].gun.charge.max(DT)
    }

    /// Хоть одно орудие копит луч.
    pub fn charging(&self) -> bool {
        self.guns.iter().any(|g| g.charge > 0.0)
    }

    pub fn gun_works(&self, i: usize) -> bool {
        self.alive() && !(self.design.guns[i].modules.iter()).any(|&m| self.destroyed[m])
    }

    /// Направление ствола в мировых координатах.
    pub fn barrel(&self, i: usize) -> Vec2 {
        v2(self.design.guns[i].side, 0.0).rotate(self.guns[i].angle + self.angle)
    }

    /// Дульный срез в мире.
    pub fn muzzle(&self, i: usize) -> Vec2 {
        let spec = &self.design.guns[i];
        self.to_world(spec.pos) + self.barrel(i) * (spec.barrel + 1.0)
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
        let turn = TURN_RATE.to_radians() * DT;
        let mut shells = Vec::new();
        for i in 0..self.guns.len() {
            self.guns[i].cooldown = (self.guns[i].cooldown - DT).max(0.0);
            if !self.gun_works(i) {
                self.guns[i].charge = 0.0;
                continue;
            }
            let cfg = self.design.guns[i].gun;
            let (pivot, side) = (self.design.guns[i].pos, self.design.guns[i].side);
            let from = self.to_world(pivot);
            let dir = match cfg.beam > 0.0 {
                true => target - from,
                false => aim_direction(from, self.vel, target, cfg.speed, gravity),
            };
            let local = dir.rotate(-self.angle);
            let out = v2(side, 0.0);
            let want = out.cross(local).atan2(out.dot(local));
            let reachable = want.abs() <= ARC.to_radians();
            // Чужой борт: ствол возвращается в походное положение.
            let goal = if reachable { want } else { 0.0 };
            let gun = &mut self.guns[i];
            gun.angle += (goal - gun.angle).clamp(-turn, turn);
            let ready = reachable && (goal - gun.angle).abs() < 0.05 && gun.cooldown <= 0.0;
            let rounds = match self.design.guns[i].shared {
                true => &mut self.ammo,
                false => &mut gun.ammo,
            };
            if !trigger || !ready || *rounds == 0 {
                gun.charge = (gun.charge - DT * 3.0).max(0.0);
                continue;
            }
            if cfg.charge > 0.0 {
                gun.charge = (gun.charge + DT).min(cfg.charge);
                // Луч бьёт точно в прицел, поэтому ждёт, пока ствол довернётся.
                if gun.charge < cfg.charge || (goal - gun.angle).abs() > 0.003 {
                    continue;
                }
                gun.charge = 0.0;
            }
            *rounds -= 1;
            gun.cooldown = cfg.reload;
            // Остальные такие же стволы стреляют по очереди, а не залпом.
            let glyph = |g: &GunSpec| self.design.modules[g.modules[0]].glyph;
            let own = glyph(&self.design.guns[i]);
            let same: Vec<bool> = self.design.guns.iter().map(|g| glyph(g) == own).collect();
            let twins = same.iter().filter(|s| **s).count();
            let gap = cfg.reload / (twins + 1) as f64;
            for (j, other) in self.guns.iter_mut().enumerate() {
                if j != i && same[j] {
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
                    beam: cfg.beam,
                });
                self.vel += shot * (-cfg.damage / self.mass());
            }
        }
        shells
    }
}
