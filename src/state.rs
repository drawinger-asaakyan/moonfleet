//! Снимок корабля для пересылки: сколько нужно, чтобы нарисовать его и лететь дальше.

use crate::physics::{Engine, Gun, Ship};
use crate::vec2::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShipState {
    pos: Vec2,
    vel: Vec2,
    angle: f32,
    spin: f32,
    fuel: f32,
    heat: f32,
    flags: u8,
    /// Тяга в сотых долях и угол сопла в сотых радиана.
    engines: Vec<(u8, i8, bool)>,
    /// Угол ствола и сколько секунд копится луч.
    guns: Vec<(f32, f32)>,
    /// Прочность модулей в долях от полной.
    hp: Vec<u8>,
    /// Разбитые модули, по биту на каждый.
    destroyed: Vec<u8>,
    ammo: u32,
    /// Снаряды в погребах отдельных орудий.
    rounds: Vec<u32>,
    missiles: u32,
    shield: f32,
    shield_flash: f32,
    /// Точное состояние: им второй игрок предсказывает свой корабль.
    fine: Option<Fine>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Fine {
    /// Тяга, угол, сколько отказ ещё не замечен, заказанная сила.
    engines: Vec<(f32, f32, f32, Vec2)>,
    cooldowns: Vec<f32>,
    /// Ракета, щит, грунт, воздух, удар, варп.
    timers: [f32; 6],
}

impl ShipState {
    pub fn new(s: &Ship, precise: bool) -> ShipState {
        let bits = [s.overheated, s.boosting, s.computer, s.crashed, s.dead];
        let mut destroyed = vec![0u8; s.destroyed.len().div_ceil(8)];
        for (i, _) in s.destroyed.iter().enumerate().filter(|(_, d)| **d) {
            destroyed[i / 8] |= 1 << (i % 8);
        }
        // Едва живой модуль не должен округлиться до мёртвого.
        let share = |i: usize| match s.hp[i] / s.full(i) {
            v if v <= 0.0 => 0,
            v => (v * 255.0).round().clamp(1.0, 255.0) as u8,
        };
        ShipState {
            pos: s.pos,
            vel: s.vel,
            angle: s.angle as f32,
            spin: s.spin as f32,
            fuel: s.fuel as f32,
            heat: s.heat as f32,
            flags: (bits.iter().enumerate()).fold(0, |f, (i, b)| f | (*b as u8) << i),
            engines: (s.engines.iter())
                .map(|e| ((e.level * 100.0) as u8, (e.angle * 100.0) as i8, e.broken))
                .collect(),
            guns: (s.guns.iter())
                .map(|g| (g.angle as f32, g.charge as f32))
                .collect(),
            hp: (0..s.hp.len()).map(share).collect(),
            destroyed,
            ammo: s.ammo,
            rounds: s.guns.iter().map(|g| g.ammo).collect(),
            missiles: s.missiles,
            shield: s.shield as f32,
            shield_flash: s.shield_flash as f32,
            fine: precise.then(|| Fine {
                engines: (s.engines.iter())
                    .map(|e| {
                        let (level, angle) = (e.level as f32, e.angle as f32);
                        (level, angle, e.unnoticed as f32, e.wanted)
                    })
                    .collect(),
                cooldowns: s.guns.iter().map(|g| g.cooldown as f32).collect(),
                timers: [
                    s.missile_cooldown,
                    s.shield_wait,
                    s.ground_time,
                    s.air_time,
                    s.hit_cooldown,
                    s.warp_cooldown,
                ]
                .map(|v| v as f32),
            }),
        }
    }

    /// Все числа конечны, а списки той же длины, что у корабля.
    fn fits(&self, s: &Ship) -> bool {
        let mut numbers = vec![
            self.angle,
            self.spin,
            self.fuel,
            self.heat,
            self.shield,
            self.shield_flash,
        ];
        numbers.extend(self.guns.iter().flat_map(|g| [g.0, g.1]));
        let mut same = self.engines.len() == s.engines.len()
            && self.guns.len() == s.guns.len()
            && self.rounds.len() == s.guns.len()
            && self.hp.len() == s.hp.len()
            && self.destroyed.len() == s.destroyed.len().div_ceil(8);
        if let Some(f) = &self.fine {
            same &= f.engines.len() == s.engines.len() && f.cooldowns.len() == s.guns.len();
            numbers.extend(f.engines.iter().flat_map(|e| [e.0, e.1, e.2]));
            numbers.extend(f.cooldowns.iter().chain(&f.timers));
        }
        same && numbers.iter().all(|v| v.is_finite())
    }

    /// Приводит корабль той же конструкции к снимку. false: снимок от другого корабля.
    pub fn apply(&self, s: &mut Ship) -> bool {
        if !self.fits(s) {
            return false;
        }
        (s.pos, s.vel) = (self.pos, self.vel);
        (s.angle, s.spin) = (self.angle as f64, self.spin as f64);
        (s.fuel, s.heat) = (self.fuel as f64, self.heat as f64);
        let flag = |i: u8| self.flags >> i & 1 == 1;
        (s.overheated, s.boosting, s.computer) = (flag(0), flag(1), flag(2));
        (s.crashed, s.dead) = (flag(3), flag(4));
        for (e, &(level, angle, broken)) in s.engines.iter_mut().zip(&self.engines) {
            *e = Engine {
                broken,
                level: level as f64 / 100.0,
                angle: angle as f64 / 100.0,
                ..*e
            };
        }
        for ((g, &(angle, charge)), &ammo) in s.guns.iter_mut().zip(&self.guns).zip(&self.rounds) {
            *g = Gun {
                angle: angle as f64,
                ammo,
                charge: charge as f64,
                ..*g
            };
        }
        for i in 0..s.hp.len() {
            s.hp[i] = self.hp[i] as f64 / 255.0 * s.full(i);
            s.destroyed[i] = self.destroyed[i / 8] >> (i % 8) & 1 == 1;
        }
        (s.ammo, s.missiles) = (self.ammo, self.missiles);
        (s.shield, s.shield_flash) = (self.shield as f64, self.shield_flash as f64);
        s.props = s.design.mass_props(s.fuel);
        if let Some(f) = &self.fine {
            for (e, &(level, angle, unnoticed, wanted)) in s.engines.iter_mut().zip(&f.engines) {
                (e.level, e.angle, e.unnoticed) = (level as f64, angle as f64, unnoticed as f64);
                e.wanted = wanted;
            }
            for (g, &cooldown) in s.guns.iter_mut().zip(&f.cooldowns) {
                g.cooldown = cooldown as f64;
            }
            let [missile, shield, ground, air, hit, warp] = f.timers.map(|v| v as f64);
            (s.missile_cooldown, s.shield_wait) = (missile, shield);
            s.warp_cooldown = warp;
            (s.ground_time, s.air_time, s.hit_cooldown) = (ground, air, hit);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT};
    use crate::physics::Command;
    use crate::ship::Design;
    use crate::terrain::Terrain;
    use crate::vec2::v2;

    #[test]
    fn copy_flies_like_the_original() {
        let (cfg, terrain) = (Config::parse(DEFAULT).unwrap(), Terrain::moon());
        for plan in cfg.ships.iter().chain(&cfg.enemies) {
            let mut a = Ship::new(Design::new(plan, &cfg), v2(600.0, 200.0), &cfg);
            let cmd = Command {
                thrust: v2(1.0, 0.4),
                boost: true,
            };
            (0..100).for_each(|_| {
                a.step(cmd, &cfg, &terrain);
            });
            a.strike(3, 500.0, Vec2::ZERO);
            let mut b = Ship::new(Design::new(plan, &cfg), Vec2::ZERO, &cfg);
            let bytes = postcard::to_stdvec(&ShipState::new(&a, true)).unwrap();
            let state: ShipState = postcard::from_bytes(&bytes).unwrap();
            assert!(state.apply(&mut b));
            assert_eq!(a.destroyed, b.destroyed);
            for _ in 0..120 {
                a.step(cmd, &cfg, &terrain);
                b.step(cmd, &cfg, &terrain);
            }
            assert!((a.pos - b.pos).len() < 0.05, "{}", (a.pos - b.pos).len());
        }
    }

    #[test]
    fn foreign_state_is_refused() {
        let cfg = Config::parse(DEFAULT).unwrap();
        let ship = |i: usize| Ship::new(Design::new(&cfg.ships[i], &cfg), Vec2::ZERO, &cfg);
        assert!(!ShipState::new(&ship(0), true).apply(&mut ship(1)));
        let mut bad = ShipState::new(&ship(0), true);
        bad.fuel = f32::NAN;
        assert!(!bad.apply(&mut ship(0)));
    }
}
